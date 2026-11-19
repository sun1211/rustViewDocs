// Page arrangement for the Word and Slides viewers: positions, visible range, current page.
// Pattern: $WORDCRAFT ui-egui canvas (render only visible pages, cache by page and scale).

import { planBitmap, renderScale, snapToDevice } from "./coordinates.js";
import { clampZoom } from "./zoom.js";
import type { PageLayoutMode } from "../../domain/models.js";
import type { RectCss, SizePt } from "../../domain/units.js";

/** Positions of every page in layout space (CSS px at the given zoom). */
export interface PagedLayout { readonly pages: readonly { readonly index: number; readonly rect: RectCss }[]; readonly widthCss: number; readonly heightCss: number }

/** Inputs for `layoutPages`. */
export interface PagedOptions {
  readonly zoom: number; readonly gapCss: number; readonly viewportWidthCss: number; readonly mode: PageLayoutMode; readonly current?: number;
  /** When given, every page takes whole device pixels (the size of its bitmap) and sits on a device pixel boundary, so the bitmap can be shown 1:1. */
  readonly devicePixelRatio?: number;
}

/** Points → CSS px factor at zoom 1. */
const CSS_PER_PT = 96 / 72;

/**
 * The width of the content: the viewport, or what the pages need when that is clearly more. Pages are rounded up to whole device pixels, so a
 * page that "fits the width" can be up to one device pixel wider than the room (fractional pixel ratios such as 1.5 make that 0.33 or 0.67 CSS px).
 * That excess is only margin (every row has `pad` on both sides), but as content width it would show a horizontal scrollbar for a document that
 * fits. A need less than one device pixel above the viewport therefore counts as fitting. Without a pixel ratio one CSS px is the unit.
 */
function contentWidth(viewportCss: number, neededCss: number, devicePixelRatio: number | undefined): number {
  // 1. One device pixel in CSS px: the smallest excess anyone could see
  const tolerance = 1 / (devicePixelRatio ?? 1);
  // 2. A need that is not clearly above the viewport (less than a device pixel, or no more at all) is the viewport itself
  if (neededCss - viewportCss < tolerance) return viewportCss;
  return neededCss;
}

/** Lays out pages for a mode: continuous column, single page, or two-page spreads with a cover. */
export function layoutPages(sizes: readonly SizePt[], o: PagedOptions): PagedLayout {
  // Zoom is clamped first so every size below stays sane
  const k = clampZoom(o.zoom) * CSS_PER_PT;
  const pad = o.gapCss;
  const pages: { index: number; rect: RectCss }[] = [];
  // No pages: an empty layout as wide as the viewport
  if (sizes.length === 0) return { pages, widthCss: o.viewportWidthCss, heightCss: 0 };
  // With a device pixel ratio a page is as many device pixels as its bitmap (the engine rounds up), and every position is snapped to a device pixel
  const dpr = o.devicePixelRatio;
  const scale = dpr === undefined ? 0 : renderScale(clampZoom(o.zoom), dpr);
  const plan = (i: number): { readonly w: number; readonly h: number } => planBitmap(sizes[i]?.w ?? 0, sizes[i]?.h ?? 0, scale);
  const w = (i: number): number => (dpr === undefined ? (sizes[i]?.w ?? 0) * k : plan(i).w / dpr);
  const h = (i: number): number => (dpr === undefined ? (sizes[i]?.h ?? 0) * k : plan(i).h / dpr);
  const snap = (v: number): number => (dpr === undefined ? v : snapToDevice(v, dpr));

  if (o.mode === "single") {
    // Only the current page, centred with a margin
    const i = Math.min(Math.max(o.current ?? 0, 0), sizes.length - 1);
    const cw = contentWidth(o.viewportWidthCss, w(i) + pad * 2, dpr);
    pages.push({ index: i, rect: { x: snap((cw - w(i)) / 2), y: pad, w: w(i), h: h(i) } });
    return { pages, widthCss: cw, heightCss: h(i) + pad * 2 };
  }

  // Rows: one page each (continuous) or spreads of two with the first page alone (facing, like a book cover)
  const rows: number[][] = [];
  if (o.mode === "facing") {
    rows.push([0]);
    for (let i = 1; i < sizes.length; i += 2) rows.push(i + 1 < sizes.length ? [i, i + 1] : [i]);
  } else {
    for (let i = 0; i < sizes.length; i++) rows.push([i]);
  }
  // A lone page in facing mode reserves the empty slot's width so spreads stay aligned
  const rowW = (r: readonly number[]): number => (o.mode === "facing" && r.length === 1 ? 2 * w(r[0] ?? 0) + pad : r.reduce((a, i) => a + w(i), 0) + pad * (r.length - 1));
  // Content is at least as wide as the viewport so narrow pages centre, and as wide as the widest row needs when that is clearly more (see `contentWidth`)
  const contentW = contentWidth(o.viewportWidthCss, Math.max(...rows.map((r) => rowW(r) + pad * 2)), dpr);
  let y = pad;
  for (const r of rows) {
    // A row is as tall as its tallest page; pages are centred horizontally
    const rh = Math.max(...r.map(h));
    let x = snap((contentW - rowW(r)) / 2);
    // The cover page sits in the right-hand slot of the first spread
    if (o.mode === "facing" && r.length === 1 && r[0] === 0) x += w(0) + pad;
    for (const i of r) {
      pages.push({ index: i, rect: { x, y, w: w(i), h: h(i) } });
      x += w(i) + pad;
    }
    y += rh + pad;
  }
  return { pages, widthCss: contentW, heightCss: y };
}

/** Inclusive range of pages intersecting the viewport (binary search; pages are ordered by y). */
export function visibleRange(layout: PagedLayout, scrollTopCss: number, viewportHeightCss: number): { readonly first: number; readonly last: number } | undefined {
  const p = layout.pages;
  if (p.length === 0) return undefined;
  const bottom = scrollTopCss + viewportHeightCss;
  // First page whose bottom edge is below the viewport top
  let lo = 0, hi = p.length - 1, first = p.length;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const r = p[mid]!.rect;
    if (r.y + r.h > scrollTopCss) { first = mid; hi = mid - 1; } else lo = mid + 1;
  }
  // Nothing intersects (scrolled past the end or into a gap)
  if (first >= p.length || p[first]!.rect.y >= bottom) return undefined;
  // Extend while the next page still starts above the viewport bottom
  let last = first;
  while (last + 1 < p.length && p[last + 1]!.rect.y < bottom) last++;
  return { first: p[first]!.index, last: p[last]!.index };
}

/** Page index at a content-space y, for the "page n of m" indicator. */
export function pageAt(layout: PagedLayout, yCss: number): number | undefined {
  // Linear scan is fine: called on scroll end, not per frame
  for (const p of layout.pages) if (yCss >= p.rect.y && yCss <= p.rect.y + p.rect.h) return p.index;
  return undefined;
}

/** Scroll offset that puts a page's top at the viewport top. */
export function scrollTopFor(layout: PagedLayout, page: number): number | undefined {
  return layout.pages.find((p) => p.index === page)?.rect.y;
}
