// Tile plan for high zoom (WordCraft `renderArea`): only the visible part of a page is rendered, in fixed tiles.

import type { RectPt } from "../../domain/units.js";

/** Tile edge in device pixels. */
export const TILE_PX = 512;

/** Tiles (in page points) covering the visible part of a page at `scale` device px per point. */
export function planTiles(pageWidthPt: number, pageHeightPt: number, visiblePt: RectPt, scale: number): readonly RectPt[] {
  // A tile is TILE_PX device pixels on a side, so its size in points shrinks as the scale grows
  const t = TILE_PX / scale;
  // Clip the visible rectangle to the page
  const x0 = Math.max(0, visiblePt.x), y0 = Math.max(0, visiblePt.y);
  const x1 = Math.min(pageWidthPt, visiblePt.x + visiblePt.w), y1 = Math.min(pageHeightPt, visiblePt.y + visiblePt.h);
  if (x1 <= x0 || y1 <= y0) return [];
  const out: RectPt[] = [];
  // Snap to the tile grid so tiles are reusable while scrolling
  for (let ty = Math.floor(y0 / t); ty * t < y1; ty++) {
    for (let tx = Math.floor(x0 / t); tx * t < x1; tx++) {
      out.push({ x: tx * t, y: ty * t, w: Math.min(t, pageWidthPt - tx * t), h: Math.min(t, pageHeightPt - ty * t) });
    }
  }
  return out;
}

/** True when a whole-page bitmap would exceed the side limit and tiles are needed instead. */
export function needsTiles(pageWidthPt: number, pageHeightPt: number, scale: number, maxBitmapSide: number): boolean {
  return Math.ceil(pageWidthPt * scale) > maxBitmapSide || Math.ceil(pageHeightPt * scale) > maxBitmapSide;
}
