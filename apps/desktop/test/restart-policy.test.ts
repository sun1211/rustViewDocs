// [F-DESK-193] The engine process is restarted with back-off, and given up on at a fourth exit within a minute (after three restarts), so a document that
// crashes it cannot make the window reload for ever.
import { describe, expect, it } from "vitest";
import { RESTART_DELAYS_MS, RESTART_WINDOW_MS, nextRestart } from "../src/main/restart-policy.js";

describe("engine restart policy", () => {
  it("[F-DESK-193] the first three exits within a minute restart the engine after 0, 500 and 2000 ms, and the fourth gives up", () => {
    // 1. The first exit restarts at once; each exit is added to the history before the next decision
    const history: number[] = [];
    const decisions = [10_000, 12_000, 14_000, 16_000].map((now) => { const d = nextRestart(history, now); history.push(now); return d; });
    expect(decisions).toEqual([{ restart: true, delayMs: 0 }, { restart: true, delayMs: 500 }, { restart: true, delayMs: 2000 }, { restart: false }]);
    // 2. The table the policy uses is the documented one
    expect(RESTART_DELAYS_MS).toEqual([0, 500, 2000]);
    expect(RESTART_WINDOW_MS).toBe(60_000);
  });

  it("[F-DESK-193] only exits within the last minute count: an old crash starts the count again", () => {
    // Three exits in a burst, then one more a minute and a bit after the first of them
    const burst = [1_000, 2_000, 3_000];
    // 30 s after the burst, all three still count: give up
    expect(nextRestart(burst, 33_000)).toEqual({ restart: false });
    // Just over a minute after the first, only the second and third count: the third delay; a little later only the third counts: the second
    expect(nextRestart(burst, 61_500)).toEqual({ restart: true, delayMs: 2000 });
    expect(nextRestart(burst, 62_500)).toEqual({ restart: true, delayMs: 500 });
    // Long after all of them, the engine restarts at once again
    expect(nextRestart(burst, 500_000)).toEqual({ restart: true, delayMs: 0 });
  });

  it("[F-DESK-193] an exit exactly one window after another no longer counts, and nothing before the first exit is assumed", () => {
    // The boundary: a gap of exactly the window is outside it
    expect(nextRestart([0], RESTART_WINDOW_MS)).toEqual({ restart: true, delayMs: 0 });
    expect(nextRestart([0], RESTART_WINDOW_MS - 1)).toEqual({ restart: true, delayMs: 500 });
    // An empty history is the first exit
    expect(nextRestart([], 5)).toEqual({ restart: true, delayMs: 0 });
  });
});
