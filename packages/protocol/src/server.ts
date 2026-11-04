// Host side: serves a `ViewerApi` over a transport. Validates every request, runs it with a cancellable signal,
// answers with the result or a wire error, and pushes state snapshots (architect §4.1, convention §5.2).
import type { Unsubscribe } from "@viewdocs/core/interfaces";
import { CancelledError, ValidationError } from "@viewdocs/core/errors";
import type { ViewerApi } from "@viewdocs/core/services";
import { toWireError } from "./errors.js";
import { MAX_IN_FLIGHT, requestFrameSchema, type ResponseFrame } from "./frames.js";
import { METHODS, isMethodName } from "./methods.js";
import type { Transport } from "./transport.js";

/** Serves `viewer` on `transport` until the returned function is called. */
export function serveViewer(viewer: ViewerApi, transport: Transport): Unsubscribe {
  // Requests still running, by id, so a `cancel` frame can abort them
  const running = new Map<number, AbortController>();
  const reply = (frame: ResponseFrame): void => transport.send(frame);

  // 1. Push every state change to the UI side
  const stopEvents = viewer.onChange((data) => reply({ t: "evt", name: "snapshot", data }));

  // 2. Handle incoming frames
  const stopMessages = transport.onMessage((raw) => {
    // Anything that is not a well-formed request frame is dropped: a hostile peer gets no answer to learn from
    const parsed = requestFrameSchema.safeParse(raw);
    if (!parsed.success) return;
    const frame = parsed.data;
    // A cancel aborts the matching request, if it is still running
    if (frame.t === "cancel") {
      running.get(frame.id)?.abort();
      return;
    }
    // Bound the work a peer can queue; the request that crosses the limit is refused
    if (running.size >= MAX_IN_FLIGHT) {
      reply({ t: "res", id: frame.id, ok: false, error: toWireError(new ValidationError("busy")) });
      return;
    }
    void handle(frame.id, frame.method, frame.args);
  });

  /** Validates and runs one request, always ending in exactly one response frame. */
  async function handle(id: number, name: string, args: readonly unknown[]): Promise<void> {
    const controller = new AbortController();
    running.set(id, controller);
    try {
      // Unknown methods and bad arguments are validation errors, never calls into core
      if (!isMethodName(name)) throw new ValidationError("method");
      const entry = METHODS[name];
      const checked = entry.schema.safeParse(args);
      if (!checked.success) throw new ValidationError("arguments");
      const value = await entry.run(viewer, checked.data, controller.signal);
      // A request cancelled while it ran answers "cancelled", whatever the call returned
      if (controller.signal.aborted) throw new CancelledError();
      reply({ t: "res", id, ok: true, value });
    } catch (err) {
      reply({ t: "res", id, ok: false, error: toWireError(err) });
    } finally {
      running.delete(id);
    }
  }

  // 3. Teardown: stop listening and abort everything still running
  return () => {
    // One response per request, whatever happens inside the call
    stopEvents();
    stopMessages();
    for (const c of running.values()) c.abort();
    running.clear();
  };
}
