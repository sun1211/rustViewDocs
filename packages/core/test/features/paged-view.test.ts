import { describe, expect, it } from "vitest";
import { bitmapSize, layoutPages, pageAt, pxToPt, rectPtToPx, renderScale, visibleRange, fitWidthZoom, nextZoomStep, previousZoomStep, scrollTopFor } from "../../src/features/paged-view/index.js";

// Ten 72×144 pt pages: at zoom 1 each is 96×192 CSS px
const sizes = Array.from({ length: 10 }, () => ({ w: 72, h: 144 }));

describe("paged view", () => {
  it("[F-CORE-05] stacks pages in continuous mode with gaps and centres them", () => {
    // 96x192 pages centred in a 300 px viewport with 10 px gaps
    const l = layoutPages(sizes, { zoom: 1, gapCss: 10, viewportWidthCss: 300, mode: "continuous" });
    expect(l.pages[0]!.rect).toEqual({ x: 102, y: 10, w: 96, h: 192 });
    expect(l.pages[1]!.rect.y).toBe(212);
    expect(l.heightCss).toBe(10 + 10 * 202);
  });
  it("[F-CORE-05] finds the visible range by binary search and handles empty viewports", () => {
    // Visible pages for a scroll window; past the end there is nothing to draw
    const l = layoutPages(sizes, { zoom: 1, gapCss: 10, viewportWidthCss: 300, mode: "continuous" });
    expect(visibleRange(l, 0, 100)).toEqual({ first: 0, last: 0 });
    expect(visibleRange(l, 200, 300)).toEqual({ first: 0, last: 2 });
    expect(visibleRange(l, 1e9, 100)).toBeUndefined();
    expect(pageAt(l, 215)).toBe(1);
    expect(scrollTopFor(l, 3)).toBe(10 + 3 * 202);
  });
  it("[F-CORE-05] puts the cover alone on the right in facing mode", () => {
    // Facing mode: page 1 (the cover) on the right, then pairs side by side
    const l = layoutPages(sizes, { zoom: 1, gapCss: 10, viewportWidthCss: 100, mode: "facing" });
    expect(l.pages[0]!.rect.x).toBeGreaterThan(l.pages[1]!.rect.x);
    expect(l.pages[1]!.rect.y).toBe(l.pages[2]!.rect.y);
  });
  it("[F-CORE-05] shows only the current page in single mode", () => {
    expect(layoutPages(sizes, { zoom: 1, gapCss: 10, viewportWidthCss: 300, mode: "single", current: 4 }).pages.map((p) => p.index)).toEqual([4]);
  });
  it("[F-CORE-05] converts points and pixels in one place", () => {
    // zoom 1 at device ratio 2: 1 pt = 96/72 × 2 device px
    expect(renderScale(1, 2)).toBeCloseTo(2.6667, 3);
    expect(bitmapSize(612, 792, 0.5)).toEqual({ w: 306, h: 396 });
    expect(pxToPt({ x: 20, y: 40 }, 2)).toEqual({ x: 10, y: 20 });
    expect(rectPtToPx({ x: 1, y: 2, w: 3, h: 4 }, 2)).toEqual({ x: 2, y: 4, w: 6, h: 8 });
  });
  it("[F-CORE-09] steps and fits zoom within bounds", () => {
    // Zoom steps around 100%; fit-width is capped at the maximum zoom
    expect(nextZoomStep(1)).toBe(1.25);
    expect(previousZoomStep(1)).toBe(0.75);
    expect(fitWidthZoom({ w: 72, h: 72 }, 1e6)).toBe(8);
  });
});
