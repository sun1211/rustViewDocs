// The sheet viewer (architect §7.3): a canvas painter over a scroll area. It asks the sheet controller for tiles of
// cells near the viewport and draws them with `paintSheet`; selection, keyboard and links are handled here.
import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactElement } from "react";
import type { LinkTarget, SheetObjects } from "@viewdocs/core/domain";
import { MAX_COLS, drawingToSvg, parseSheetLocation, type GridMetrics } from "@viewdocs/core/features";
import type { SheetController } from "@viewdocs/react";
import { useDevicePixelRatio, useElement, useElementSize } from "../dom-hooks.js";
import { extendSelection, focusCell, moveCell, scrollToReveal, selectCell, type CellAddress, type MoveKey, type SheetSelection } from "../logic/sheet-selection.js";
import { paintSheet, readPalette, type ObjectImages, type SheetPalette } from "./sheet-painter.js";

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
  /** Theme name: palette colours are re-read when it changes. */
  readonly theme: string;
}

/** Rows and columns requested beyond the viewport so scrolling finds data ready. */
const PREFETCH_ROWS = 40;
const PREFETCH_COLS = 8;

/** The scrolling sheet. */
export function SheetViewer(props: SheetViewerProps): ReactElement {
  const { controller, version, zoom, showGridlines, selection, onSelection, hits, currentHit, reveal, onLink, theme } = props;
  const dpr = useDevicePixelRatio();
  const [scroller, scrollerRef] = useElement<HTMLDivElement>();
  const [canvas, canvasRef] = useElement<HTMLCanvasElement>();
  const size = useElementSize(scroller);
  const [scroll, setScroll] = useState({ x: 0, y: 0 });
  const [note, setNote] = useState<{ readonly text: string; readonly x: number; readonly y: number } | undefined>(undefined);
  const images = useObjectImages(controller?.objects);
  const palette = useRef<SheetPalette | undefined>(undefined);
  const dragging = useRef(false);
  const frame = useRef(0);
  const metrics = controller?.metrics;

  // Colours are read from the theme variables once per theme, not per repaint
  useEffect(() => { if (scroller) palette.current = readPalette(scroller); }, [scroller, theme]);

  // Scroll offsets in sheet px (the scroll area is scaled by the zoom)
  const handleScroll = useCallback(() => {
    // Offsets are divided by the zoom: the scroller is in screen px, the sheet in sheet px
    if (!scroller || frame.current !== 0) return;
    frame.current = requestAnimationFrame(() => {
      frame.current = 0;
      // The offsets are moved to whole device pixels so cell edges drawn from them stay sharp while scrolling
      setScroll({ x: Math.round(scroller.scrollLeft * dpr) / dpr / zoom, y: Math.round(scroller.scrollTop * dpr) / dpr / zoom });
    });
  }, [scroller, zoom, dpr]);

  // Paint whenever anything visible changed: scroll, size, data, selection, search marks, theme
  useEffect(() => {
    if (!canvas || !controller || !metrics || !palette.current || size.width === 0) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const width = size.width / zoom;
    const height = size.height / zoom;
    // 1. Back the canvas with device pixels and draw in sheet px
    resizeCanvas(canvas, size.width, size.height, dpr);
    ctx.setTransform(dpr * zoom, 0, 0, dpr * zoom, 0, 0);
    // 2. Ask for the cells around the viewport (cheap when they are already loaded)
    const view = { scrollXCss: scroll.x, scrollYCss: scroll.y, widthCss: width, heightCss: height };
    const body = metrics.visibleRange(view);
    controller.ensure({ firstRow: Math.max(0, body.firstRow - PREFETCH_ROWS), lastRow: body.lastRow + PREFETCH_ROWS, firstCol: Math.max(0, body.firstCol - PREFETCH_COLS), lastCol: body.lastCol + PREFETCH_COLS });
    for (const r of metrics.frozenRanges(view)) controller.ensure(r);
    // 3. Draw
    paintSheet({
      ctx, width, height, scrollX: scroll.x, scrollY: scroll.y, metrics, styles: controller.styles, cellAt: (r, c) => controller.cellAt(r, c),
      objects: controller.objects, images, palette: palette.current, showGridlines, active: selection.active, range: selection.range, hits, currentHit, deviceScale: dpr * zoom,
    });
  }, [canvas, controller, metrics, size, scroll, zoom, dpr, version, images, showGridlines, selection, hits, currentHit, theme]);

  // Bring a requested cell into view
  useEffect(() => {
    if (!scroller || !metrics || !reveal) return;
    const next = scrollToReveal(metrics, reveal, scroll, { width: size.width / zoom, height: size.height / zoom });
    scroller.scrollTo({ left: next.x * zoom, top: next.y * zoom });
    // Keyed by the request, not by the scroll position it causes
  }, [scroller, metrics, reveal?.nonce]);

  useEffect(() => () => { cancelAnimationFrame(frame.current); }, []);

  /** Cell under a pointer event, relative to the canvas. */
  const cellAtPointer = (event: PointerEvent): CellAddress | undefined => {
    // Reveal moves the smallest distance that shows the cell
    if (!canvas || !metrics) return undefined;
    const box = canvas.getBoundingClientRect();
    const view = { scrollXCss: scroll.x, scrollYCss: scroll.y, widthCss: size.width / zoom, heightCss: size.height / zoom };
    return metrics.hitTest(view, (event.clientX - box.left) / zoom, (event.clientY - box.top) / zoom);
  };

  const handlePointerDown = (event: PointerEvent): void => {
    // Cell under the pointer in sheet px
    // Press selects the cell (shift extends); a linked cell also activates its link
    const cell = cellAtPointer(event);
    if (!cell || !controller) return;
    dragging.current = true;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    onSelection(event.shiftKey ? extendSelection(selection, cell) : selectCell(cell));
    const link = controller.objects?.links.find((l) => l.row === cell.row && l.col === cell.col);
    if (link) onLink(linkTargetOf(link));
  };
  const handlePointerMove = (event: PointerEvent): void => {
    const cell = cellAtPointer(event);
    // Dragging extends the range from the active cell
    if (dragging.current && cell) onSelection(extendSelection(selection, cell));
    // Hovering a commented cell shows its note
    setNote(noteAt(controller?.objects, cell, event));
  };
  const handlePointerUp = (): void => { dragging.current = false; };
  const handleKeyDown = (event: KeyboardEvent): void => {
    // Dragging extends from the active cell
    // Hovering a commented cell shows its note
    if (!metrics || !controller?.geometry) return;
    const key = event.key as MoveKey;
    if (!MOVE_KEYS.has(key)) return;
    // Arrow keys move the active cell (shift extends the range); the view follows
    event.preventDefault();
    const pageRows = Math.max(1, Math.floor(size.height / zoom / metrics.geo.defaultRowHeightCss) - 2);
    // Plain keys move the active cell; Shift moves the free end of the range, so Shift+Right then Shift+Down grows both ways
    const from = event.shiftKey ? focusCell(selection) : selection.active;
    const to = moveCell(from, key, pageRows, controller.geometry.usedRows, controller.geometry.usedCols);
    onSelection(event.shiftKey ? extendSelection(selection, to) : selectCell(to));
    const next = scrollToReveal(metrics, to, scroll, { width: size.width / zoom, height: size.height / zoom });
    scroller?.scrollTo({ left: next.x * zoom, top: next.y * zoom });
  };

  const content = contentSize(metrics, zoom);
  return (
    <div className="vd-sheetwrap" data-testid="sheet-viewer">
      <div
        ref={scrollerRef}
        className="vd-sheetscroll"
        tabIndex={0}
        role="grid"
        aria-label="Sheet"
        onScroll={handleScroll}
        onKeyDown={handleKeyDown}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        data-testid="sheet-scroll"
      >
        <div style={{ position: "relative", width: content.width, height: content.height }}>
          <canvas ref={canvasRef} style={{ position: "sticky", top: 0, left: 0, width: size.width, height: size.height, display: "block" }} data-testid="sheet-canvas" />
        </div>
      </div>
      {renderNote(note)}
    </div>
  );
}

/** Keys that move the active cell. */
const MOVE_KEYS: ReadonlySet<string> = new Set(["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "PageUp", "PageDown", "Home", "End"]);

/** Scroll extent: the used area plus a margin, scaled by the zoom, plus the headings. */
function contentSize(metrics: GridMetrics | undefined, zoom: number): { readonly width: number; readonly height: number } {
  if (!metrics) return { width: 1, height: 1 };
  const c = metrics.contentSize();
  return { width: (c.w + metrics.rowHeaderWidthCss) * zoom, height: (c.h + metrics.colHeaderHeightCss) * zoom };
}

/** Sizes the canvas backing store for the device pixel ratio (only when it changed: resizing clears the canvas). */
function resizeCanvas(canvas: HTMLCanvasElement, cssWidth: number, cssHeight: number, dpr: number): void {
  // Setting width or height clears the canvas, so only change them when needed
  const w = Math.round(cssWidth * dpr);
  const h = Math.round(cssHeight * dpr);
  if (canvas.width !== w) canvas.width = w;
  if (canvas.height !== h) canvas.height = h;
  // Show it on exactly those device pixels: a CSS size that is not a whole number of them makes the browser resample the whole grid
  canvas.style.width = `${w / dpr}px`;
  canvas.style.height = `${h / dpr}px`;
}

/** The core link target for a sheet link: internal ones name a cell, external ones are URLs. */
function linkTargetOf(link: SheetObjects["links"][number]): LinkTarget {
  if (link.internal) {
    // "Sheet2!B3" names a sheet and a cell; a bare reference stays on the current sheet (empty sheet name)
    const loc = parseSheetLocation(link.target);
    return { kind: "cell", sheet: loc?.sheet ?? "", ref: loc?.ref ?? link.target };
  }
  return { kind: "url", url: link.target };
}

/** The note under the pointer, positioned next to it. */
function noteAt(objects: SheetObjects | undefined, cell: CellAddress | undefined, event: PointerEvent): { readonly text: string; readonly x: number; readonly y: number } | undefined {
  // Notes appear next to the pointer
  if (!objects || !cell) return undefined;
  const comment = objects.comments.find((c) => c.row === cell.row && c.col === cell.col);
  if (!comment) return undefined;
  const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
  return { text: comment.author ? `${comment.author}: ${comment.text}` : comment.text, x: event.clientX - box.left + 12, y: event.clientY - box.top + 12 };
}

/** The floating note, when hovering a commented cell. */
function renderNote(note: { readonly text: string; readonly x: number; readonly y: number } | undefined): ReactElement | undefined {
  if (!note) return undefined;
  return <div className="vd-sheetnote" style={{ left: note.x, top: note.y }} role="tooltip" data-testid="sheet-note">{note.text}</div>;
}

/** Loads chart drawings (SVG) and pictures into image elements; repaints when each one is ready. */
function useObjectImages(objects: SheetObjects | undefined): ObjectImages {
  // Objects are loaded once per sheet
  // URLs are revoked on cleanup
  const [images, setImages] = useState<ObjectImages>(new Map());
  const urls = useMemo(() => objects, [objects]);
  useEffect(() => {
    // A late load after cleanup is ignored
    // Each image repaints the sheet when it is ready
    if (!urls) { setImages(new Map()); return undefined; }
    const created: string[] = [];
    let cancelled = false;
    const loaded = new Map<string, CanvasImageSource>();
    const load = (key: string, url: string): void => {
      const img = new Image();
      // Add each image as it finishes so charts appear without waiting for the slowest picture
      img.onload = () => { if (!cancelled) { loaded.set(key, img); setImages(new Map(loaded)); } };
      img.src = url;
    };
    // Charts are vector drawings rendered through SVG; pictures come as bytes with a MIME type
    urls.charts.forEach((chart, i) => { load(`chart:${i}`, `data:image/svg+xml;charset=utf-8,${encodeURIComponent(drawingToSvg(chart.drawing))}`); });
    urls.images.forEach((image, i) => {
      const url = URL.createObjectURL(new Blob([image.bytes as BlobPart], { type: image.mime }));
      created.push(url);
      load(`image:${i}`, url);
    });
    return () => { cancelled = true; for (const u of created) URL.revokeObjectURL(u); };
  }, [urls]);
  return images;
}

/** Columns per row key (kept next to the viewer for search-mark callers). */
export function cellKey(row: number, col: number): number {
  return row * MAX_COLS + col;
}
