// The only place that converts between page/slide points and device/CSS pixels (convention §7).

import type { PointPt, PointPx, RectPt, RectPx } from "../../domain/units.js";

/** Device pixels per point for a zoom and device pixel ratio (1 pt at zoom 1 = 96/72 CSS px). */
export function renderScale(zoom: number, devicePixelRatio: number): number {
  // Points → CSS px is 96/72; CSS px → device px is the device pixel ratio
  return (zoom * devicePixelRatio * 96) / 72;
}

/** Bitmap size for a page of `sizePt` at `scale`, rounded up to whole pixels. */
export function bitmapSize(widthPt: number, heightPt: number, scale: number): { readonly w: number; readonly h: number } {
  // Round up so the page edge is never cut off; at least one pixel
  return { w: Math.max(1, Math.ceil(widthPt * scale)), h: Math.max(1, Math.ceil(heightPt * scale)) };
}

/** Device-pixel point inside a page bitmap → page point. */
export function pxToPt(p: PointPx, scale: number): PointPt {
  return { x: p.x / scale, y: p.y / scale };
}

/** Page rectangle in points → device-pixel rectangle inside the page bitmap. */
export function rectPtToPx(r: RectPt, scale: number): RectPx {
  return { x: r.x * scale, y: r.y * scale, w: r.w * scale, h: r.h * scale };
}
