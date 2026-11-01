import { describe, expect, it } from "vitest";
import { LruCache, needsTiles, planRender, planTiles, scaleBucket } from "../../src/features/render-plan/index.js";

describe("render plan", () => {
  it("[F-CORE-05] renders visible pages first, then neighbours, and cancels pages that scrolled away", () => {
    const p = planRender({ total: 10, visible: { first: 4, last: 5 }, buffer: 2, isCached: (i) => i === 5, inFlight: [0, 6] });
    // 5 is cached and 6 already running; 0 is far away and gets cancelled
    expect(p.render).toEqual([4, 3, 7, 2]);
    expect(p.cancel).toEqual([0]);
  });
  it("[F-CORE-05] buckets scales so tiny zoom changes reuse bitmaps", () => {
    expect(scaleBucket(1.001)).toBe(scaleBucket(1));
    expect(scaleBucket(2)).not.toBe(scaleBucket(1));
  });
  it("[F-CORE-05] evicts least recently used bitmaps by bytes", () => {
    // Reading "a" makes "b" the least recently used, so "b" is evicted
    const c = new LruCache<string>(10, (s) => s.length);
    c.set("a", "xxxx"); c.set("b", "xxxx"); c.get("a"); c.set("c", "xxxx");
    expect([c.has("a"), c.has("b"), c.has("c")]).toEqual([true, false, true]);
    // A value above the whole budget is never stored
    c.set("big", "x".repeat(50));
    expect(c.has("big")).toBe(false);
    c.trimTo(0.5);
    expect(c.bytes).toBeLessThanOrEqual(5);
  });
  it("[F-CORE-05] tiles only the visible part of a page at high zoom", () => {
    // Scale 8: a 512 px tile is 64 pt; the visible 100×100 pt area needs 2×2 tiles
    expect(planTiles(612, 792, { x: 10, y: 10, w: 100, h: 100 }, 8)).toHaveLength(4);
    expect(planTiles(612, 792, { x: 700, y: 0, w: 10, h: 10 }, 8)).toHaveLength(0);
    expect(needsTiles(612, 792, 30, 16384)).toBe(true);
  });
});
