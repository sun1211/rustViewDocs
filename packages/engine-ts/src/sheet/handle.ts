// SheetHandle over a parsed workbook model.

import {
  MAX_COLS, MAX_ROWS, findInText, outOfRange,
  type CellDetail, type CellView, type SheetData, type SheetGeometry, type SheetHandle, type SheetHit, type StyleRecord,
} from "@viewdocs/core";
import { CfEvaluator } from "./cf.js";
import type { Cell, SheetModel, WorkbookModel } from "./model.js";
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
    const st = this.wb.styles[cell.style] ?? this.wb.styles[0];
    const code = st?.numFmt ?? "General";
    const raw = cell.raw;
    switch (raw.t) {
      case "n": { const f = formatValue(raw.v, code, { date1904: this.wb.date1904 }); return { ...f, numeric: true }; }
      case "s": { const f = formatValue(raw.v, code); return { ...f, numeric: false }; }
      case "b": return { text: raw.v ? "TRUE" : "FALSE", numeric: false };
      case "e": return { text: raw.v, numeric: false, error: raw.v };
      default: return { text: "", numeric: false };
    }
  }

  geometry(): SheetGeometry {
    const { rows, cols } = this.used;
    const colWidths = new Float32Array(cols), rowHeights = new Float32Array(rows);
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
    let lo = 0, hi = keys.length;
    while (lo < hi) { const mid = (lo + hi) >> 1; if (keys[mid]! < r0) lo = mid + 1; else hi = mid; }
    const out: CellView[] = [];
    for (let i = lo; i < keys.length && keys[i]! <= r1; i++) {
      const r = keys[i]!;
      const row = this.m.rows.get(r)!;
      const cols = [...row.keys()].filter((c) => c >= c0 && c <= c1).sort((a, b) => a - b);
      for (const c of cols) {
        const cell = row.get(c)!;
        const f = this.format(cell);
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
    if (row < 0 || row >= MAX_ROWS || col < 0 || col >= MAX_COLS) throw outOfRange("Cell", row);
    const cell = this.m.rows.get(row)?.get(col);
    if (!cell) return { raw: "", text: "" };
    const raw = cell.raw;
    const rawText = raw.t === "n" ? String(raw.v) : raw.t === "b" ? (raw.v ? "TRUE" : "FALSE") : raw.t === "blank" ? "" : raw.v;
    const note = this.m.comments.find((c) => c.r === row && c.c === col)?.text;
    return { formula: cell.formula, raw: rawText, text: this.format(cell).text, note };
  }

  find(query: string, opts: { matchCase?: boolean } = {}): SheetHit[] {
    const out: SheetHit[] = [];
    for (const r of this.rowKeys()) {
      const row = this.m.rows.get(r)!;
      for (const c of [...row.keys()].sort((a, b) => a - b)) {
        const text = this.format(row.get(c)!).text;
        if (text && findInText(text, query, opts.matchCase).length) out.push({ r, c, text });
        if (out.length >= 10_000) return out;
      }
    }
    return out;
  }

  isDateStyle(style: number): boolean { return this.dateStyle[style] ?? false; }
  plainRows(): string[] {
    return this.rowKeys().map((r) => {
      const row = this.m.rows.get(r)!;
      const cols = [...row.keys()].sort((a, b) => a - b);
      const cells: string[] = [];
      for (const c of cols) { while (cells.length < c) cells.push(""); cells.push(this.format(row.get(c)!).text); }
      return cells.join("\t");
    });
  }
}

export function sheetHandle(wb: WorkbookModel): SheetHandle {
  const sheets = wb.sheets.map((s) => new Sheet(s.model, wb));
  return {
    kind: "sheet",
    sheets: wb.sheets.map((s) => s.meta),
    styles: (): StyleRecord[] => wb.styles,
    sheet(i: number) {
      const s = sheets[i];
      if (!s) throw outOfRange("Sheet", i);
      return s;
    },
    outline: () => wb.sheets.map((s, index) => ({ title: s.meta.name, index, level: 1, children: [] })),
    plainText: () => sheets.map((s) => s.plainRows().join("\n")).join("\n\n"),
    info: () => ({ kind: "sheet", title: wb.title, author: wb.author, warnings: wb.warnings, missingFonts: [], dateSystem: wb.date1904 ? 1904 : 1900 }),
    dispose() { sheets.length = 0; },
  };
}
