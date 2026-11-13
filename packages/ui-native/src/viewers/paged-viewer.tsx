// The paged viewer for Word, PDF, vector, design and slides (architect §6.5, §7.2): a virtualised list of page frames in one
// scrolling area. Only pages near the viewport are mounted; each loads its bitmap through the prioritised queue and cancels on leaving.
// Touch: one finger scrolls (both axes when zoomed in), two fingers pinch; the new zoom is rendered at the exact scale once it settles.
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactElement } from "react";
import { Animated, PixelRatio, ScrollView, View, type LayoutChangeEvent, type NativeScrollEvent, type NativeSyntheticEvent, type ScrollViewInstance } from "react-native";
import { GestureDetector, usePinchGesture } from "react-native-gesture-handler";
import type { FindHit, LinkTarget, SizePt } from "@viewdocs/core/domain";
import { anchoredScrollTop, computeViewportState, mountedPages, needsTiles, renderScale, scrollTargetFor, type PagedLayout, type ViewportState } from "@viewdocs/core/features";
import { hitsByPage } from "@viewdocs/react";
import { useInstanceRef } from "../logic/use-instance-ref.js";
import { useSettled } from "../logic/use-settled.js";
import { MAX_BASE_SIDE, PageFrame } from "./page-frame.js";

/** A request to scroll to a page (or to a point inside it). `nonce` makes repeated requests distinct. */
export interface ScrollRequest {
  readonly page: number;
  readonly nonce: number;
  /** Distance from the page top in layout px to bring into view (search hits). */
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
  /** A pinch ended: multiply the zoom by this factor. */
  readonly onZoomBy: (factor: number) => void;
  readonly onLink: (target: LinkTarget) => void;
  /** The viewport size changed (fit modes recompute the zoom from it). */
  readonly onViewportSize: (size: { readonly width: number; readonly height: number }) => void;
}

/** At very high zoom the tile plan follows the scroll position in steps of this many layout px (fewer re-renders). */
const TILE_SCROLL_STEP = 128;
/** Extra layout px around the viewport that are tiled too, so a short scroll finds sharp tiles ready. */
const TILE_MARGIN = 128;
/** Layout px per point at zoom 1 (96 dpi over 72 pt per inch). */
const CSS_PER_PT_AT_ZOOM_1 = 96 / 72;
/** New bitmaps are requested once the zoom has stood still this long (ms): a pinch changes it every frame and each value would cost a render. */
const ZOOM_SETTLE_MS = 120;

/** The scrolling page list. */
export function PagedViewer(props: PagedViewerProps): ReactElement {
  const { docId, revision, kind, sizes, layout, zoom, scrollRequest, hits, currentHit, onCurrentChange, onZoomBy, onLink, onViewportSize } = props;
  const dpr = PixelRatio.get();
  const [size, setSize] = useState({ width: 0, height: 0 });
  const [state, setState] = useState<ViewportState>({ visible: undefined, current: undefined });
  const vertical = useInstanceRef<ScrollViewInstance>();
  const horizontal = useInstanceRef<ScrollViewInstance>();
  const scrollTop = useRef(0);
  const scrollLeft = useRef(0);
  const lastHeight = useRef(layout.heightCss);
  const reportedPage = useRef(-1);
  // Scroll position in coarse steps, kept only while pages are tiled (it decides which tiles are requested)
  const [tileScroll, setTileScroll] = useState({ x: 0, y: 0 });
  const k = zoom * CSS_PER_PT_AT_ZOOM_1;
  // Bitmaps are requested at exactly the scale the pages have on screen (anything else is resampled and blurred), but only once the
  // zoom has settled; until then the previous bitmap is stretched to the page box
  const scale = useSettled(renderScale(zoom, dpr), ZOOM_SETTLE_MS);
  const firstSize = sizes[0];
  const tiled = firstSize !== undefined && needsTiles(firstSize.w, firstSize.h, scale, MAX_BASE_SIDE);
  const pinch = usePinchPreview(onZoomBy);

  // 1. Recompute what is visible; called on scroll and whenever the layout or viewport changes
  const refresh = useCallback(() => {
    const next = computeViewportState(layout, scrollTop.current, size.height);
    // Re-render only when the visible range actually changed (most scroll events change nothing)
    setState((old) => (sameRange(old, next) ? old : next));
    // While tiled, the tile plan follows the scroll position (quantised so most scroll events change nothing)
    if (tiled) {
      const x = Math.floor(scrollLeft.current / TILE_SCROLL_STEP) * TILE_SCROLL_STEP;
      const y = Math.floor(scrollTop.current / TILE_SCROLL_STEP) * TILE_SCROLL_STEP;
      setTileScroll((old) => (old.x === x && old.y === y ? old : { x, y }));
    }
    // Tell the screen about the page being read, once per change
    if (next.current !== undefined && next.current !== reportedPage.current) {
      reportedPage.current = next.current;
      onCurrentChange(next.current);
    }
  }, [layout, size.height, tiled, onCurrentChange]);

  const handleScroll = useCallback((event: NativeSyntheticEvent<NativeScrollEvent>) => {
    scrollTop.current = event.nativeEvent.contentOffset.y;
    refresh();
  }, [refresh]);
  const handleHorizontalScroll = useCallback((event: NativeSyntheticEvent<NativeScrollEvent>) => {
    scrollLeft.current = event.nativeEvent.contentOffset.x;
    if (tiled) refresh();
  }, [refresh, tiled]);
  const handleLayout = useCallback((event: LayoutChangeEvent) => {
    // The viewport changes with rotation and with the keyboard; fit modes recompute from it
    const { width, height } = event.nativeEvent.layout;
    setSize((old) => (old.width === width && old.height === height ? old : { width, height }));
    if (width > 0) onViewportSize({ width, height });
  }, [onViewportSize]);

  // 2. Keep the same part of the document in view when the content height changes (zoom, layout mode)
  useLayoutEffect(() => {
    // Only a change of the content height moves the scroll position; anchoring by ratio keeps the same part of the document in view
    // The viewport is re-evaluated either way, because a new layout or viewport size changes which pages are visible
    if (lastHeight.current !== layout.heightCss) {
      const y = anchoredScrollTop(scrollTop.current, lastHeight.current, layout.heightCss);
      vertical.current()?.scrollTo({ y, animated: false });
      scrollTop.current = y;
      lastHeight.current = layout.heightCss;
    }
    refresh();
  }, [layout, size.height, refresh]);

  // 3. Programmatic scrolls: outline, page box, search hits. A request is keyed by its nonce, not by the layout
  useEffect(() => {
    if (!scrollRequest) return;
    const top = scrollTargetFor(layout, scrollRequest.page, size.height, scrollRequest.offsetCss);
    if (top === undefined) return;
    vertical.current()?.scrollTo({ y: top, animated: scrollRequest.smooth === true });
    // Layout is read when the request arrives; a later layout change alone must not scroll again
  }, [scrollRequest?.nonce]);

  const mounted = mountedPages(layout, state.visible);
  const byPage = useMemo(() => hitsByPage(hits), [hits]);
  const placed = useMemo(() => new Map(layout.pages.map((p) => [p.index, p.rect])), [layout]);
  const viewLeft = tiled ? tileScroll.x : 0;
  const viewTop = tiled ? tileScroll.y : 0;
  const contentWidth = Math.max(layout.widthCss, size.width);
  return (
    <GestureDetector gesture={pinch.gesture}>
      <View style={{ flex: 1 }} onLayout={handleLayout} testID="paged-viewport" accessibilityLabel={`zoom ${zoom.toFixed(3)}`}>
        <ScrollView ref={horizontal.ref} horizontal bounces={false} scrollEventThrottle={16} onScroll={handleHorizontalScroll} showsHorizontalScrollIndicator={false} contentContainerStyle={{ width: contentWidth }} testID="paged-hscroll">
          <ScrollView ref={vertical.ref} style={{ width: contentWidth }} scrollEventThrottle={16} onScroll={handleScroll} testID="paged-scroll">
            <Animated.View style={pinch.style(layout, contentWidth)}>
              <View style={{ width: layout.widthCss, height: layout.heightCss }} testID="page-spacer">
                {mounted.map((index) => (
                  <FrameFor
                    key={index} docId={docId} revision={revision} kind={kind} index={index} sizes={sizes} placed={placed}
                    scale={scale} dpr={dpr} k={k} visible={isVisible(state, index)} hits={getPageHits(byPage, index)} currentHit={currentHit}
                    tiled={tiled} viewLeft={viewLeft} viewTop={viewTop} viewWidth={size.width} viewHeight={size.height} onLink={onLink}
                  />
                ))}
              </View>
            </Animated.View>
          </ScrollView>
        </ScrollView>
      </View>
    </GestureDetector>
  );
}

/** The pinch gesture and the style that shows its preview: the pages are scaled as a picture until the finger lifts, then the zoom commits. */
function usePinchPreview(onZoomBy: (factor: number) => void): { readonly gesture: ReturnType<typeof usePinchGesture>; readonly style: (layout: PagedLayout, contentWidth: number) => object } {
  const preview = useRef(new Animated.Value(1)).current;
  const [origin, setOrigin] = useState({ x: 0, y: 0 });
  const gesture = usePinchGesture({
    runOnJS: true,
    // 1. The pinch centre (in the content) is the point the preview grows from
    onActivate: (event) => { setOrigin({ x: event.focalX, y: event.focalY }); },
    // 2. While the fingers move the pages scale like a picture, which costs nothing
    onUpdate: (event) => { preview.setValue(event.scale); },
    // 3. When they lift the zoom commits and the preview resets; new bitmaps follow once the zoom settles
    onDeactivate: (event) => { onZoomBy(event.scale); preview.setValue(1); },
  });
  const style = useCallback((_layout: PagedLayout, _contentWidth: number) => ({ transform: [{ scale: preview }], transformOrigin: [origin.x, origin.y, 0] as [number, number, number] }), [preview, origin]);
  return { gesture, style };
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
  const rect = p.placed.get(p.index);
  const size = p.sizes[p.index];
  if (!rect || !size) return undefined;
  // The slice of this page in view (plus a margin), in points: only tiles inside it are requested at very high zoom.
  // Pages that are not tiled get no slice, so their props stay equal while scrolling
  const viewPt = p.tiled && p.visible ? slicePt(p, rect, size) : undefined;
  return (
    <PageFrame
      docId={p.docId} revision={p.revision} index={p.index} rect={rect} size={size} scale={p.scale} dpr={p.dpr} cssPerPt={p.k}
      visible={p.visible} kind={p.kind} hits={p.hits} currentHit={p.currentHit} viewPt={viewPt} onLink={p.onLink}
    />
  );
}

/** The part of a page inside the (quantised) viewport and its margin, in points; undefined when none of it is in view. */
function slicePt(p: FrameForProps, rect: { readonly x: number; readonly y: number }, size: SizePt): { x: number; y: number; w: number; h: number } | undefined {
  // 1. The visible window plus a margin, converted from layout px of the content to points of the page, and clipped to the page
  const x0 = Math.max(0, (p.viewLeft - TILE_MARGIN - rect.x) / p.k);
  const x1 = Math.min(size.w, (p.viewLeft + p.viewWidth + TILE_MARGIN - rect.x) / p.k);
  const y0 = Math.max(0, (p.viewTop - TILE_MARGIN - rect.y) / p.k);
  const y1 = Math.min(size.h, (p.viewTop + p.viewHeight + TILE_MARGIN - rect.y) / p.k);
  // 2. An empty slice means the page is scrolled out of view
  if (x1 <= x0 || y1 <= y0) return undefined;
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}
