// When the engine process may be started again after it died (performance round 3, O-7). A document can crash the engine; if the engine
// is simply restarted every time, the window reloads, the document is reopened, the engine dies again, and the app spins. So restarts
// are spaced out and counted: the first three exits within a minute are restarted, and a fourth within that minute is given up on.

/** Exits further apart than this are not part of one crash loop (ms). */
export const RESTART_WINDOW_MS = 60_000;
/** Waits before the first, second and third restart within the window (ms): at once, then half a second, then two seconds. */
export const RESTART_DELAYS_MS: readonly number[] = [0, 500, 2000];

/** What to do after an exit: start again after `delayMs`, or stay stopped. */
export type RestartDecision = { readonly restart: true; readonly delayMs: number } | { readonly restart: false };

/**
 * Decides after an exit at time `now` (ms). `history` holds the times of the exits before this one. The first three exits within
 * the window restart the engine after 0, 500 and 2000 ms; a fourth within the window means the engine cannot stay up, so it stays down.
 */
export function nextRestart(history: readonly number[], now: number): RestartDecision {
  // 1. Only exits within the last minute count: a crash an hour ago is not a loop
  const recent = history.filter((t) => now - t < RESTART_WINDOW_MS).length;
  // 2. Past the third, give up; otherwise the delay grows with the number of recent exits
  const delayMs = RESTART_DELAYS_MS[recent];
  return delayMs === undefined ? { restart: false } : { restart: true, delayMs };
}
