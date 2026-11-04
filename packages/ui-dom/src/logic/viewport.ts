// Pure viewport maths for the paged viewer: which pages to mount, which page is "current", and where to scroll.
import { pageAt, scrollTopFor, visibleRange, type PagedLayout } from "@viewdocs/core/features";

/** Pages mounted beyond the visible range on each side (their bitmaps load at lower priority). */
export const PAGE_BUFFER = 2;

/** What the scroll position implies. */
export interface ViewportState {
  /** Pages intersecting the viewport, inclusive; `undefined` when the viewport shows only gaps. */
  readonly visible: { readonly first: number; readonly last: number } | undefined;
  /** Page under the middle of the viewport (or the nearest visible one). */
  readonly current: number | undefined;
}

/** The visible range and current page for a scroll position. */
export function computeViewportState(layout: PagedLayout, scrollTopCss: number, viewportHeightCss: number): ViewportState {
  const visible = visibleRange(layout, scrollTopCss, viewportHeightCss);
  if (!visible) return { visible, current: undefined };
  // The page under the middle of the viewport is the one being read; in a gap, fall back to the first visible page
  const middle = pageAt(layout, scrollTopCss + viewportHeightCss / 2);
  return { visible, current: middle ?? visible.first };
}

/** The page indices to keep mounted: the visible range plus a buffer, clipped to the layout. */
export function mountedPages(layout: PagedLayout, visible: ViewportState["visible"]): readonly number[] {
  if (!visible) return [];
  // The layout lists only the pages it places (one in single mode), so intersect with it
  const placed = new Set(layout.pages.map((p) => p.index));
  const out: number[] = [];
  for (let i = visible.first - PAGE_BUFFER; i <= visible.last + PAGE_BUFFER; i++) if (placed.has(i)) out.push(i);
  return out;
}

/** Scroll offset for a request: the page top, or a point inside the page placed a third from the viewport top. */
export function scrollTargetFor(layout: PagedLayout, page: number, viewportHeightCss: number, offsetInPageCss: number | undefined): number | undefined {
  const top = scrollTopFor(layout, page);
  if (top === undefined) return undefined;
  // Without an offset the page top is aligned with the viewport top (with the page gap above it)
  if (offsetInPageCss === undefined) return Math.max(0, top - 16);
  return Math.max(0, top + offsetInPageCss - viewportHeightCss / 3);
}

/** Scroll position after the content height changed (zoom): keeps the same relative point in view. */
export function anchoredScrollTop(oldScrollTop: number, oldHeight: number, newHeight: number): number {
  // Nothing to preserve for an empty old document
  if (oldHeight <= 0) return 0;
  return (oldScrollTop / oldHeight) * newHeight;
}
