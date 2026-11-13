// Host side: serves a `ViewerApi` over a transport. Validates every request, runs it with a cancellable signal,
// answers with the result or a wire error, and pushes state snapshots (architect §4.1, convention §5.2).
import type { Unsubscribe } from "@viewdocs/core/interfaces";
import { CancelledError, ValidationError } from "@viewdocs/core/errors";
import type { ViewerApi } from "@viewdocs/core/services";
import { toWireError } from "./errors.js";
import { MAX_IN_FLIGHT, requestFrameSchema, type ResponseFrame } from "./frames.js";
import { METHODS, isMethodName } from "./methods.js";
import type { Transport } from "./transport.js";

/**
 * Methods that are not "foreground" load, so search indexing does not give way to them: search and indexing themselves (they may wait
 * for reading), and the opening calls, which stay pending for as long as the file picker or an open dialog (password, large file)
 * waits for the user. Counting those would hold indexing to one short slice every quarter of a second while a dialog is up.
 */
const UNCOUNTED_METHODS: ReadonlySet<string> = new Set(["searchAll", "suggest", "prepareSearch", "pickAndOpen", "openFiles", "openRecent", "reload"]);

/** What a host may ask of the server beyond the transport. */
export interface ServeOptions {
  /**
   * Called with the number of foreground requests (accepted and not answered yet; search, indexing and opening calls do not count) whenever
   * it changes. The host uses it to let indexing give way while a page is being read.
   */
  readonly onLoad?: (foreground: number) => void;
  /** Runs a function in a later turn of the event loop (default: `setImmediate`, else `setTimeout(0)`); tests inject their own. */
  readonly defer?: (run: () => void) => void;
}

/** A request frame that was accepted and is waiting for its turn. */
interface Queued { readonly id: number; readonly method: string; readonly args: readonly unknown[] }

/** Serves `viewer` on `transport` until the returned function is called. */
export function serveViewer(viewer: ViewerApi, transport: Transport, options: ServeOptions = {}): Unsubscribe {
  // Requests still running, by id, so a `cancel` frame can abort them; and the ones accepted but not started yet, in arrival order
  const running = new Map<number, AbortController>();
  const queue: Queued[] = [];
  // Which requests count as foreground load (by id), reported to the host when the count changes
  const foregroundIds = new Set<number>();
  const defer = options.defer ?? ((run: () => void): void => { if (typeof setImmediate === "function") setImmediate(run); else setTimeout(run, 0); });
  let scheduled = false;
  const reply = (frame: ResponseFrame): void => transport.send(frame);
  /** Adds or removes a request from the foreground count and tells the host when the count moved. */
  const track = (id: number, method: string, active: boolean): void => {
    // Search, indexing and the opening calls never count (see `UNCOUNTED_METHODS`)
    if (UNCOUNTED_METHODS.has(method)) return;
    const before = foregroundIds.size;
    if (active) foregroundIds.add(id); else foregroundIds.delete(id);
    if (foregroundIds.size !== before) options.onLoad?.(foregroundIds.size);
  };

  // 1. Push every state change to the UI side
  const stopEvents = viewer.onChange((data) => reply({ t: "evt", name: "snapshot", data }));

  // 2. Handle incoming frames
  const stopMessages = transport.onMessage((raw) => {
    // Anything that is not a well-formed request frame is dropped: a hostile peer gets no answer to learn from
    const parsed = requestFrameSchema.safeParse(raw);
    if (!parsed.success) return;
    const frame = parsed.data;
    // A cancel is applied the moment it arrives: it removes a request that has not started (that request still gets its one answer)
    // or aborts one that is running
    if (frame.t === "cancel") {
      const at = queue.findIndex((q) => q.id === frame.id);
      if (at >= 0) {
        const [dropped] = queue.splice(at, 1);
        track(frame.id, dropped!.method, false);
        reply({ t: "res", id: frame.id, ok: false, error: toWireError(new CancelledError()) });
        return;
      }
      running.get(frame.id)?.abort();
      return;
    }
    // Bound the work a peer can queue (waiting and running together); the request that crosses the limit is refused
    if (running.size + queue.length >= MAX_IN_FLIGHT) {
      reply({ t: "res", id: frame.id, ok: false, error: toWireError(new ValidationError("busy")) });
      return;
    }
    // Accepted requests wait in arrival order; one starts per turn of the event loop
    queue.push({ id: frame.id, method: frame.method, args: frame.args });
    track(frame.id, frame.method, true);
    schedule();
  });

  /** Arranges for the next waiting request to start in a later turn, so frames that arrive in between are read before it. */
  function schedule(): void {
    // One pending turn at a time, and none when nothing waits
    if (scheduled || queue.length === 0) return;
    scheduled = true;
    defer(() => {
      scheduled = false;
      // One request per turn: a render runs to the end inside `handle`, and the cancels that arrive meanwhile are read before the next
      const next = queue.shift();
      if (next) void handle(next.id, next.method, next.args);
      schedule();
    });
  }

  /** Validates and runs one request, always ending in exactly one response frame. */
  async function handle(id: number, name: string, args: readonly unknown[]): Promise<void> {
    // The controller lets a later cancel frame abort this call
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
      track(id, name, false);
    }
  }

  // 3. Teardown: stop listening and abort everything still running
  return () => {
    // One response per request, whatever happens inside the call
    stopEvents();
    stopMessages();
    for (const c of running.values()) c.abort();
    running.clear();
    // Requests that never started are dropped with the connection (their caller is gone too), and the host is told the load is gone
    queue.length = 0;
    const hadLoad = foregroundIds.size > 0;
    foregroundIds.clear();
    if (hadLoad) options.onLoad?.(0);
  };
}
