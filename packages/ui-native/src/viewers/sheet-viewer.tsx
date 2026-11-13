// The sheet viewer (architect §7.3, §6.5): a Skia painter over a scroll area. It asks the sheet controller for tiles of cells near the
// viewport and draws them with `paintSheet` (the same drawing rules as the desktop painter); a tap selects a cell, links and notes
// open from the selection. Nothing here decides geometry: that is core's `GridMetrics`.
import { useCallback, useEffect, useMemo, useState, type ReactElement } from "react";
import { PixelRatio, Pressable, ScrollView, View, type LayoutChangeEvent, type NativeScrollEvent, type NativeSyntheticEvent, type ScrollViewInstance } from "react-native";
import { Canvas, Picture, Skia, type SkImage, type SkPicture } from "@shopify/react-native-skia";
import type { LinkTarget } from "@viewdocs/core/domain";
import { MAX_COLS, scrollToReveal, selectCell, type SheetSelection } from "@viewdocs/core/features";
import type { SheetController } from "@viewdocs/react";
import { useInstanceRef } from "../logic/use-instance-ref.js";
import { useTheme } from "../theme/theme-context.js";
import { loadObjectImages } from "./object-images.js";
import { paintSheet, type SheetPalette } from "./sheet-painter.js";
import { SkiaContext2D } from "./skia-context.js";

/** A request to bring a cell into view and select it (go-to, search hit). */
export interface RevealRequest {
  readonly row: number;
  readonly col: number;
  readonly nonce: number;
}

/** Props of the sheet viewer. */
export interface SheetViewerProps {
  readonly controller: SheetController | undefined;
  /** Changes when the controller received data (the cue to repaint). */
  readonly version: number;
  readonly zoom: number;
  readonly showGridlines: boolean;
  readonly selection: SheetSelection;
  readonly onSelection: (selection: SheetSelection) => void;
  readonly hits: ReadonlySet<number>;
  readonly currentHit: number | undefined;
  readonly reveal: RevealRequest | undefined;
  readonly onLink: (target: LinkTarget) => void;
}

/** Rows and columns requested beyond the viewport so scrolling finds data ready. */
const PREFETCH_ROWS = 40;
const PREFETCH_COLS = 8;

/** The scrolling sheet. */
export function SheetViewer(props: SheetViewerProps): ReactElement {
  const { controller, version, zoom, showGridlines, selection, onSelection, hits, currentHit, reveal, onLink } = props;
  const theme = useTheme();
  const dpr = PixelRatio.get();
  const [size, setSize] = useState({ width: 0, height: 0 });
  // Scroll offsets in sheet px (the scroll area is scaled by the zoom)
  const [scroll, setScroll] = useState({ x: 0, y: 0 });
  const vertical = useInstanceRef<ScrollViewInstance>();
  const horizontal = useInstanceRef<ScrollViewInstance>();
  const metrics = controller?.metrics;
  const images = useObjectImages(controller?.objects);
  const palette = useMemo<SheetPalette>(() => createPalette(theme.colors), [theme.colors]);

  // 1. Request the cells in view plus a margin, whenever the view or the sheet changes
  useEffect(() => {
    if (!controller || !metrics || size.width <= 0) return;
    const range = metrics.visibleRange({ scrollXCss: scroll.x, scrollYCss: scroll.y, widthCss: size.width / zoom, heightCss: size.height / zoom });
    controller.ensure({ firstRow: Math.max(0, range.firstRow - PREFETCH_ROWS), lastRow: range.lastRow + PREFETCH_ROWS, firstCol: Math.max(0, range.firstCol - PREFETCH_COLS), lastCol: range.lastCol + PREFETCH_COLS });
  }, [controller, metrics, version, scroll, size, zoom]);

  // 2. Record what the painter draws as a picture; the canvas just shows it
  const picture = useMemo<SkPicture | undefined>(() => {
    // The painter works in sheet px, so one scale here replaces a scale in every drawing instruction
    if (!controller || !metrics || size.width <= 0 || size.height <= 0) return undefined;
    const recorder = Skia.PictureRecorder();
    const canvas = recorder.beginRecording(Skia.XYWHRect(0, 0, size.width, size.height));
    // The painter works in sheet px: scale once here instead of in every instruction
    canvas.scale(zoom, zoom);
    paintSheet({
      ctx: new SkiaContext2D(canvas), width: size.width / zoom, height: size.height / zoom, scrollX: scroll.x, scrollY: scroll.y, metrics,
      styles: controller.styles, cellAt: (r, c) => controller.cellAt(r, c), objects: controller.objects, images, palette, showGridlines,
      active: selection.active, range: selection.range, hits, currentHit, deviceScale: dpr * zoom,
    });
    return recorder.finishRecordingAsPicture();
  }, [controller, metrics, version, size, zoom, scroll, selection, hits, currentHit, showGridlines, palette, images, dpr]);
  // Free the native picture when it is replaced or the viewer goes away
  useEffect(() => () => { picture?.dispose(); }, [picture]);

  // 3. A reveal request scrolls the cell into view (go-to, search hit) and moves the scroll area to match
  useEffect(() => {
    if (!reveal || !metrics) return;
    const next = scrollToReveal(metrics, { row: reveal.row, col: reveal.col }, scroll, { width: size.width / zoom, height: size.height / zoom });
    if (next.x === scroll.x && next.y === scroll.y) return;
    horizontal.current()?.scrollTo({ x: next.x * zoom, animated: false });
    vertical.current()?.scrollTo({ y: next.y * zoom, animated: false });
    setScroll(next);
    // A request is keyed by its nonce, not by the scroll position
  }, [reveal?.nonce]);

  const handleLayout = useCallback((e: LayoutChangeEvent) => {
    const { width, height } = e.nativeEvent.layout;
    setSize((old) => (old.width === width && old.height === height ? old : { width, height }));
  }, []);
  const handleScroll = useCallback((e: NativeSyntheticEvent<NativeScrollEvent>) => {
    // The offsets are divided by the zoom (the scroller is in screen px, the sheet in sheet px) and moved to whole device pixels so cell edges stay sharp
    const x = e.nativeEvent.contentOffset.x;
    setScroll((old) => ({ x: Math.round((x / zoom) * dpr * zoom) / (dpr * zoom), y: old.y }));
  }, [zoom, dpr]);
  const handleVerticalScroll = useCallback((e: NativeSyntheticEvent<NativeScrollEvent>) => {
    const y = e.nativeEvent.contentOffset.y;
    setScroll((old) => ({ x: old.x, y: Math.round((y / zoom) * dpr * zoom) / (dpr * zoom) }));
  }, [zoom, dpr]);
  const handleTap = useCallback((locationX: number, locationY: number) => {
    // A tap lands in scroll-content px: convert to viewport sheet px, ask core which cell is there, and select it
    if (!controller || !metrics) return;
    const cell = metrics.hitTest({ scrollXCss: scroll.x, scrollYCss: scroll.y, widthCss: size.width / zoom, heightCss: size.height / zoom }, locationX / zoom - scroll.x, locationY / zoom - scroll.y);
    if (!cell) return;
    onSelection(selectCell(cell));
    // A cell with a link opens it through the policy in core
    const link = controller.objects?.links.find((l) => l.row === cell.row && l.col === cell.col);
    if (link) onLink(toLinkTarget(link));
  }, [controller, metrics, scroll, size, zoom, onSelection, onLink]);

  const content = metrics?.contentSize() ?? { w: 0, h: 0 };
  return (
    <View style={{ flex: 1, backgroundColor: theme.colors.page }} onLayout={handleLayout} testID="sheet-viewport">
      <Canvas style={{ position: "absolute", left: 0, top: 0, width: size.width, height: size.height }} pointerEvents="none" testID="sheet-canvas">
        {renderPicture(picture)}
      </Canvas>
      <ScrollView ref={horizontal.ref} horizontal bounces={false} scrollEventThrottle={16} onScroll={handleScroll} contentContainerStyle={{ width: Math.max(size.width, content.w * zoom + 46 * zoom) }} testID="sheet-hscroll">
        <ScrollView ref={vertical.ref} style={{ width: Math.max(size.width, content.w * zoom + 46 * zoom) }} bounces={false} scrollEventThrottle={16} onScroll={handleVerticalScroll} testID="sheet-scroll">
          <Pressable style={{ width: content.w * zoom + 46 * zoom, height: content.h * zoom + 20 * zoom }} onPress={(e) => { handleTap(e.nativeEvent.locationX, e.nativeEvent.locationY); }} accessibilityLabel="sheet grid" testID="sheet-grid" />
        </ScrollView>
      </ScrollView>
    </View>
  );
}

/** The recorded picture, once the sheet is loaded. */
function renderPicture(picture: SkPicture | undefined): ReactElement | undefined {
  if (!picture) return undefined;
  return <Picture picture={picture} />;
}

/** Pictures and charts of the sheet as images, rebuilt only when the objects change; the images are freed with them. */
function useObjectImages(objects: SheetControllerObjects): ReadonlyMap<string, SkImage> {
  const images = useMemo(() => (objects ? loadObjectImages(objects) : new Map<string, SkImage>()), [objects]);
  useEffect(() => () => { for (const img of images.values()) img.dispose(); }, [images]);
  return images;
}

/** The objects type the controller returns. */
type SheetControllerObjects = SheetController["objects"];

/** The painter's colours from the theme. */
function createPalette(c: ReturnType<typeof useTheme>["colors"]): SheetPalette {
  return { page: c.page, ink: c["page-ink"], header: c.sidebar, headerInk: c["text-muted"], border: c.border, gridline: c.gridline, accent: c.accent, accentTint: c["accent-tint"], hit: c.hit, hitCurrent: c["hit-current"], font: "System" };
}

/** A sheet link as a link target for core's policy. */
function toLinkTarget(link: { readonly target: string; readonly internal: boolean }): LinkTarget {
  // Internal links name a place ("Sheet2!A1"); the others are URLs core classifies
  if (link.internal) {
    const bang = link.target.lastIndexOf("!");
    if (bang > 0) return { kind: "cell", sheet: link.target.slice(0, bang).replace(/^'|'$/g, ""), ref: link.target.slice(bang + 1) };
    return { kind: "bookmark", name: link.target };
  }
  return { kind: "url", url: link.target };
}

/** The key a cell has in the hit set. */
export function cellKey(row: number, col: number): number {
  return row * MAX_COLS + col;
}
