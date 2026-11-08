import { describe, expect, it } from "vitest";
import { LruCache, needsTiles, planRender, planTiles } from "../../src/features/render-plan/index.js";
import { bitmapSize, layoutPages, planBitmap, renderScale } from "../../src/features/paged-view/index.js";

describe("render plan", () => {
  it("[F-CORE-05] renders visible pages first, then neighbours, and cancels pages that scrolled away", () => {
    const p = planRender({ total: 10, visible: { first: 4, last: 5 }, buffer: 2, isCached: (i) => i === 5, inFlight: [0, 6] });
    // 5 is cached and 6 already running; 0 is far away and gets cancelled
    expect(p.render).toEqual([4, 3, 7, 2]);
    expect(p.cancel).toEqual([0]);
  });
  it("[F-CORE-05] plans the bitmap a page covers in whole device pixels, at the scale that makes the engine return exactly that many", () => {
    // US Letter at 100 % on a plain, a retina and a 125 % display: the engine's rounding of the planned scale is the planned size
    for (const dpr of [1, 1.25, 2, 3]) {
      const plan = planBitmap(612, 792, renderScale(1, dpr));
      expect(bitmapSize(612, 792, plan.scale)).toEqual({ w: plan.w, h: plan.h });
      expect(Math.abs(plan.w - 612 * renderScale(1, dpr))).toBeLessThan(1);
    }
    // A size that is an exact whole number of pixels stays that number: 612 pt at 4/3 px per pt is 816 px, not 817
    expect(planBitmap(612, 792, 96 / 72).w).toBe(816);
  });
  it("[F-CORE-05] lays pages out in whole device pixels: sizes, positions and the gap between pages", () => {
    // Several zoom levels and display ratios; every box edge lands on a device pixel, and the gap stays exactly the gap
    for (const dpr of [1, 1.5, 2]) {
      for (const zoom of [0.73, 1, 1.37, 2.5]) {
        const l = layoutPages([{ w: 612, h: 792 }, { w: 612, h: 792 }, { w: 595.3, h: 841.9 }], { zoom, gapCss: 16, viewportWidthCss: 1000, mode: "continuous", devicePixelRatio: dpr });
        for (const p of l.pages) for (const v of [p.rect.x, p.rect.y, p.rect.w, p.rect.h]) expect(Math.abs(v * dpr - Math.round(v * dpr)), `${v} at dpr ${dpr}`).toBeLessThan(1e-6);
        const [a, b] = l.pages;
        expect(b!.rect.y - (a!.rect.y + a!.rect.h)).toBeCloseTo(16, 9);
        // The page is the size of its bitmap
        expect(a!.rect.w * dpr).toBe(planBitmap(612, 792, renderScale(zoom, dpr)).w);
      }
    }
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
