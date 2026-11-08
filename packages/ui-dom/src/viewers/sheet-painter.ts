// Draws a sheet window on a canvas from data core decided (architect §6.5: "the painter has no layout logic of its own").
// Visible range, frozen panes, merges, overflow and clipping come from `features/grid-view`; this file only draws.
// Engine: $GRIDCRAFT ui-egui grid painting rules (reference only).
import type { CellRange, CellView, SheetObjects, StyleRecord } from "@viewdocs/core/domain";
import { MAX_COLS, colLabel, effectiveAlign, overflowColumns, shouldShowHashes, type GridMetrics } from "@viewdocs/core/features";

/** Colours the painter needs, read once per theme from the CSS variables. */
export interface SheetPalette {
  readonly page: string;
  readonly ink: string;
  readonly header: string;
  readonly headerInk: string;
  readonly border: string;
  readonly gridline: string;
  readonly accent: string;
  readonly accentTint: string;
  readonly hit: string;
  readonly hitCurrent: string;
  readonly font: string;
}

/** Reads the palette from the computed style of `el` (theme variables are set on the document root). */
export function readPalette(el: HTMLElement): SheetPalette {
  // Reads computed values so dark mode needs no second code path
  const style = getComputedStyle(el);
  const v = (name: string): string => style.getPropertyValue(name).trim();
  return {
    page: v("--page"), ink: v("--page-ink"), header: v("--sidebar"), headerInk: v("--text-muted"), border: v("--border"), gridline: v("--gridline"),
    accent: v("--accent"), accentTint: v("--accent-tint"), hit: v("--hit"), hitCurrent: v("--hit-current"), font: v("--font-sans"),
  };
}

/** Images and drawings that finished loading, by object key. */
export type ObjectImages = ReadonlyMap<string, CanvasImageSource>;

/** Everything one paint needs. Sizes are in sheet CSS px (already divided by the sheet zoom). */
export interface SheetPaint {
  readonly ctx: CanvasRenderingContext2D;
  readonly width: number;
  readonly height: number;
  readonly scrollX: number;
  readonly scrollY: number;
  readonly metrics: GridMetrics;
  readonly styles: readonly StyleRecord[];
  readonly cellAt: (row: number, col: number) => CellView | undefined;
  readonly objects: SheetObjects | undefined;
  readonly images: ObjectImages;
  readonly palette: SheetPalette;
  readonly showGridlines: boolean;
  readonly active: { readonly row: number; readonly col: number } | undefined;
  readonly range: CellRange | undefined;
  /** Keys (`row * MAX_COLS + col`) of cells matched by the search. */
  readonly hits: ReadonlySet<number>;
  readonly currentHit: number | undefined;
  /** Device pixels per sheet px (device pixel ratio times zoom): rectangle edges and lines are moved onto whole device pixels so they stay sharp. Default 1. */
  readonly deviceScale?: number | undefined;
}

/** A sheet-px coordinate moved to the nearest whole device pixel: an edge that falls between two device pixels is drawn as a soft two-pixel band. */
function crisp(p: SheetPaint, v: number): number {
  const s = p.deviceScale ?? 1;
  return Math.round(v * s) / s;
}

/** Fills a rectangle whose four edges sit on whole device pixels (adjacent cells then share exact edges, so no seams or soft borders). */
function fillCrisp(p: SheetPaint, x: number, y: number, w: number, h: number): void {
  // Snap both corners, not the size, so neighbours that touch keep touching
  const x0 = crisp(p, x), y0 = crisp(p, y);
  p.ctx.fillRect(x0, y0, crisp(p, x + w) - x0, crisp(p, y + h) - y0);
}

/** A gridline along the right or bottom edge of a box: `thick` sheet px (a whole number of device pixels, at least one) wide, inside the box. */
function edgeCrisp(p: SheetPaint, x: number, y: number, w: number, h: number, side: "right" | "bottom"): void {
  const s = p.deviceScale ?? 1;
  const thick = Math.max(1, Math.round(s)) / s;
  if (side === "right") { const x1 = crisp(p, x + w); fillCrisp(p, x1 - thick, y, thick, h); } else { const y1 = crisp(p, y + h); fillCrisp(p, x, y1 - thick, w, thick); }
}

/** Width cache for text measurement (measuring dominates a repaint otherwise); bounded so it cannot grow without limit. */
const WIDTHS = new Map<string, number>();
const MAX_WIDTH_ENTRIES = 8000;

/** Measures text with the context's current font, with a small cache. */
function measure(ctx: CanvasRenderingContext2D, text: string): number {
  // Same font and text, same width
  const key = `${ctx.font}|${text}`;
  const known = WIDTHS.get(key);
  if (known !== undefined) return known;
  const width = ctx.measureText(text).width;
  // Evict everything when full: simpler than LRU and the cache refills within one repaint
  if (WIDTHS.size >= MAX_WIDTH_ENTRIES) WIDTHS.clear();
  WIDTHS.set(key, width);
  return width;
}

/** CSS font for a style: points to px (96/72), with the document's family first and a sans fallback. */
function fontFor(style: StyleRecord | undefined, palette: SheetPalette): string {
  const f = style?.font;
  const size = Math.round(((f?.size ?? 11) * 96) / 72);
  return `${f?.italic ? "italic " : ""}${f?.bold ? "bold " : ""}${size}px "${f?.name ?? "Carlito"}", ${palette.font}`;
}

/** Paints the whole sheet: background, frozen and scrolling regions, headings, selection. */
export function paintSheet(p: SheetPaint): void {
  const { ctx, width, height, metrics, palette } = p;
  // Pictures and charts drawn smaller than they are are averaged (the browser's default quality only samples a few source pixels)
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  // 1. Clear to the page colour
  ctx.fillStyle = palette.page;
  ctx.fillRect(0, 0, width, height);
  const view = { scrollXCss: p.scrollX, scrollYCss: p.scrollY, widthCss: width, heightCss: height };
  const rhw = metrics.rowHeaderWidthCss;
  const chh = metrics.colHeaderHeightCss;
  const frozenW = metrics.colX(metrics.freezeCols);
  const frozenH = metrics.rowY(metrics.freezeRows);
  // 2. Regions, drawn body first so the frozen strips cover it: [clip rect, cell range]
  const body = metrics.visibleRange(view);
  const regions: { clip: [number, number, number, number]; range: CellRange }[] = [
    { clip: [rhw + frozenW, chh + frozenH, width, height], range: body },
  ];
  for (const r of metrics.frozenRanges(view)) {
    // A frozen strip clips to its own band: rows above the split, columns left of it, or the corner
    const topBand = r.lastRow < metrics.freezeRows;
    const leftBand = r.lastCol < metrics.freezeCols;
    const clip: [number, number, number, number] = [rhw, chh, leftBand ? rhw + frozenW : width, topBand ? chh + frozenH : height];
    regions.push({ clip: [leftBand ? rhw : rhw + frozenW, topBand ? chh : chh + frozenH, clip[2], clip[3]], range: r });
  }
  for (const region of regions) {
    ctx.save();
    ctx.beginPath();
    ctx.rect(region.clip[0], region.clip[1], region.clip[2] - region.clip[0], region.clip[3] - region.clip[1]);
    ctx.clip();
    paintRegion(p, region.range);
    ctx.restore();
  }
  // 3. Objects (charts, images) scroll with the body
  ctx.save();
  ctx.beginPath();
  ctx.rect(rhw + frozenW, chh + frozenH, width, height);
  ctx.clip();
  paintObjects(p);
  ctx.restore();
  // 4. Headings and the selection frame on top
  paintHeadings(p, body);
  paintSelection(p);
}

/** Screen x of a column: frozen columns stay put, the rest follow the scroll. */
function screenX(p: SheetPaint, col: number): number {
  const m = p.metrics;
  return m.rowHeaderWidthCss + m.colX(col) - (col < m.freezeCols ? 0 : p.scrollX);
}

/** Screen y of a row. */
function screenY(p: SheetPaint, row: number): number {
  const m = p.metrics;
  return m.colHeaderHeightCss + m.rowY(row) - (row < m.freezeRows ? 0 : p.scrollY);
}

/** Paints the cells of one range: fills, gridlines, borders, text. */
function paintRegion(p: SheetPaint, range: CellRange): void {
  // Empty cells with no fill still need gridlines
  // Merged cells are drawn once, by their anchor
  const { ctx, metrics, palette } = p;
  const isEmpty = (r: number, c: number): boolean => (p.cellAt(r, c)?.text ?? "") === "";
  for (let row = range.firstRow; row <= range.lastRow; row++) {
    for (let col = range.firstCol; col <= range.lastCol; col++) {
      const rect = metrics.cellRect(row, col);
      // Hidden lines and the covered cells of a merge have no area
      if (rect.w <= 0 || rect.h <= 0) continue;
      const x = screenX(p, col);
      const y = screenY(p, row);
      const cell = p.cellAt(row, col);
      const style = cell ? p.styles[cell.styleId] : undefined;
      const key = row * MAX_COLS + col;
      // Background: search marks win over conditional fills, which win over the style fill
      const fill = p.currentHit === key ? palette.hitCurrent : p.hits.has(key) ? palette.hit : (cell?.cf?.scaleFill ?? cell?.cf?.fill ?? style?.fill);
      if (fill) { ctx.fillStyle = fill; fillCrisp(p, x, y, rect.w, rect.h); }
      if (p.showGridlines) {
        ctx.fillStyle = palette.gridline;
        edgeCrisp(p, x, y, rect.w, rect.h, "right");
        edgeCrisp(p, x, y, rect.w, rect.h, "bottom");
      }
      if (cell) paintCell(p, cell, style, x, y, rect.w, rect.h, isEmpty);
      if (style) paintBorders(ctx, style, x, y, rect.w, rect.h);
    }
  }
}

/** Text, data bars and icons of one cell. */
function paintCell(p: SheetPaint, cell: CellView, style: StyleRecord | undefined, x: number, y: number, w: number, h: number, isEmpty: (r: number, c: number) => boolean): void {
  const { ctx, palette, metrics } = p;
  // Data bar: a bar from the left edge proportional to the value, behind the text
  const bar = cell.cf?.bar;
  if (bar) { ctx.fillStyle = bar.color; ctx.globalAlpha = 0.45; ctx.fillRect(x + 2, y + 2, Math.max(1, (w - 4) * bar.frac), h - 4); ctx.globalAlpha = 1; }
  if (cell.cf?.hideValue || cell.text === "") return;
  ctx.font = fontFor(style, palette);
  ctx.textBaseline = "middle";
  const textWidth = measure(ctx, cell.text);
  // Numbers that do not fit show hashes, like Excel; text is clipped (or spills into empty neighbours)
  const show = shouldShowHashes(cell, textWidth, w - 4) ? "#".repeat(Math.max(1, Math.floor((w - 4) / Math.max(1, measure(ctx, "#"))))) : cell.text;
  const align = effectiveAlign(cell, style?.align.h ?? "general");
  const spill = !style?.align.wrap && align === "left" ? overflowColumns(metrics, cell.row, cell.col, textWidth + 4, isEmpty) : 0;
  const clipW = spill > 0 ? metrics.colX(cell.col + spill + 1) - metrics.colX(cell.col) : w;
  const indent = (style?.align.indent ?? 0) * 8;
  ctx.save();
  ctx.beginPath();
  ctx.rect(x, y, clipW, h);
  ctx.clip();
  ctx.fillStyle = cell.cf?.fontColor ?? cell.color ?? style?.font.color ?? palette.ink;
  const tx = align === "right" ? x + w - 3 : align === "center" ? x + w / 2 : x + 3 + indent;
  ctx.textAlign = align;
  const ty = style?.align.v === "top" ? y + 10 : style?.align.v === "bottom" || style === undefined ? y + h - 10 : y + h / 2;
  if (style?.align.wrap) paintWrapped(ctx, show, tx, y, w - 6, h); else ctx.fillText(show, crisp(p, tx), crisp(p, ty));
  // Underline and strike-through from the style
  if (style?.font.underline && style.font.underline !== "none") ctx.fillRect(align === "right" ? tx - textWidth : tx, ty + 7, textWidth, 1);
  if (style?.font.strike) ctx.fillRect(align === "right" ? tx - textWidth : tx, ty, textWidth, 1);
  ctx.restore();
}

/** Word-wraps text into the cell, top to bottom, clipped by the caller's clip rectangle. */
function paintWrapped(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, maxWidth: number, h: number): void {
  const lineHeight = 15;
  const words = text.split(/\s+/);
  const lines: string[] = [];
  let line = "";
  // Greedy line breaking: add words until the line would overflow
  for (const word of words) {
    const next = line === "" ? word : `${line} ${word}`;
    if (line !== "" && measure(ctx, next) > maxWidth) { lines.push(line); line = word; } else line = next;
  }
  lines.push(line);
  // Centre the block vertically when it fits, else start at the top
  const block = lines.length * lineHeight;
  let ty = block < h ? y + (h - block) / 2 + lineHeight / 2 : y + lineHeight / 2;
  for (const l of lines) { ctx.fillText(l, x, ty); ty += lineHeight; }
}

/** Cell borders from the style (thick and double borders draw two pixels). */
function paintBorders(ctx: CanvasRenderingContext2D, style: StyleRecord, x: number, y: number, w: number, h: number): void {
  // Thick and double borders take two pixels
  const edge = (e: { readonly style: string; readonly color: string } | undefined, rx: number, ry: number, rw: number, rh: number): void => {
    if (!e || e.style === "none") return;
    ctx.fillStyle = e.color;
    const thick = e.style === "thick" || e.style === "double" || e.style === "medium" ? 2 : 1;
    // Horizontal edges grow downward from their line, vertical ones to the right
    ctx.fillRect(rx, ry, rw === 1 ? thick : rw, rh === 1 ? thick : rh);
  };
  edge(style.borders.top, x, y, w, 1);
  edge(style.borders.bottom, x, y + h - 1, w, 1);
  edge(style.borders.left, x, y, 1, h);
  edge(style.borders.right, x + w - 1, y, 1, h);
}

/** Charts, images and sparklines. Drawings and bitmaps are loaded elsewhere and looked up by key. */
function paintObjects(p: SheetPaint): void {
  // Charts and pictures were loaded elsewhere and are looked up by key
  // Objects scroll with the body, sparklines with their cell
  const { ctx, objects, metrics } = p;
  if (!objects) return;
  const dx = metrics.rowHeaderWidthCss - p.scrollX;
  const dy = metrics.colHeaderHeightCss - p.scrollY;
  objects.charts.forEach((chart, i) => {
    const img = p.images.get(`chart:${i}`);
    if (img) ctx.drawImage(img, chart.rect.x + dx, chart.rect.y + dy, chart.rect.w, chart.rect.h);
  });
  objects.images.forEach((image, i) => {
    const img = p.images.get(`image:${i}`);
    if (img) ctx.drawImage(img, image.rect.x + dx, image.rect.y + dy, image.rect.w, image.rect.h);
  });
  // Sparklines live inside their cell
  for (const s of objects.sparklines) {
    const rect = metrics.cellRect(s.row, s.col);
    paintSparkline(ctx, s, screenX(p, s.col), screenY(p, s.row), rect.w, rect.h);
  }
}

/** A sparkline (line, column or win/loss) inside a cell. */
function paintSparkline(ctx: CanvasRenderingContext2D, s: SheetObjects["sparklines"][number], x: number, y: number, w: number, h: number): void {
  // Values are scaled between the series minimum and maximum
  // Columns and win/loss share a baseline
  if (s.values.length === 0 || w <= 0 || h <= 0) return;
  const min = Math.min(...s.values);
  const max = Math.max(...s.values);
  const span = max - min || 1;
  const pad = 3;
  ctx.strokeStyle = s.color;
  ctx.fillStyle = s.color;
  const step = (w - pad * 2) / Math.max(1, s.values.length - (s.kind === "line" ? 1 : 0));
  if (s.kind === "line") {
    // Polyline from the first to the last value
    ctx.beginPath();
    s.values.forEach((v, i) => {
      const px = x + pad + i * step;
      const py = y + h - pad - ((v - min) / span) * (h - pad * 2);
      if (i === 0) ctx.moveTo(px, py); else ctx.lineTo(px, py);
    });
    ctx.lineWidth = 1.5;
    ctx.stroke();
    return;
  }
  // Columns and win/loss bars share a baseline
  s.values.forEach((v, i) => {
    // The sparkline's x step follows the number of values
    const bw = Math.max(1, step - 2);
    const bx = x + pad + i * step;
    if (s.kind === "winloss") ctx.fillRect(bx, v >= 0 ? y + h / 2 - (h / 2 - pad) : y + h / 2, bw, h / 2 - pad);
    else ctx.fillRect(bx, y + h - pad - ((v - min) / span) * (h - pad * 2), bw, ((v - min) / span) * (h - pad * 2) + 1);
  });
}

/** Column and row headings (sticky), highlighting those of the selection. */
function paintHeadings(p: SheetPaint, body: CellRange): void {
  // Column labels first, then row numbers
  // Selected columns and rows use the accent tint
  // The corner is drawn last so it covers both strips
  const { ctx, metrics, palette, width, height } = p;
  if (!p.metrics.geo.showHeadings) return;
  const rhw = metrics.rowHeaderWidthCss;
  const chh = metrics.colHeaderHeightCss;
  ctx.font = `500 12px ${palette.font}`;
  ctx.textBaseline = "middle";
  ctx.textAlign = "center";
  // Strips and the corner
  ctx.fillStyle = palette.header;
  ctx.fillRect(0, 0, width, chh);
  ctx.fillRect(0, 0, rhw, height);
  const draw = (label: string, x: number, y: number, w: number, h: number, selected: boolean): void => {
    // A heading cell has a fill, a label and two borders
    if (selected) { ctx.fillStyle = palette.accentTint; fillCrisp(p, x, y, w, h); }
    ctx.fillStyle = selected ? palette.accent : palette.headerInk;
    ctx.fillText(label, crisp(p, x + w / 2), crisp(p, y + h / 2));
    ctx.fillStyle = palette.border;
    edgeCrisp(p, x, y, w, h, "right");
    edgeCrisp(p, x, y, w, h, "bottom");
  };
  const r = p.range;
  // Columns: the frozen ones first, then the scrolled ones (which may start under the frozen block)
  const cols: number[] = [];
  for (let c = 0; c < metrics.freezeCols; c++) cols.push(c);
  for (let c = Math.max(body.firstCol, metrics.freezeCols); c <= body.lastCol; c++) cols.push(c);
  for (const c of cols) {
    const w = metrics.colW(c);
    if (w > 0) draw(colLabel(c), screenX(p, c), 0, w, chh, r !== undefined && c >= r.firstCol && c <= r.lastCol);
  }
  const rows: number[] = [];
  for (let i = 0; i < metrics.freezeRows; i++) rows.push(i);
  for (let i = Math.max(body.firstRow, metrics.freezeRows); i <= body.lastRow; i++) rows.push(i);
  for (const i of rows) {
    const h = metrics.rowH(i);
    if (h > 0) draw(String(i + 1), 0, screenY(p, i), rhw, h, r !== undefined && i >= r.firstRow && i <= r.lastRow);
  }
  // Corner on top of both strips
  ctx.fillStyle = palette.header;
  ctx.fillRect(0, 0, rhw, chh);
  ctx.fillStyle = palette.border;
  edgeCrisp(p, 0, 0, rhw, chh, "right");
  edgeCrisp(p, 0, 0, rhw, chh, "bottom");
}

/** The selected range tint and the 2 px outline of the active cell. */
function paintSelection(p: SheetPaint): void {
  // The range tint is skipped for a single cell
  // Merged cells outline the whole merge
  const { ctx, metrics, palette } = p;
  const r = p.range;
  if (!r || !p.active) return;
  // Range tint over the whole selection (multi-cell only)
  if (r.firstRow !== r.lastRow || r.firstCol !== r.lastCol) {
    const x0 = screenX(p, r.firstCol);
    const y0 = screenY(p, r.firstRow);
    const x1 = screenX(p, r.lastCol) + metrics.colW(r.lastCol);
    const y1 = screenY(p, r.lastRow) + metrics.rowH(r.lastRow);
    // A light wash of the accent colour: text underneath stays at full contrast (an opaque tint would grey it out)
    ctx.fillStyle = palette.accent;
    ctx.globalAlpha = 0.14;
    fillCrisp(p, x0, y0, x1 - x0, y1 - y0);
    ctx.globalAlpha = 1;
  }
  // The active cell keeps its own outline (merged cells outline the whole merge)
  const rect = metrics.cellRect(p.active.row, p.active.col);
  ctx.strokeStyle = palette.accent;
  ctx.lineWidth = 2;
  ctx.strokeRect(screenX(p, p.active.col) + 1, screenY(p, p.active.row) + 1, Math.max(0, rect.w - 2), Math.max(0, rect.h - 2));
}
