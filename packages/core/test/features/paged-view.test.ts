import { describe, expect, it } from "vitest";
import { zoomForFit } from "../../src/features/viewer-ui/fit.js";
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
  it("[F-CORE-05] a page that fits the width never makes the content wider than the viewport, at any pixel ratio", () => {
    // 1. A Letter page at "fit width" in viewports of many widths: the page is rounded up to whole device pixels, up to one device pixel wider than the room
    const page = { w: 612, h: 792 };
    const gap = 16;
    let roundedUp = 0;
    for (const dpr of [1, 1.25, 1.5, 2, 2.5]) {
      for (let width = 700; width <= 1400; width++) {
        const zoom = zoomForFit("width", 1, page, { width, height: 800 });
        const l = layoutPages([page], { zoom, gapCss: gap, viewportWidthCss: width, mode: "continuous", devicePixelRatio: dpr });
        // 2. Count the cases where rounding really did make the page need more than the viewport, so the test proves it exercises the tolerance
        const rect = l.pages[0]!.rect;
        if (rect.w + gap * 2 > width + 1e-9) roundedUp++;
        // 3. The content is exactly the viewport: no horizontal scrollbar for a document that fits, and the page keeps its margins on both sides
        expect(l.widthCss, `${width} px at ${dpr}x`).toBe(width);
        expect(rect.x).toBeGreaterThanOrEqual(gap - 1 / dpr);
        expect(rect.x + rect.w).toBeLessThanOrEqual(width - gap + 1 / dpr);
      }
    }
    expect(roundedUp, "the sweep includes widths where the page rounds up").toBeGreaterThan(100);
  });
  it("[F-CORE-05] content wider than the viewport by a clear margin still scrolls sideways, in every layout mode", () => {
    // Zoomed in to 200% a Letter page is far wider than a 1000 px viewport: the content width is what the page needs
    const page = { w: 612, h: 792 };
    for (const mode of ["continuous", "single", "facing"] as const) {
      const l = layoutPages([page, page, page], { zoom: 2, gapCss: 16, viewportWidthCss: 1000, mode, current: 1, devicePixelRatio: 1.5 });
      expect(l.widthCss, mode).toBeGreaterThan(1000);
    }
    // Narrow pages in a wide viewport are centred in the viewport (the viewport is the minimum)
    expect(layoutPages([page], { zoom: 0.5, gapCss: 16, viewportWidthCss: 1000, mode: "continuous", devicePixelRatio: 1.5 }).widthCss).toBe(1000);
  });
  it("[F-CORE-05] without a pixel ratio the unit is one CSS px: an excess under one px counts as fitting, one over does not", () => {
    // A 96 px wide page with 10 px gaps needs 116 px
    const sizes = [{ w: 72, h: 144 }];
    expect(layoutPages(sizes, { zoom: 1, gapCss: 10, viewportWidthCss: 115.5, mode: "continuous" }).widthCss).toBe(115.5);
    expect(layoutPages(sizes, { zoom: 1, gapCss: 10, viewportWidthCss: 114, mode: "continuous" }).widthCss).toBe(116);
  });
});
