// The two policies every engine host shares (desktop utility process, mobile engine runtime): when to restart a dead host,
// and how long indexing waits for the reader. Moved from the desktop app so both apps use one implementation (plan MOB-13).
import { describe, expect, it } from "vitest";
import { MAX_YIELD_WAIT_MS, RESTART_DELAYS_MS, RESTART_WINDOW_MS, YIELD_STEP_MS, createYield, nextRestart } from "../../src/features/index.js";

/** A clock-free wait that records the waits it was asked for. */
function recorder(): { readonly wait: (ms: number) => Promise<void>; readonly waits: number[] } {
  // Every wait resolves at once; the list of requested waits is what the tests read
  const waits: number[] = [];
  return { waits, wait: async (ms) => { waits.push(ms); } };
}

describe("host restart policy", () => {
  it("[F-MOB-05] the first three exits within a minute restart the host after 0, 500 and 2000 ms, and the fourth gives up", () => {
    // 1. The first exit restarts at once; each exit is added to the history before the next decision
    const history: number[] = [];
    const decisions = [10_000, 12_000, 14_000, 16_000].map((now) => { const d = nextRestart(history, now); history.push(now); return d; });
    expect(decisions).toEqual([{ restart: true, delayMs: 0 }, { restart: true, delayMs: 500 }, { restart: true, delayMs: 2000 }, { restart: false }]);
    // 2. The table the policy uses is the documented one
    expect(RESTART_DELAYS_MS).toEqual([0, 500, 2000]);
    expect(RESTART_WINDOW_MS).toBe(60_000);
  });

  it("[F-MOB-05] only exits within the last minute count: an old crash starts the count again", () => {
    // Three exits in a burst, then later decisions
    const burst = [1_000, 2_000, 3_000];
    // 30 s after the burst all three still count: give up
    expect(nextRestart(burst, 33_000)).toEqual({ restart: false });
    // Just over a minute after the first only the second and third count; a little later only the third counts
    expect(nextRestart(burst, 61_500)).toEqual({ restart: true, delayMs: 2000 });
    expect(nextRestart(burst, 62_500)).toEqual({ restart: true, delayMs: 500 });
    // Long after all of them, the host restarts at once again
    expect(nextRestart(burst, 500_000)).toEqual({ restart: true, delayMs: 0 });
  });

  it("[F-MOB-05] an exit exactly one window earlier no longer counts, and an empty history is the first exit", () => {
    // The boundary: a gap of exactly the window is outside it
    expect(nextRestart([0], RESTART_WINDOW_MS)).toEqual({ restart: true, delayMs: 0 });
    expect(nextRestart([0], RESTART_WINDOW_MS - 1)).toEqual({ restart: true, delayMs: 500 });
    expect(nextRestart([], 5)).toEqual({ restart: true, delayMs: 0 });
  });
});

describe("indexing yield policy", () => {
  it("[F-MOB-08] with nothing pending the indexer waits one turn of the event loop and goes on", async () => {
    // No foreground request: a single zero-length wait and nothing more
    const { wait, waits } = recorder();
    await createYield(() => 0, wait)();
    expect(waits).toEqual([0]);
  });

  it("[F-MOB-08] while a foreground request is pending it waits in small steps, and stops as soon as the request ends", async () => {
    // The request ends after the third step
    const { wait, waits } = recorder();
    let pending = 1;
    const steps = (ms: number): Promise<void> => { if (ms > 0 && waits.filter((w) => w > 0).length === 2) pending = 0; return wait(ms); };
    await createYield(() => pending, steps)();
    expect(waits).toEqual([0, YIELD_STEP_MS, YIELD_STEP_MS, YIELD_STEP_MS]);
  });

  it("[F-MOB-08] a request that never ends holds indexing back for at most the cap per slice, so indexing still finishes", async () => {
    // Always busy: the total wait is the cap and not a step more
    const { wait, waits } = recorder();
    await createYield(() => 3, wait)();
    const total = waits.reduce((a, b) => a + b, 0);
    expect(total).toBeGreaterThanOrEqual(MAX_YIELD_WAIT_MS);
    expect(total).toBeLessThanOrEqual(MAX_YIELD_WAIT_MS + YIELD_STEP_MS);
  });
});
