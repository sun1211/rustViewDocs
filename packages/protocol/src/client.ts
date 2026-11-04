// UI side: a `ViewerApi` whose methods are remote calls. Cancels on abort, rebuilds typed errors, and turns pushed
// snapshots into `onChange` events (architect §4.1 `createRemoteServices`).
import { CancelledError } from "@viewdocs/core/errors";
import type { Unsubscribe } from "@viewdocs/core/interfaces";
import type { ViewerApi, ViewerSnapshot } from "@viewdocs/core/services";
import { fromWireError } from "./errors.js";
import type { ResponseFrame } from "./frames.js";
import { METHOD_NAMES } from "./method-names.js";
import type { Transport } from "./transport.js";

/** The remote viewer plus the way to stop using it. */
export interface RemoteViewer extends ViewerApi {
  /** Rejects every pending call and stops listening. */
  dispose(): void;
}

/** A call waiting for its answer. */
interface Pending {
  readonly resolve: (value: unknown) => void;
  readonly reject: (error: unknown) => void;
}

/** Creates a viewer that talks to the host on the other end of `transport`. */
export function createRemoteViewer(transport: Transport): RemoteViewer {
  const pending = new Map<number, Pending>();
  const listeners = new Set<(snapshot: ViewerSnapshot) => void>();
  let nextId = 1;
  let lastRevision = -1;

  // 1. Answers and pushed snapshots arrive on the same channel
  const stop = transport.onMessage((raw) => {
    // Pushed snapshots can overtake the answer to an earlier request
    const frame = raw as ResponseFrame;
    if (frame.t === "evt") {
      // Snapshots can cross a reply in flight: ignore any that is older than one already seen
      if (frame.data.revision <= lastRevision) return;
      lastRevision = frame.data.revision;
      for (const l of [...listeners]) l(frame.data);
      return;
    }
    const waiting = pending.get(frame.id);
    if (!waiting) return;
    pending.delete(frame.id);
    if (frame.ok) waiting.resolve(frame.value);
    else waiting.reject(fromWireError(frame.error));
  });

  /** Sends one call; an abort sends `cancel` and rejects at once with `CancelledError`. */
  function call(name: string, args: readonly unknown[], signal: AbortSignal | undefined): Promise<unknown> {
    // Already aborted: do not even send
    if (signal?.aborted) return Promise.reject(new CancelledError());
    const id = nextId++;
    return new Promise<unknown>((resolve, reject) => {
      // The same id space is used for requests of every method
      pending.set(id, { resolve, reject });
      // Abort: tell the host to stop, and stop waiting (a late answer finds no pending entry and is dropped)
      signal?.addEventListener("abort", () => {
        if (!pending.delete(id)) return;
        transport.send({ t: "cancel", id });
        reject(new CancelledError());
      }, { once: true });
      transport.send({ t: "req", id, method: name, args });
    });
  }

  // 2. One function per method; a trailing AbortSignal is split off because it cannot cross the wire
  const api: Record<string, unknown> = {};
  for (const name of METHOD_NAMES) {
    api[name] = (...args: unknown[]): Promise<unknown> => {
      const last = args[args.length - 1];
      const signal = isSignal(last) ? last : undefined;
      return call(name, signal ? args.slice(0, -1) : args, signal);
    };
  }

  // 3. Events and teardown
  api.onChange = (listener: (snapshot: ViewerSnapshot) => void): Unsubscribe => {
    listeners.add(listener);
    return () => { listeners.delete(listener); };
  };
  api.dispose = (): void => {
    // The signal stays on this side of the wire: it cannot be cloned
    stop();
    for (const p of pending.values()) p.reject(new CancelledError());
    pending.clear();
    listeners.clear();
  };
  // Boundary cast: the table above has one function for each `ViewerApi` method (`satisfies` in methods.ts), plus the two members set here
  return api as unknown as RemoteViewer;
}

/** True for an AbortSignal (duck-typed: the class differs between realms). */
function isSignal(value: unknown): value is AbortSignal {
  // `Boolean(value)` rules out null without writing the literal (convention §7); the cast only reads two member names
  return typeof value === "object" && Boolean(value) && "aborted" in (value as object) && "addEventListener" in (value as object);
}
