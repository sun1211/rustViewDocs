// SheetHandle over a parsed workbook model.

import {
  MAX_COLS, MAX_ROWS, findInText, outOfRange,
  type CellDetail, type CellView, type SheetChart, type SheetImage, type SheetSpark, type SheetData, type SheetGeometry, type SheetHandle, type SheetHit, type StyleRecord,
} from "@viewdocs/core";
import { CfEvaluator } from "./cf.js";
import { chartScene } from "./chart.js";
import type { Anchor, Cell, SheetModel, WorkbookModel } from "./model.js";
import { formatValue, isDateFormat } from "./numfmt.js";

class Sheet implements SheetData {
  private sortedRows?: number[];
  private readonly cf: CfEvaluator;
  private readonly dateStyle: boolean[];
  private readonly hashText = new Map<number, string>();

  constructor(private readonly m: SheetModel, private readonly wb: WorkbookModel) {
    this.dateStyle = wb.styles.map((s) => isDateFormat(s.numFmt));
    this.cf = new CfEvaluator(m, (r, c, cell) => this.format(cell).text);
  }

  get name() { return this.m.name; }
  get used() { return { rows: this.m.maxRow + 1, cols: this.m.maxCol + 1 }; }

  private format(cell: Cell): { text: string; color?: string; numeric: boolean; error?: string } {
    // The cell's number format comes from its style (index 0 is the default)
    const st = this.wb.styles[cell.style] ?? this.wb.styles[0];
    const code = st?.numFmt ?? "General";
    const raw = cell.raw;
    switch (raw.t) {
      // Numbers (including dates) go through the number-format engine and right-align
      case "n": { const f = formatValue(raw.v, code, { date1904: this.wb.date1904 }); return { ...f, numeric: true }; }
      case "s": { const f = formatValue(raw.v, code); return { ...f, numeric: false }; }
      case "b": return { text: raw.v ? "TRUE" : "FALSE", numeric: false };
      // Error values (#DIV/0! ...) are shown as text and flagged so painters can style them
      case "e": return { text: raw.v, numeric: false, error: raw.v };
      default: return { text: "", numeric: false };
    }
  }

  geometry(): SheetGeometry {
    // Geometry arrays cover only the used area; beyond it the defaults apply
    const { rows, cols } = this.used;
    const colWidths = new Float32Array(cols), rowHeights = new Float32Array(rows);
    // Per-column and per-row sizes in px; hidden lines are reported separately
    for (let c = 0; c < cols; c++) colWidths[c] = this.m.colWidths.get(c) ?? this.m.defaultColW;
    for (let r = 0; r < rows; r++) rowHeights[r] = this.m.rowHeights.get(r) ?? this.m.defaultRowH;
    return {
      colWidths, rowHeights, defaultColW: this.m.defaultColW, defaultRowH: this.m.defaultRowH,
      hiddenCols: [...this.m.hiddenCols].filter((c) => c < MAX_COLS).sort((a, b) => a - b),
      hiddenRows: [...this.m.hiddenRows].filter((r) => r < MAX_ROWS).sort((a, b) => a - b),
      freeze: this.m.freeze, merges: this.m.merges, showGridlines: this.m.showGridlines,
      showHeadings: this.m.showHeadings, rtl: this.m.rtl, zoom: this.m.zoom,
    };
  }

  private rowKeys(): number[] {
    return (this.sortedRows ??= [...this.m.rows.keys()].sort((a, b) => a - b));
  }

  window(r0: number, r1: number, c0: number, c1: number): CellView[] {
    const keys = this.rowKeys();
    // Binary search for the first populated row at or after r0 (rows are kept sorted)
    let lo = 0, hi = keys.length;
    while (lo < hi) { const mid = (lo + hi) >> 1; if (keys[mid]! < r0) lo = mid + 1; else hi = mid; }
    const out: CellView[] = [];
    for (let i = lo; i < keys.length && keys[i]! <= r1; i++) {
      const r = keys[i]!;
      // One row of cells, tab-separated, in column order
      const row = this.m.rows.get(r)!;
      // Columns inside the window, left to right
      const cols = [...row.keys()].filter((c) => c >= c0 && c <= c1).sort((a, b) => a - b);
      for (const c of cols) {
        const cell = row.get(c)!;
        const f = this.format(cell);
        // Conditional formatting is evaluated per visible cell only
        const cf = this.cf.evaluate(r, c, cell);
        const view: CellView = { r, c, text: cf?.hideValue ? "" : f.text, numeric: f.numeric, style: cell.style };
        if (f.color) view.color = f.color;
        if (f.error) view.error = f.error;
        if (cf) view.cf = cf;
        // Cells that are empty but styled still matter for fills and borders, so they are returned too.
        out.push(view);
      }
    }
    return out;
  }

  hyperlinks() { return this.m.links; }
  comments() { return this.m.comments; }

  cellInfo(row: number, col: number): CellDetail {
    // Reject addresses outside the grid
    if (row < 0 || row >= MAX_ROWS || col < 0 || col >= MAX_COLS) throw outOfRange("Cell", row);
    const cell = this.m.rows.get(row)?.get(col);
    if (!cell) return { raw: "", text: "" };
    const raw = cell.raw;
    const rawText = raw.t === "n" ? String(raw.v) : raw.t === "b" ? (raw.v ? "TRUE" : "FALSE") : raw.t === "blank" ? "" : raw.v;
    // The cell's comment text, if it has one
    const note = this.m.comments.find((c) => c.r === row && c.c === col)?.text;
    return { formula: cell.formula, raw: rawText, text: this.format(cell).text, note };
  }

  find(query: string, opts: { matchCase?: boolean } = {}): SheetHit[] {
    const out: SheetHit[] = [];
    // Find: scan populated cells in reading order, searching the displayed text
    for (const r of this.rowKeys()) {
      const row = this.m.rows.get(r)!;
      for (const c of [...row.keys()].sort((a, b) => a - b)) {
        const text = this.format(row.get(c)!).text;
        if (text && findInText(text, query, opts.matchCase).length) out.push({ r, c, text });
        // Cap the result list so a one-letter query on a huge sheet stays cheap
        if (out.length >= 10_000) return out;
      }
    }
    return out;
  }

  private colX(c: number): number { let x = 0; for (let i = 0; i < c; i++) x += this.m.hiddenCols.has(i) ? 0 : this.m.colWidths.get(i) ?? this.m.defaultColW; return x; }
  private rowY(r: number): number {
    let y = 0;
    for (let i = 0; i < r; i++) y += this.m.hiddenRows.has(i) ? 0 : this.m.rowHeights.get(i) ?? this.m.defaultRowH;
    return y;
  }

  /** Anchor -> rectangle in sheet px (EMU / 9525). */
  private rectOf(a: Anchor): { x: number; y: number; w: number; h: number } | undefined {
    // 9525 EMU per px at 96 dpi
    const E = 9525;
    // Anchored to a cell: start = column/row offset + the in-cell EMU offset
    if (a.from) {
      const x = this.colX(a.from.c) + a.from.co / E, y = this.rowY(a.from.r) + a.from.ro / E;
      // Two-cell anchor: the size is the distance between the two corners
      if (a.to) return { x, y, w: Math.max(1, this.colX(a.to.c) + a.to.co / E - x), h: Math.max(1, this.rowY(a.to.r) + a.to.ro / E - y) };
      if (a.ext) return { x, y, w: a.ext.cx / E, h: a.ext.cy / E };
    } else if (a.pos && a.ext) return { x: a.pos.x / E, y: a.pos.y / E, w: a.ext.cx / E, h: a.ext.cy / E };
    return undefined;
  }

  images(): SheetImage[] {
    const out: SheetImage[] = [];
    // Only drawings that resolved to a rectangle are returned
    for (const d of this.m.drawings) if (d.kind === "image") { const rect = this.rectOf(d.anchor); if (rect) out.push({ rect, mime: d.mime, bytes: d.bytes }); }
    return out;
  }
  charts(): SheetChart[] {
    const out: SheetChart[] = [];
    for (const d of this.m.drawings) {
      if (d.kind !== "chart") continue;
      const rect = this.rectOf(d.anchor);
      // Skip degenerate or absurdly large charts (hostile sizes) before building primitives
      if (!rect || rect.w < 20 || rect.h < 20 || rect.w > 4000 || rect.h > 4000) continue;
      // Charts are rendered to vector primitives at their own pixel size
      const { scene, title } = chartScene(d.chart, rect.w, rect.h);
      out.push({ rect, scene, title });
    }
    return out;
  }
  sparklines(): SheetSpark[] {
    return this.m.sparks.map((sp) => {
      // A sparkline may read from another sheet
      const src = sp.sheet ? this.wb.sheets.find((s) => s.model.name === sp.sheet)?.model : this.m;
      const values: number[] = [];
      // Collect numeric values in reading order; non-numbers become NaN gaps (capped at 512 points)
      for (let r = sp.range.r0; r <= sp.range.r1 && values.length < 512; r++) {
        for (let c = sp.range.c0; c <= sp.range.c1 && values.length < 512; c++) {
          const raw = src?.rows.get(r)?.get(c)?.raw;
          values.push(raw?.t === "n" ? raw.v : NaN);
        }
      }
      return { r: sp.r, c: sp.c, kind: sp.kind, values, color: sp.color };
    });
  }

  isDateStyle(style: number): boolean { return this.dateStyle[style] ?? false; }
  plainRows(): string[] {
    return this.rowKeys().map((r) => {
      const row = this.m.rows.get(r)!;
      const cols = [...row.keys()].sort((a, b) => a - b);
      // Pad with empty strings so columns stay aligned
      const cells: string[] = [];
      // Fill the gaps up to this column, then add the cell text
      for (const c of cols) { while (cells.length < c) cells.push(""); cells.push(this.format(row.get(c)!).text); }
      return cells.join("\t");
    });
  }
}

export function sheetHandle(wb: WorkbookModel): SheetHandle {
  // One Sheet object per tab, created up front (cheap: data already parsed)
  const sheets = wb.sheets.map((s) => new Sheet(s.model, wb));
  return {
    kind: "sheet",
    sheets: wb.sheets.map((s) => s.meta),
    styles: (): StyleRecord[] => wb.styles,
    sheet(i: number) {
      // Validate the sheet index
      const s = sheets[i];
      if (!s) throw outOfRange("Sheet", i);
      return s;
    },
    outline: () => wb.sheets.map((s, index) => ({ title: s.meta.name, index, level: 1, children: [] })),
    plainText: () => sheets.map((s) => s.plainRows().join("\n")).join("\n\n"),
    info: () => ({ kind: "sheet", title: wb.title, author: wb.author, warnings: wb.warnings, missingFonts: [], dateSystem: wb.date1904 ? 1904 : 1900 }),
    // Drop references so the parsed workbook can be garbage collected
    dispose() { sheets.length = 0; },
  };
}
