// The paged viewer for Word and Slides (architect §6.5, §7.2): a virtualised list of page frames in one scroll area.
// Only pages near the viewport are mounted; each loads its bitmap through the prioritised queue and cancels on leaving.
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactElement } from "react";
import type { FindHit, LinkTarget, SizePt } from "@viewdocs/core/domain";
import { needsTiles, renderScale, type PagedLayout } from "@viewdocs/core/features";
import { hitsByPage, useViewer } from "@viewdocs/react";
import { useDevicePixelRatio, useElement, useElementSize, useSettled } from "../dom-hooks.js";
import { anchoredScrollTop, computeViewportState, mountedPages, scrollTargetFor, type ViewportState } from "../logic/viewport.js";
import { MAX_BASE_SIDE, PageFrame } from "./page-frame.js";
import { positionFromNode } from "./text-layer.js";

/** A request to scroll to a page (or to a point inside it). `nonce` makes repeated requests distinct. */
export interface ScrollRequest {
  readonly page: number;
  readonly nonce: number;
  /** Distance from the page top in CSS px to bring into view (search hits). */
  readonly offsetCss?: number | undefined;
  readonly smooth?: boolean | undefined;
}

/** Props of the paged viewer. */
export interface PagedViewerProps {
  readonly docId: string;
  readonly revision: number;
  readonly kind: "word" | "pdf" | "vector" | "design" | "slides";
  readonly sizes: readonly SizePt[];
  readonly layout: PagedLayout;
  readonly zoom: number;
  readonly scrollRequest: ScrollRequest | undefined;
  readonly hits: readonly FindHit[];
  readonly currentHit: FindHit | undefined;
  /** The page under the middle of the viewport changed (continuous scrolling). */
  readonly onCurrentChange: (page: number) => void;
  /** Ctrl+wheel or pinch: multiply the zoom by this factor. */
  readonly onZoomBy: (factor: number) => void;
  readonly onLink: (target: LinkTarget) => void;
  /** The viewport size changed (fit modes recompute the zoom from it). */
  readonly onViewportSize: (size: { readonly width: number; readonly height: number }) => void;
}

/** Wheel sensitivity for Ctrl+wheel / pinch zoom: the zoom factor is exp(-deltaY * this). */
const WHEEL_ZOOM_RATE = 0.0025;
/** At very high zoom the tile plan follows the scroll position in steps of this many CSS px (fewer re-renders). */
const TILE_SCROLL_STEP = 128;
/** Extra CSS px around the viewport that are tiled too, so a short scroll finds sharp tiles ready. */
const TILE_MARGIN = 128;
/** CSS px per point at zoom 1 (96 dpi over 72 pt per inch). */
const CSS_PER_PT_AT_ZOOM_1 = 96 / 72;
/** New bitmaps are requested once the zoom has stood still this long (ms): a wheel or pinch zoom changes it every frame and each value would cost a render. */
const ZOOM_SETTLE_MS = 90;

/** The scrolling page list. */
export function PagedViewer(props: PagedViewerProps): ReactElement {
  // Scroll position lives in refs; only the visible range is state
  // The spacer has the full document size so the scrollbar is right
  const { docId, revision, kind, sizes, layout, zoom, scrollRequest, hits, currentHit, onCurrentChange, onZoomBy, onLink, onViewportSize } = props;
  const viewer = useViewer();
  const dpr = useDevicePixelRatio();
  const [viewport, viewportRef] = useElement<HTMLDivElement>();
  const size = useElementSize(viewport);
  const [state, setState] = useState<ViewportState>({ visible: undefined, current: undefined });
  const scrollTop = useRef(0);
  const lastHeight = useRef(layout.heightCss);
  const frame = useRef(0);
  const reportedPage = useRef(-1);
  // Scroll position in coarse steps, kept only while pages are tiled (it decides which tiles are requested)
  const [tileScroll, setTileScroll] = useState({ x: 0, y: 0 });
  const k = zoom * CSS_PER_PT_AT_ZOOM_1;
  // Bitmaps are requested at exactly the scale the pages have on screen (anything else is resampled and blurred), but only once the zoom has settled;
  // until then the previous bitmap is stretched to the page box
  const scale = useSettled(renderScale(zoom, dpr), ZOOM_SETTLE_MS);
  const firstSize = sizes[0];
  const tiled = firstSize !== undefined && needsTiles(firstSize.w, firstSize.h, scale, MAX_BASE_SIDE);

  // Report the measured viewport so the screen can compute fit zoom
  useEffect(() => { if (size.width > 0) onViewportSize(size); }, [size, onViewportSize]);

  // Recompute what is visible; called on scroll (once per animation frame) and whenever the layout or viewport changes
  const refresh = useCallback(() => {
    if (!viewport) return;
    scrollTop.current = viewport.scrollTop;
    // The client size changes when scrollbars come and go, which a ResizeObserver does not report: tell the screen
    // (it ignores equal sizes) so "fit" modes are computed from the area the pages can really use
    onViewportSize({ width: viewport.clientWidth, height: viewport.clientHeight });
    const next = computeViewportState(layout, viewport.scrollTop, viewport.clientHeight);
    // Re-render only when the visible range actually changed (most scroll events change nothing)
    setState((old) => (sameRange(old, next) ? old : next));
    // While tiled, the tile plan follows the scroll position (quantised so most scroll events change nothing)
    if (tiled) {
      const x = Math.floor(viewport.scrollLeft / TILE_SCROLL_STEP) * TILE_SCROLL_STEP;
      const y = Math.floor(viewport.scrollTop / TILE_SCROLL_STEP) * TILE_SCROLL_STEP;
      setTileScroll((old) => (old.x === x && old.y === y ? old : { x, y }));
    }
    // Tell the screen about the page being read, once per change
    if (next.current !== undefined && next.current !== reportedPage.current) {
      reportedPage.current = next.current;
      onCurrentChange(next.current);
    }
  }, [viewport, layout, onCurrentChange, onViewportSize, tiled]);

  // Scroll events are batched to one refresh per frame
  const handleScroll = useCallback(() => {
    if (frame.current !== 0) return;
    frame.current = requestAnimationFrame(() => { frame.current = 0; refresh(); });
  }, [refresh]);

  // Keep the same part of the document in view when the content height changes (zoom, layout mode)
  useLayoutEffect(() => {
    // Fewer renders: a frame is requested at most once per animation frame
    if (viewport && lastHeight.current !== layout.heightCss) {
      viewport.scrollTop = anchoredScrollTop(scrollTop.current, lastHeight.current, layout.heightCss);
      lastHeight.current = layout.heightCss;
    }
    refresh();
  }, [viewport, layout, size.height, refresh]);

  // Programmatic scrolls: outline, page box, search hits
  useEffect(() => {
    if (!viewport || !scrollRequest) return;
    const top = scrollTargetFor(layout, scrollRequest.page, viewport.clientHeight, scrollRequest.offsetCss);
    if (top === undefined) return;
    viewport.scrollTo({ top, behavior: scrollRequest.smooth === true ? "smooth" : "auto" });
    // The request is keyed by its nonce, not by the layout: a layout change alone must not scroll again
  }, [viewport, scrollRequest?.nonce]);

  // Ctrl+wheel (and trackpad pinch, which Chromium reports as ctrl+wheel) zooms; the listener must be non-passive to cancel the page zoom
  useEffect(() => {
    // Anchoring uses the ratio of old to new content height
    // A new request scrolls once per nonce
    if (!viewport) return undefined;
    const onWheel = (event: WheelEvent): void => {
      if (!event.ctrlKey) return;
      event.preventDefault();
      onZoomBy(Math.exp(-event.deltaY * WHEEL_ZOOM_RATE));
    };
    viewport.addEventListener("wheel", onWheel, { passive: false });
    return () => { viewport.removeEventListener("wheel", onWheel); };
  }, [viewport, onZoomBy]);

  // Copy: map the DOM selection to document positions so the engine assembles the text (paragraphs, tabs, tables)
  useEffect(() => {
    // Zoom gesture: ctrl plus wheel
    // Plain wheel scrolls the page list natively
    if (!viewport) return undefined;
    const onCopy = (event: ClipboardEvent): void => {
      // Without ctrl the event is left alone
      const sel = window.getSelection();
      if (!sel || sel.isCollapsed || !sel.anchorNode || !sel.focusNode) return;
      const anchor = positionFromNode(sel.anchorNode, sel.anchorOffset);
      const focus = positionFromNode(sel.focusNode, sel.focusOffset);
      if (!anchor || !focus) return;
      // The engine builds the text and the host writes the clipboard; the browser's own copy is suppressed
      event.preventDefault();
      void viewer.selectText(docId, anchor, focus).then(() => viewer.copySelection(docId));
    };
    document.addEventListener("copy", onCopy);
    return () => { document.removeEventListener("copy", onCopy); };
  }, [viewport, viewer, docId]);

  useEffect(() => () => { cancelAnimationFrame(frame.current); }, []);

  const mounted = mountedPages(layout, state.visible);
  const byPage = useMemo(() => hitsByPage(hits), [hits]);
  const placed = useMemo(() => new Map(layout.pages.map((p) => [p.index, p.rect])), [layout]);
  const viewLeft = tiled ? tileScroll.x : 0;
  const viewTop = tiled ? tileScroll.y : 0;

  return (
    <div ref={viewportRef} className="vd-viewport" tabIndex={0} onScroll={handleScroll} data-testid="paged-viewport" data-zoom={zoom.toFixed(3)}>
      <div style={{ position: "relative", width: getSpacerWidth(layout.widthCss, size.width), height: layout.heightCss }} data-testid="page-spacer">
        {mounted.map((index) => (
          <FrameFor
            key={index}
            docId={docId}
            revision={revision}
            kind={kind}
            index={index}
            sizes={sizes}
            placed={placed}
            scale={scale}
            dpr={dpr}
            k={k}
            visible={isVisible(state, index)}
            hits={getPageHits(byPage, index)}
            currentHit={currentHit}
            tiled={tiled}
            viewLeft={viewLeft}
            viewTop={viewTop}
            viewWidth={size.width}
            viewHeight={size.height}
            onLink={onLink}
          />
        ))}
      </div>
    </div>
  );
}

/** Shared empty list so frames without hits keep equal props (memoised frames skip re-rendering). */
const EMPTY_HITS: readonly (FindHit & { readonly kind: "paged" })[] = [];

/** The hits on one page (a shared empty list when there are none). */
function getPageHits(byPage: ReturnType<typeof hitsByPage>, index: number): readonly (FindHit & { readonly kind: "paged" })[] {
  return byPage.get(index) ?? EMPTY_HITS;
}

/** True when two viewport states show the same pages. */
function sameRange(a: ViewportState, b: ViewportState): boolean {
  return a.visible?.first === b.visible?.first && a.visible?.last === b.visible?.last && a.current === b.current;
}

/** True when the page is inside the visible range (not just buffered). */
function isVisible(state: ViewportState, index: number): boolean {
  return state.visible !== undefined && index >= state.visible.first && index <= state.visible.last;
}

/** Props of the adapter between the list and a frame. */
interface FrameForProps {
  readonly docId: string;
  readonly revision: number;
  readonly kind: "word" | "pdf" | "vector" | "design" | "slides";
  readonly index: number;
  readonly sizes: readonly SizePt[];
  readonly placed: ReadonlyMap<number, { readonly x: number; readonly y: number; readonly w: number; readonly h: number }>;
  readonly scale: number;
  readonly dpr: number;
  readonly k: number;
  readonly visible: boolean;
  readonly hits: readonly (FindHit & { readonly kind: "paged" })[];
  readonly currentHit: FindHit | undefined;
  readonly tiled: boolean;
  readonly viewLeft: number;
  readonly viewTop: number;
  readonly viewWidth: number;
  readonly viewHeight: number;
  readonly onLink: (target: LinkTarget) => void;
}

/** Resolves a page's rectangle and size, and the part of it in view, then renders the frame. */
function FrameFor(p: FrameForProps): ReactElement | undefined {
  // Only tiles inside this slice are requested at very high zoom
  // Pages outside the viewport get no slice
  const rect = p.placed.get(p.index);
  const size = p.sizes[p.index];
  if (!rect || !size) return undefined;
  // The slice of this page in view (plus a margin), in points: only tiles inside it are requested at very high zoom.
  // Pages that are not tiled get no slice, so their props stay equal while scrolling
  const viewPt = p.tiled && p.visible ? slicePt(p, rect, size) : undefined;
  return (
    <PageFrame
      docId={p.docId}
      revision={p.revision}
      index={p.index}
      rect={rect}
      size={size}
      scale={p.scale}
      dpr={p.dpr}
      cssPerPt={p.k}
      visible={p.visible}
      kind={p.kind}
      hits={p.hits}
      currentHit={p.currentHit}
      viewPt={viewPt}
      onLink={p.onLink}
    />
  );
}

/** The part of a page inside the (quantised) viewport and its margin, in points; undefined when none of it is in view. */
function slicePt(p: FrameForProps, rect: { readonly x: number; readonly y: number }, size: SizePt): { x: number; y: number; w: number; h: number } | undefined {
  // 1. The visible window plus a margin, converted from CSS pixels of the content to points of the page, and clipped to the page
  const x0 = Math.max(0, (p.viewLeft - TILE_MARGIN - rect.x) / p.k);
  const x1 = Math.min(size.w, (p.viewLeft + p.viewWidth + TILE_MARGIN - rect.x) / p.k);
  const y0 = Math.max(0, (p.viewTop - TILE_MARGIN - rect.y) / p.k);
  const y1 = Math.min(size.h, (p.viewTop + p.viewHeight + TILE_MARGIN - rect.y) / p.k);
  // 2. An empty slice means the page is scrolled out of view
  if (x1 <= x0 || y1 <= y0) return undefined;
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

/**
 * The CSS width of the page spacer. While the content fits it is the viewport's own width (`100%`), so it can never be wider than the room that
 * is really there: `clientWidth`, which the layout is computed from, is rounded to a whole pixel and can be up to half a pixel more than that
 * room, and at a fractional pixel ratio such an excess shows as a horizontal scrollbar. Wider content (zoomed in) gets its width in CSS px.
 */
function getSpacerWidth(contentCss: number, viewportCss: number): string | number {
  // Content that is not wider than the measured viewport fits; core already counts a sub-device-pixel excess as fitting
  if (contentCss <= viewportCss) return "100%";
  return contentCss;
}
