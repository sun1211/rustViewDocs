// Zoom bounds and steps (WordCraft viewer zoom range).

import type { SizePt } from "../../domain/units.js";

/** Smallest zoom. */
export const MIN_ZOOM = 0.1;
/** Largest zoom. */
export const MAX_ZOOM = 8;
/** Zoom presets used by zoom-in/out. */
export const ZOOM_STEPS: readonly number[] = [0.1, 0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4, 6, 8];

/** Clamps a zoom into range; non-finite values become 1. */
export function clampZoom(z: number): number {
  if (!Number.isFinite(z)) return 1;
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, z));
}
/** Next larger preset. */
export function nextZoomStep(z: number): number {
  return ZOOM_STEPS.find((s) => s > z + 1e-6) ?? MAX_ZOOM;
}
/** Next smaller preset. */
export function previousZoomStep(z: number): number {
  return [...ZOOM_STEPS].reverse().find((s) => s < z - 1e-6) ?? MIN_ZOOM;
}
/** Zoom that fits the page width into the viewport (CSS px), with a margin on both sides. */
export function fitWidthZoom(page: SizePt, viewportWidthCss: number, marginCss = 16): number {
  // Page width in CSS px at zoom 1 is w × 96/72
  return clampZoom((viewportWidthCss - marginCss * 2) / ((page.w * 96) / 72));
}
/** Zoom that fits the whole page into the viewport. */
export function fitPageZoom(page: SizePt, viewport: { readonly w: number; readonly h: number }, marginCss = 16): number {
  const k = 96 / 72;
  return clampZoom(Math.min((viewport.w - marginCss * 2) / (page.w * k), (viewport.h - marginCss * 2) / (page.h * k)));
}
