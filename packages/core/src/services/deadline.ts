// Deadlines and cancellation for long engine calls (convention §11.2: open, render, find, recalc run under both).

import { CancelledError, TimeoutError } from "../errors/index.js";

/** Timer functions, injectable for tests. */
export interface Scheduler {
  setTimeout(fn: () => void, ms: number): unknown;
  clearTimeout(handle: unknown): void;
}

/** The runtime's timers. */
export const systemScheduler: Scheduler = {
  setTimeout: (fn, ms) => setTimeout(fn, ms),
  clearTimeout: (h) => clearTimeout(h),
};

/** Runs `task` with a deadline; rejects with TimeoutError past `ms`, CancelledError when `signal` aborts. */
export function withDeadline<T>(task: (signal: AbortSignal) => Promise<T>, ms: number, operation: string, signal: AbortSignal | undefined, scheduler: Scheduler = systemScheduler): Promise<T> {
  // An inner controller lets us abort the engine call on timeout as well as on the caller's signal
  const inner = new AbortController();
  return new Promise<T>((resolve, reject) => {
    // Already cancelled: do not even start
    if (signal?.aborted) { reject(new CancelledError()); return; }
    let settled = false;
    const finish = (fn: () => void): void => {
      // Settle once: clear the timer and abort listener, then run the outcome
      if (settled) return;
      settled = true;
      scheduler.clearTimeout(timer);
      signal?.removeEventListener("abort", onAbort);
      fn();
    };
    const onAbort = (): void => { inner.abort(); finish(() => reject(new CancelledError())); };
    // Past the deadline the call is abandoned (the adapter recycles its worker if it keeps running)
    const timer = scheduler.setTimeout(() => { inner.abort(); finish(() => reject(new TimeoutError(operation))); }, ms);
    signal?.addEventListener("abort", onAbort, { once: true });
    task(inner.signal).then((v) => finish(() => resolve(v)), (e: unknown) => finish(() => reject(e)));
  });
}
