// Ported from apps/desktop/src/engine/yield-policy.ts @ 941829f; keep behaviour in step.
// How search indexing gives way to reading (performance round 3, N-10b). The indexer works in short slices on the same thread that
// draws pages; between slices it asks this function for permission to go on. While a page, thumbnail or tile is being asked for,
// it waits, but only up to a limit per slice, so indexing always finishes however busy the reader is.

/** Time the indexer waits at most between two slices while foreground requests are pending (ms). */
export const MAX_YIELD_WAIT_MS = 250;
/** How often it looks again while it waits (ms). */
export const YIELD_STEP_MS = 4;

/** Waits for the given number of milliseconds (injected so tests need no clock). */
export type Wait = (ms: number) => Promise<void>;

/**
 * The `yieldToHost` of the engine worker: one turn of the event loop (so queued messages are read), then, while the host reports
 * foreground requests, short waits, at most `MAX_YIELD_WAIT_MS` in all.
 */
export function createYield(foreground: () => number, wait: Wait): () => Promise<void> {
  return async () => {
    // 1. Always give the event loop one turn: pending messages (a cancel, a new page request) are read before the next slice
    await wait(0);
    // 2. While the reader is waiting for something, let it have the thread, up to the cap
    let waited = 0;
    while (foreground() > 0 && waited < MAX_YIELD_WAIT_MS) {
      await wait(YIELD_STEP_MS);
      waited += YIELD_STEP_MS;
    }
  };
}
