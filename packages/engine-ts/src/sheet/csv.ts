// CSV/TSV -> sheet model. RFC 4180 quoting; delimiter sniffed from the first line.

import type { StyleRecord } from "@viewdocs/core";
import type { SheetModel, WorkbookModel } from "./model.js";

export function sniffDelimiter(text: string): string {
  const line = text.slice(0, text.indexOf("\n") < 0 ? 4096 : Math.min(text.indexOf("\n"), 4096));
  const counts = [",", "\t", ";"].map((d) => [d, line.split(d).length - 1] as const);
  return counts.sort((a, b) => b[1] - a[1])[0]![1] > 0 ? counts.sort((a, b) => b[1] - a[1])[0]![0] : ",";
}

export function parseDelimited(text: string, delim: string, maxCells = 20_000_000): string[][] {
  const rows: string[][] = [];
  let row: string[] = [], cur = "", q = false, cells = 0;
  const end = () => { row.push(cur); cur = ""; };
  for (let i = text.charCodeAt(0) === 0xfeff ? 1 : 0; i < text.length; i++) {
    const ch = text[i]!;
    if (q) {
      if (ch === '"') { if (text[i + 1] === '"') { cur += '"'; i++; } else q = false; } else cur += ch;
    } else if (ch === '"' && cur === "") q = true;
    else if (ch === delim) end();
    else if (ch === "\n" || ch === "\r") {
      if (ch === "\r" && text[i + 1] === "\n") i++;
      end(); cells += row.length;
      if (cells > maxCells) throw new Error("too many cells");
      rows.push(row); row = [];
    } else cur += ch;
  }
  if (cur !== "" || row.length) { end(); rows.push(row); }
  return rows;
}

const BASE_STYLE: StyleRecord = {
  font: { name: "Calibri", size: 11, bold: false, italic: false, underline: "none", strike: false, color: "#000000" },
  borders: {}, align: { h: "general", v: "bottom", wrap: false, shrink: false, indent: 0, rotation: 0 }, numFmt: "General",
};

export function readCsv(name: string, bytes: Uint8Array): WorkbookModel {
  const text = new TextDecoder("utf-8").decode(bytes);
  const delim = /\.tsv$/i.test(name) ? "\t" : sniffDelimiter(text);
  const grid = parseDelimited(text, delim);
  const m: SheetModel = {
    name: "Sheet1", rows: new Map(), rowHeights: new Map(), hiddenRows: new Set(), colWidths: new Map(), hiddenCols: new Set(),
    defaultColW: 64, defaultRowH: 20, merges: [], showGridlines: true, showHeadings: true, rtl: false, zoom: 1,
    links: [], comments: [], cf: [], maxRow: -1, maxCol: -1,
  };
  grid.forEach((cells, r) => {
    cells.forEach((v, c) => {
      if (v === "") return;
      const num = /^-?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(v.trim()) ? Number(v) : NaN;
      let rowMap = m.rows.get(r);
      if (!rowMap) { rowMap = new Map(); m.rows.set(r, rowMap); }
      rowMap.set(c, { raw: Number.isFinite(num) ? { t: "n", v: num } : { t: "s", v }, style: 0 });
      m.maxRow = Math.max(m.maxRow, r); m.maxCol = Math.max(m.maxCol, c);
    });
  });
  return { sheets: [{ meta: { name: "Sheet1", visible: "visible" }, model: m }], styles: [BASE_STYLE], date1904: false, warnings: [] };
}
