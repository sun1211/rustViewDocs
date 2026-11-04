// Zoom for the fit modes (design "FitDropdown"): computed from the page size and the viewport with core's pure functions.
import { clampZoom, fitPageZoom, fitWidthZoom } from "@viewdocs/core/features";
import type { PageLayoutMode, SizePt } from "@viewdocs/core/domain";
import type { FitMode } from "@viewdocs/react";

/**
 * Zoom to show for a fit mode; `custom` is the zoom the user set when the mode is "none". `fixedWidthCss` is width that does
 * not scale with the zoom (the gap between the two pages of a spread) and is taken off the viewport first.
 */
export function zoomForFit(fit: FitMode, custom: number, page: SizePt | undefined, viewport: { readonly width: number; readonly height: number }, fixedWidthCss = 0): number {
  // 1. Without a page or a measured viewport there is nothing to fit to yet
  if (!page || viewport.width <= 0 || viewport.height <= 0 || fit === "none") return clampZoom(custom);
  // 2. The room left for the scaled pages
  const width = viewport.width - fixedWidthCss;
  if (fit === "width") return clampZoom(fitWidthZoom(page, width));
  return clampZoom(fitPageZoom(page, { w: width, h: viewport.height }));
}

/**
 * The page the fit mode is computed from: the widest page for "fit width" (so no page is cut off), the current one for
 * "fit page". In the two-page layout the unit is a spread: two page slots side by side, so a whole spread fits the window.
 */
export function fitReferencePage(fit: FitMode, sizes: readonly SizePt[], current: number, mode: PageLayoutMode = "continuous"): SizePt | undefined {
  // 1. Nothing to fit without pages
  if (sizes.length === 0) return undefined;
  const index = Math.min(Math.max(0, current), sizes.length - 1);
  // 2. Spreads fit by their combined width
  if (mode === "facing") return spreadReference(fit, sizes, index);
  if (fit === "width") {
    // A document with a landscape section is as wide as its widest page; fitting a narrower page would scroll sideways
    let widest = sizes[0];
    for (const s of sizes) if (widest === undefined || s.w > widest.w) widest = s;
    return widest;
  }
  // 3. Fit page looks at the page being read
  return sizes[index];
}

/** A stand-in page as wide as two slots: what "fit width" or "fit page" must show in the two-page layout (the gap is `zoomForFit`'s fixed width). */
function spreadReference(fit: FitMode, sizes: readonly SizePt[], index: number): SizePt | undefined {
  // 1. Fit width: every spread is two slots of the widest page (a lone page reserves the empty slot, see `layoutPages`)
  if (fit === "width") {
    let widest = sizes[0];
    for (const s of sizes) if (widest === undefined || s.w > widest.w) widest = s;
    return widest ? { w: 2 * widest.w, h: widest.h } : undefined;
  }
  // 2. Fit page: the spread holding the current page (page 1 is alone, then 2-3, 4-5, …)
  const first = index === 0 ? 0 : index % 2 === 1 ? index : index - 1;
  const row = index === 0 ? [sizes[0]] : [sizes[first], sizes[first + 1]];
  const present = row.filter((s): s is SizePt => s !== undefined);
  const widest = Math.max(...present.map((s) => s.w));
  const tallest = Math.max(...present.map((s) => s.h));
  return { w: 2 * widest, h: tallest };
}

/** The label of the zoom dropdown: "Fit width", "Fit page" or "125%". */
export function zoomLabel(fit: FitMode, zoom: number, labels: { readonly width: string; readonly page: string }): string {
  if (fit === "width") return labels.width;
  if (fit === "page") return labels.page;
  return `${Math.round(zoom * 100)}%`;
}
