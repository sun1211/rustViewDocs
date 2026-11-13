// [F-PERF-17] Search indexing gives way to the page being read, but only for a bounded time per slice, so it always finishes.
import { describe, expect, it } from "vitest";
import { MAX_YIELD_WAIT_MS, YIELD_STEP_MS, createYield } from "../src/engine/yield-policy.js";

/** A clock-free wait that records how long it was asked to wait in total and in how many steps. */
function recorder(): { readonly wait: (ms: number) => Promise<void>; readonly waits: number[] } {
  // Every wait resolves at once; the list of requested waits is what the tests read
  const waits: number[] = [];
  return { waits, wait: async (ms) => { waits.push(ms); } };
}

describe("yield policy", () => {
  it("[F-PERF-17] with nothing pending the indexer waits one turn of the event loop and goes on", async () => {
    // No foreground request: a single zero-length wait (queued messages get read) and nothing more
    const { wait, waits } = recorder();
    await createYield(() => 0, wait)();
    expect(waits).toEqual([0]);
  });

  it("[F-PERF-17] while a foreground request is pending it waits in small steps, and stops as soon as the request ends", async () => {
    // The request ends after three steps
    const { wait, waits } = recorder();
    let pending = 1;
    const steps = (ms: number): Promise<void> => { if (ms > 0 && waits.filter((w) => w > 0).length === 2) pending = 0; return wait(ms); };
    await createYield(() => pending, steps)();
    expect(waits).toEqual([0, YIELD_STEP_MS, YIELD_STEP_MS, YIELD_STEP_MS]);
  });

  it("[F-PERF-17] a request that never ends holds indexing back for at most the cap per slice, so indexing still finishes", async () => {
    // Always busy: the total wait is the cap and not a millisecond more
    const { wait, waits } = recorder();
    await createYield(() => 3, wait)();
    expect(waits.reduce((a, b) => a + b, 0)).toBeGreaterThanOrEqual(MAX_YIELD_WAIT_MS);
    expect(waits.reduce((a, b) => a + b, 0)).toBeLessThanOrEqual(MAX_YIELD_WAIT_MS + YIELD_STEP_MS);
    // And the next slice may wait again from zero (the cap is per slice)
    const second = recorder();
    await createYield(() => 3, second.wait)();
    expect(second.waits.length).toBe(waits.length);
  });
});
