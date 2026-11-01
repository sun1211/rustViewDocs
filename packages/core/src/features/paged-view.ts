// Page layout for Word and Slides viewers: positions, visible range, zoom helpers.

import { clampZoom, type Rect, type Size } from "../domain/models.js";

export type PageLayoutMode = "continuous" | "single" | "facing";

export interface PagedLayout {
  pages: { index: number; rect: Rect }[];
  content: Size;
}

export interface PagedOptions { zoom: number; gap: number; viewportWidth: number; mode: PageLayoutMode; current?: number }

export function layoutPages(sizes: Size[], o: PagedOptions): PagedLayout {
  // Zoom is clamped first so every later size calculation stays within sane bounds
  const z = clampZoom(o.zoom);
  const pad = o.gap;
  const pages: PagedLayout["pages"] = [];
  // No pages: an empty layout as wide as the viewport
  if (sizes.length === 0) return { pages, content: { w: o.viewportWidth, h: 0 } };

  // Single-page mode shows only the current page, centred, with a margin
  if (o.mode === "single") {
    const i = Math.min(Math.max(o.current ?? 0, 0), sizes.length - 1);
    const s = sizes[i]!;
    const w = s.w * z, h = s.h * z;
    const cw = Math.max(o.viewportWidth, w + pad * 2);
    pages.push({ index: i, rect: { x: (cw - w) / 2, y: pad, w, h } });
    return { pages, content: { w: cw, h: h + pad * 2 } };
  }

  // Group page indexes into rows: one page per row (continuous) or spreads of two (facing)
  const rows: number[][] = [];
  if (o.mode === "facing") {
    // The first page stands alone on the right, like a book cover.
    // The first page stands alone on the right, like a book cover
    rows.push([0]);
    for (let i = 1; i < sizes.length; i += 2) rows.push(i + 1 < sizes.length ? [i, i + 1] : [i]);
  } else {
    for (let i = 0; i < sizes.length; i++) rows.push([i]);
  }
  // Page width in layout px (points x zoom)
  const w = (i: number) => sizes[i]!.w * z;
  // A lone page in facing mode reserves the empty slot's width so spreads stay aligned.
  // A lone page in facing mode reserves the empty slot's width so spreads stay aligned
  const rowW = (r: number[]) => (o.mode === "facing" && r.length === 1 ? 2 * w(r[0]!) + pad : r.reduce((a, i) => a + w(i), 0) + pad * (r.length - 1));
  // Content is at least as wide as the viewport so pages centre when they are narrower
  const contentW = Math.max(o.viewportWidth, ...rows.map((r) => rowW(r) + pad * 2));
  // Rows stack downward; y is the running top edge
  let y = pad;
  for (const r of rows) {
    // A row is as tall as its tallest page
    const rh = Math.max(...r.map((i) => sizes[i]!.h * z));
    // Centre the row horizontally
    let x = (contentW - rowW(r)) / 2;
    // Push the cover page into the right-hand slot of the first spread
    if (o.mode === "facing" && r.length === 1 && r[0] === 0) x += w(0) + pad;
    for (const i of r) {
      pages.push({ index: i, rect: { x, y, w: w(i), h: sizes[i]!.h * z } });
      x += w(i) + pad;
    }
    y += rh + pad;
  }
  return { pages, content: { w: contentW, h: y } };
}

/** Inclusive range of pages intersecting the viewport (binary search on the vertical axis). */
export function visibleRange(layout: PagedLayout, scrollTop: number, viewportHeight: number): { first: number; last: number } | undefined {
  const p = layout.pages;
  if (p.length === 0) return undefined;
  // Lower edge of the viewport in content coordinates
  const bottom = scrollTop + viewportHeight;
  let lo = 0, hi = p.length - 1, first = p.length;
  // Binary search for the first page whose bottom edge is below the top of the viewport (pages are ordered by y)
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const r = p[mid]!.rect;
    if (r.y + r.h > scrollTop) { first = mid; hi = mid - 1; } else lo = mid + 1;
  }
  // Nothing intersects the viewport (scrolled past the end or into a gap)
  if (first >= p.length || p[first]!.rect.y >= bottom) return undefined;
  let last = first;
  // Extend while the next page still starts above the bottom edge of the viewport
  while (last + 1 < p.length && p[last + 1]!.rect.y < bottom) last++;
  return { first: p[first]!.index, last: p[last]!.index };
}

export function fitWidthZoom(pageWidth: number, viewportWidth: number, margin = 16): number {
  return clampZoom((viewportWidth - margin * 2) / pageWidth);
}
export function fitPageZoom(page: Size, viewport: Size, margin = 16): number {
  return clampZoom(Math.min((viewport.w - margin * 2) / page.w, (viewport.h - margin * 2) / page.h));
}

const STEPS = [0.1, 0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4, 6, 8];
export function nextZoomStep(z: number): number { return STEPS.find((s) => s > z + 1e-6) ?? STEPS[STEPS.length - 1]!; }
export function prevZoomStep(z: number): number { return [...STEPS].reverse().find((s) => s < z - 1e-6) ?? STEPS[0]!; }

/** Page index at a content-space y (for "current page" indicators). */
export function pageAt(layout: PagedLayout, y: number): number | undefined {
  for (const p of layout.pages) if (y >= p.rect.y && y <= p.rect.y + p.rect.h) return p.index;
  return undefined;
}
