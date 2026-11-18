// SheetHandle over a parsed workbook (architect §4.4): data drawn by TypeScript (ADR 0008).
// Engine: $GRIDCRAFT engine/display.rs (cell_text), engine/cf.rs (look), chart::render, engine/outline.rs, links.rs.

import {
  CancelledError, LimitError, MAX_COLS, MAX_ROWS, ValidationError, findInText,
  type CellInfo, type CellRange, type CellView, type DocumentInfo, type FindHit, type FindOptions, type OpenLimits,
  type OutlineItem, type SheetGeometry, type SheetHandle, type SheetObjects, type SheetSummary, type StyleRecord, type Warning,
} from "@viewdocs/core";
import { chartDrawing } from "../chart/chart.js";
import { SHAPE_PAD, shapesDrawing } from "./shapes.js";
import { isMetafileMime, metafilePrimitives } from "./metafile-draw.js";
import { toWarnings } from "../word/handle.js";
import { CfEvaluator } from "./cf.js";
import { recalcWorkbook } from "./formula/recalc.js";
import type { Anchor, Cell, Rng, SheetModel, WorkbookModel } from "./model.js";
import { formatValue } from "./numfmt.js";

/** Converts an internal range to the core shape. */
const toRange = (r: Rng): CellRange => ({ firstRow: r.r0, firstCol: r.c0, lastRow: r.r1, lastCol: r.c1 });

/** Display logic of one sheet: formatted text, conditional looks, geometry, objects. */
class SheetView {
  private sortedRows: number[] | undefined;
  private cf: CfEvaluator;
  private colPrefix: Float64Array | undefined;
  private rowPrefix: Float64Array | undefined;

  constructor(readonly m: SheetModel, private readonly wb: WorkbookModel) {
    this.cf = new CfEvaluator(wb, m, (cell) => this.format(cell).text);
  }

  /** Drops caches after recalculation changed values. */
  reset(): void {
    this.cf = new CfEvaluator(this.wb, this.m, (cell) => this.format(cell).text);
    this.sortedRows = undefined;
  }

  /** Cell → display text, colour and numeric flag through the number-format engine. */
  format(cell: Cell): { readonly text: string; readonly color?: string; readonly numeric: boolean; readonly error?: string } {
    const code = (this.wb.styles[cell.style] ?? this.wb.styles[0])?.numFmt ?? "General";
    const raw = cell.raw;
    // Formats without Excel number codes (ODS) keep the producer's display text
    if (cell.display !== undefined) return { text: cell.display, numeric: raw.t === "n" };
    // Format by raw value type: numbers and text through the number format, booleans and errors as-is
    switch (raw.t) {
      case "n": { const f = formatValue(raw.v, code, { date1904: this.wb.date1904 }); return { text: f.text, numeric: true, ...(f.color ? { color: f.color } : {}) }; }
      case "s": { const f = formatValue(raw.v, code); return { text: f.text, numeric: false, ...(f.color ? { color: f.color } : {}) }; }
      case "b": return { text: raw.v ? "TRUE" : "FALSE", numeric: false };
      case "e": return { text: raw.v, numeric: false, error: raw.v };
      default: return { text: "", numeric: false };
    }
  }

  /** Geometry arrays over the used area; beyond it the defaults apply. */
  geometry(): SheetGeometry {
    // Used extent; per-index widths and heights fall back to the sheet defaults
    const rows = this.m.maxRow + 1, cols = this.m.maxCol + 1;
    const colWidthsCss = new Float32Array(Math.max(0, cols)), rowHeightsCss = new Float32Array(Math.max(0, rows));
    for (let c = 0; c < cols; c++) colWidthsCss[c] = this.m.colWidths.get(c) ?? this.m.defaultColW;
    for (let r = 0; r < rows; r++) rowHeightsCss[r] = this.m.rowHeights.get(r) ?? this.m.defaultRowH;
    return {
      colWidthsCss, rowHeightsCss, defaultColWidthCss: this.m.defaultColW, defaultRowHeightCss: this.m.defaultRowH,
      // Hidden indices are clamped to grid limits and sorted for the UI
      hiddenCols: [...this.m.hiddenCols].filter((c) => c < MAX_COLS).sort((a, b) => a - b),
      hiddenRows: [...this.m.hiddenRows].filter((r) => r < MAX_ROWS).sort((a, b) => a - b),
      ...(this.m.freeze ? { freeze: this.m.freeze } : {}),
      merges: this.m.merges.map(toRange), showGridlines: this.m.showGridlines, showHeadings: this.m.showHeadings,
      rightToLeft: this.m.rtl, zoom: this.m.zoom, usedRows: Math.max(0, rows), usedCols: Math.max(0, cols),
    };
  }

  /** Populated row indexes, sorted once. */
  private rowKeys(): number[] {
    return (this.sortedRows ??= [...this.m.rows.keys()].sort((a, b) => a - b));
  }

  /** Cells in a window (only stored cells: values or styled blanks). */
  window(r: CellRange): CellView[] {
    const keys = this.rowKeys();
    // Binary search for the first populated row at or after the window top
    let lo = 0, hi = keys.length;
    while (lo < hi) { const mid = (lo + hi) >> 1; if (keys[mid]! < r.firstRow) lo = mid + 1; else hi = mid; }
    const out: CellView[] = [];
    for (let i = lo; i < keys.length && keys[i]! <= r.lastRow; i++) {
      const row = keys[i]!;
      const cellsInRow = this.m.rows.get(row)!;
      for (const col of [...cellsInRow.keys()].filter((c) => c >= r.firstCol && c <= r.lastCol).sort((a, b) => a - b)) {
        const cell = cellsInRow.get(col)!;
        const f = this.format(cell);
        // Conditional formatting is evaluated only for cells that are actually requested
        const cf = this.cf.evaluate(row, col, cell);
        out.push({ row, col, text: cf?.hideValue ? "" : f.text, numeric: f.numeric, styleId: cell.style, ...(f.color ? { color: f.color } : {}), ...(f.error ? { error: f.error } : {}), ...(cf ? { cf } : {}) });
      }
    }
    return out;
  }

  /** Column start in CSS px (prefix sums built lazily). */
  private colX(c: number): number {
    if (!this.colPrefix) { const n = Math.max(0, this.m.maxCol + 2); this.colPrefix = new Float64Array(n + 1); for (let i = 0; i < n; i++) this.colPrefix[i + 1] = this.colPrefix[i]! + (this.m.hiddenCols.has(i) ? 0 : this.m.colWidths.get(i) ?? this.m.defaultColW); }
    const n = this.colPrefix.length - 1;
    return c <= n ? this.colPrefix[c]! : this.colPrefix[n]! + (c - n) * this.m.defaultColW;
  }
  /** Row start in CSS px. */
  private rowY(r: number): number {
    if (!this.rowPrefix) { const n = Math.max(0, this.m.maxRow + 2); this.rowPrefix = new Float64Array(n + 1); for (let i = 0; i < n; i++) this.rowPrefix[i + 1] = this.rowPrefix[i]! + (this.m.hiddenRows.has(i) ? 0 : this.m.rowHeights.get(i) ?? this.m.defaultRowH); }
    const n = this.rowPrefix.length - 1;
    return r <= n ? this.rowPrefix[r]! : this.rowPrefix[n]! + (r - n) * this.m.defaultRowH;
  }
  /** Drawing anchor → rectangle in sheet CSS px (9525 EMU per px). */
  private rectOf(a: Anchor): { x: number; y: number; w: number; h: number } | undefined {
    // Anchor offsets are EMU; 9525 EMU per CSS pixel
    const E = 9525;
    if (a.from) {
      const x = this.colX(a.from.c) + a.from.co / E, y = this.rowY(a.from.r) + a.from.ro / E;
      // Two-cell anchors span between corners; one-cell anchors carry their size
      if (a.to) return { x, y, w: Math.max(1, this.colX(a.to.c) + a.to.co / E - x), h: Math.max(1, this.rowY(a.to.r) + a.to.ro / E - y) };
      if (a.ext) return { x, y, w: a.ext.cx / E, h: a.ext.cy / E };
    } else if (a.pos && a.ext) return { x: a.pos.x / E, y: a.pos.y / E, w: a.ext.cx / E, h: a.ext.cy / E };
    return undefined;
  }

  /** Charts, images, comments, links, sparklines, tables, filters and outline. */
  objects(): SheetObjects {
    const charts: { rect: { x: number; y: number; w: number; h: number }; title?: string; drawing: ReturnType<typeof chartDrawing>["drawing"] }[] = [];
    const images: { rect: { x: number; y: number; w: number; h: number }; mime: string; bytes: Uint8Array }[] = [];
    // Charts become drawing primitives sized to their anchor; images stay encoded bytes
    for (const d of this.m.drawings) {
      const rect = this.rectOf(d.anchor);
      // Degenerate or absurdly large drawings (hostile sizes) are skipped before building primitives
      if (!rect || rect.w > 8000 || rect.h > 8000) continue;
      // Shapes may be hairlines (a straight connector has no width or height), so only pictures and charts need a real area
      if (d.kind === "shape") {
        // The drawing carries a margin so edge strokes and arrowheads are not clipped; its rectangle grows by the same margin
        charts.push({ rect: { x: rect.x - SHAPE_PAD, y: rect.y - SHAPE_PAD, w: rect.w + SHAPE_PAD * 2, h: rect.h + SHAPE_PAD * 2 }, drawing: shapesDrawing(d.shapes, rect.w, rect.h) });
        continue;
      }
      if (rect.w < 2 || rect.h < 2) continue;
      if (d.kind === "image") {
        // Windows metafiles cannot be decoded by the viewers; they are parsed here and drawn as vector primitives like a chart
        const items = isMetafileMime(d.mime) ? metafilePrimitives(d.bytes, { x: 0, y: 0, w: rect.w, h: rect.h }) : undefined;
        if (items) charts.push({ rect, drawing: { width: rect.w, height: rect.h, items } });
        else if (!isMetafileMime(d.mime)) images.push({ rect, mime: d.mime, bytes: d.bytes });
        continue;
      }
      // What is left is a chart
      const c = chartDrawing(d.chart, rect.w, rect.h);
      charts.push({ rect, drawing: c.drawing, ...(c.title ? { title: c.title } : {}) });
    }
    const sparklines = this.m.sparks.map((sp) => {
      // A sparkline may read from another sheet; non-numbers are gaps (NaN), at most 512 points
      const src = sp.sheet ? this.wb.sheets.find((s) => s.meta.name === sp.sheet)?.model : this.m;
      // Collect values row-major across the source range
      const values: number[] = [];
      for (let r = sp.range.r0; r <= sp.range.r1 && values.length < 512; r++) for (let c = sp.range.c0; c <= sp.range.c1 && values.length < 512; c++) {
        const raw = src?.rows.get(r)?.get(c)?.raw;
        values.push(raw?.t === "n" ? raw.v : NaN);
      }
      return { row: sp.r, col: sp.c, kind: sp.kind, values, color: sp.color };
    });
    // Outline levels are reported sorted by index
    const levels = (m: ReadonlyMap<number, { level: number; collapsed: boolean }>): { index: number; level: number; collapsed: boolean }[] => [...m].sort((a, b) => a[0] - b[0]).map(([index, v]) => ({ index, ...v }));
    return {
      charts, images, sparklines,
      comments: this.m.comments.map((c) => ({ row: c.r, col: c.c, text: c.text, ...(c.author ? { author: c.author } : {}) })),
      links: this.m.links.map((l) => ({ row: l.r, col: l.c, target: l.target, internal: l.internal, ...(l.tooltip ? { tooltip: l.tooltip } : {}) })),
      tables: this.m.tables.map((t) => ({ name: t.name, range: toRange(t.range), headerRow: t.headerRow, ...(t.style ? { style: t.style } : {}) })),
      autoFilters: this.m.autoFilter ? [toRange(this.m.autoFilter)] : [],
      outline: { rows: levels(this.m.rowLevels), cols: levels(this.m.colLevels) },
    };
  }

  /** Formula, raw value, display text and note of one cell. */
  cellInfo(row: number, col: number): CellInfo {
    // Comment text is reported even for cells without a value
    const cell = this.m.rows.get(row)?.get(col);
    const note = this.m.comments.find((c) => c.r === row && c.c === col)?.text;
    if (!cell) return note ? { raw: "", text: "", note } : { raw: "", text: "" };
    const raw = cell.raw;
    const rawText = raw.t === "n" ? String(raw.v) : raw.t === "b" ? (raw.v ? "TRUE" : "FALSE") : raw.t === "blank" ? "" : raw.v;
    return { raw: rawText, text: this.format(cell).text, ...(cell.formula ? { formula: `=${cell.formula}` } : {}), ...(note ? { note } : {}) };
  }

  /** Searches displayed text in reading order. */
  find(query: string, opts: FindOptions, sheet: number, out: FindHit[], max: number): void {
    // Row-major scan in ascending row and column order
    for (const r of this.rowKeys()) {
      const row = this.m.rows.get(r)!;
      for (const c of [...row.keys()].sort((a, b) => a - b)) {
        const text = this.format(row.get(c)!).text;
        if (text && findInText(text, query, opts).length) out.push({ kind: "cell", sheet, row: r, col: c, text });
        // Cap results so a one-letter query on a huge sheet stays cheap
        if (out.length >= max) return;
      }
    }
  }

  /** Plain text: tab-separated rows (for the contract's text check and export). */
  plainRows(): string[] {
    return this.rowKeys().map((r) => {
      const row = this.m.rows.get(r)!;
      // Pad skipped columns with empty strings so the tabs line up
      const cells: string[] = [];
      for (const c of [...row.keys()].sort((a, b) => a - b)) { while (cells.length < c) cells.push(""); cells.push(this.format(row.get(c)!).text); }
      return cells.join("\t");
    });
  }
}

/** Creates the sheet handle. */
export function createSheetHandle(wb: WorkbookModel, deps: { readonly limits: OpenLimits; readonly encrypted: boolean }): SheetHandle {
  // A sheet's view (and so its model, which a lazily read workbook parses on first use) is made when the sheet is first asked for
  const views: (SheetView | undefined)[] = wb.sheets.map(() => undefined);
  const viewAt = (i: number): SheetView | undefined => { const s = wb.sheets[i]; return s ? (views[i] ??= new SheetView(s.model, wb)) : undefined; };
  // Validates a sheet index from outside the engine
  const view = (i: number): SheetView => { const v = Number.isInteger(i) && views.length > 0 ? viewAt(i) : undefined; if (!v) throw new ValidationError("sheet"); return v; };
  const info: DocumentInfo = { kind: "sheet", sourceFormat: wb.sourceFormat, encrypted: deps.encrypted || wb.encrypted === true, ...(wb.title ? { title: wb.title } : {}), ...(wb.author ? { author: wb.author } : {}) };
  let disposed = false;
  return {
    kind: "sheet", info, missingFonts: [],
    get warnings(): readonly Warning[] { return toWarnings(wb.warnings); },
    sheets: wb.sheets.map((s): SheetSummary => s.meta),
    styles: (): readonly StyleRecord[] => wb.styles,
    geometry: (s) => view(s).geometry(),
    window(s, range) {
      // Windows are capped (never whole sheets)
      const cells = (range.lastRow - range.firstRow + 1) * (range.lastCol - range.firstCol + 1);
      if (cells > deps.limits.maxCellWindow) throw new LimitError("maxCellWindow", cells, deps.limits.maxCellWindow);
      return view(s).window(range);
    },
    objects: (s) => view(s).objects(),
    cellInfo(s, row, col) {
      if (!Number.isInteger(row) || !Number.isInteger(col) || row < 0 || col < 0 || row >= MAX_ROWS || col >= MAX_COLS) throw new ValidationError("cell");
      return view(s).cellInfo(row, col);
    },
    async find(query, opts, signal) {
      // Cap results by both the caller and the engine limit; check cancellation per sheet
      const out: FindHit[] = [];
      const max = Math.min(opts.maxResults ?? Infinity, deps.limits.maxSearchResults);
      for (let i = 0; i < wb.sheets.length && out.length < max; i++) {
        if (signal?.aborted) throw new CancelledError();
        // Searching reaches every sheet, so every sheet is read (once) by the time it is searched
        viewAt(i)?.find(query, opts, i, out, max);
      }
      // Hits are in sheet order, then row-major within a sheet
      return out;
    },
    outline: (): readonly OutlineItem[] => wb.sheets.map((s, index) => ({ title: s.meta.name, level: 1, target: { kind: "sheet", index }, children: [] })),
    async recalc(sheet, signal) {
      // On request only (off by default); evaluates every formula with the function library, then refreshes displays
      if (signal?.aborted) throw new CancelledError();
      const only = sheet === undefined ? undefined : view(sheet).m.name;
      try { recalcWorkbook(wb, only, () => Date.now(), () => signal?.aborted === true); } catch (e) { if (signal?.aborted) throw new CancelledError(); throw e; }
      for (const v of views) v?.reset();
    },
    dispose() {
      // Idempotent: drop the views so the workbook can be collected
      if (disposed) return;
      disposed = true;
      views.length = 0;
    },
  };
}

/** Plain text of a workbook (all sheets). */
export function workbookText(wb: WorkbookModel): string {
  return wb.sheets.map((s) => new SheetView(s.model, wb).plainRows().join("\n")).join("\n\n");
}
