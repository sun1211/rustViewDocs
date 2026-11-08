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

/** What a page occupies on screen in whole device pixels, and the scale to request so the engine returns exactly that many. */
export interface BitmapPlan { readonly scale: number; readonly w: number; readonly h: number }

/** A hair under 1: a size that is an exact whole number of pixels must not round up to one more (`ceil(816.0000000001)` is 817). */
const SCALE_GUARD = 1 - 1e-9;

/**
 * The bitmap of a page at `scale` device px per point, planned so it can be shown 1:1: the engine rounds up (`bitmapSize`), so the same rounding here
 * gives the size it will return, and the page box on screen takes exactly that many device pixels. A bitmap that is not shown 1:1 is resampled by
 * the browser, which smears text and thin lines even for a 1 % mismatch.
 */
export function planBitmap(widthPt: number, heightPt: number, scale: number): BitmapPlan {
  // 1. Plan at a hair below the wanted scale, so a whole-number size stays that number
  const s = scale * SCALE_GUARD;
  // 2. The engine's own rounding gives the size
  const px = bitmapSize(widthPt, heightPt, s);
  return { scale: s, w: px.w, h: px.h };
}

/** A length in CSS px moved to the nearest device pixel boundary (positions that are not on one are resampled too). */
export function snapToDevice(css: number, devicePixelRatio: number): number {
  return Math.round(css * devicePixelRatio) / devicePixelRatio;
}

/** Device-pixel point inside a page bitmap → page point. */
export function pxToPt(p: PointPx, scale: number): PointPt {
  return { x: p.x / scale, y: p.y / scale };
}

/** Page rectangle in points → device-pixel rectangle inside the page bitmap. */
export function rectPtToPx(r: RectPt, scale: number): RectPx {
  return { x: r.x * scale, y: r.y * scale, w: r.w * scale, h: r.h * scale };
}
