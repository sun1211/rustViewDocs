// CSV/TSV → workbook (GridCraft xlsx::read_csv): RFC 4180 quoting; delimiter sniffed from the first line.

import { decodeText } from "../formats/decode-text.js";
import { BASE_STYLE, emptySheet, setCell, type WorkbookModel } from "./model.js";

/** Picks the most frequent of comma, tab and semicolon in the first line (comma on ties or none). */
export function sniffDelimiter(text: string): string {
  // Look only at the first line (capped at 4 KiB)
  const nl = text.indexOf("\n");
  const line = text.slice(0, nl < 0 ? 4096 : Math.min(nl, 4096));
  const best = [",", "\t", ";"].map((d) => [d, line.split(d).length - 1] as const).sort((a, b) => b[1] - a[1])[0]!;
  return best[1] > 0 ? best[0] : ",";
}

/** Parses delimited text into rows of fields; `maxCells` bounds memory. */
export function parseDelimited(text: string, delim: string, maxCells = 20_000_000): string[][] {
  const rows: string[][] = [];
  let row: string[] = [], cur = "", q = false, cells = 0;
  const end = (): void => { row.push(cur); cur = ""; };
  for (let i = text.charCodeAt(0) === 0xfeff ? 1 : 0; i < text.length; i++) {
    const ch = text[i]!;
    // Inside quotes delimiters and newlines are data; a doubled quote is an escaped quote
    if (q) { if (ch === '"') { if (text[i + 1] === '"') { cur += '"'; i++; } else q = false; } else cur += ch; }
    else if (ch === '"' && cur === "") q = true;
    else if (ch === delim) end();
    else if (ch === "\n" || ch === "\r") {
      // CRLF counts as one row break
      if (ch === "\r" && text[i + 1] === "\n") i++;
      end(); cells += row.length;
      if (cells > maxCells) throw new Error("too many cells");
      rows.push(row); row = [];
    } else cur += ch;
  }
  // Last row without a trailing newline
  if (cur !== "" || row.length) { end(); rows.push(row); }
  return rows;
}

/** Reads CSV/TSV bytes into a one-sheet workbook; numbers are detected so they right-align and format. */
export function readCsv(format: "csv" | "tsv", bytes: Uint8Array, maxCells: number): WorkbookModel {
  // Decode, pick the delimiter, then fill one sheet; the field count is capped
  const text = decodeText(bytes);
  const delim = format === "tsv" ? "\t" : sniffDelimiter(text);
  const m = emptySheet("Sheet1");
  parseDelimited(text, delim, maxCells).forEach((fields, r) => fields.forEach((v, c) => {
    // Plain decimal or scientific numbers only (no thousands separators, so "1,5" stays text)
    if (v === "" || r >= 1_048_576 || c >= 16_384) return;
    const num = /^-?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(v.trim()) ? Number(v) : NaN;
    setCell(m, r, c, { raw: Number.isFinite(num) ? { t: "n", v: num } : { t: "s", v }, style: 0 });
  }));
  return { sheets: [{ meta: { name: "Sheet1", visibility: "visible" }, model: m }], styles: [BASE_STYLE], names: new Map(), date1904: false, warnings: new Map(), sourceFormat: format };
}
