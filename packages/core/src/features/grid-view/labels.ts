// A1 references and column labels.

import type { CellRange } from "../../domain/sheet.js";

/** Excel grid size (rows × columns). */
export const MAX_ROWS = 1_048_576;
/** Excel grid size (columns). */
export const MAX_COLS = 16_384;

/** 0-based column index → "A", "Z", "AA", … "XFD". */
export function colLabel(c: number): string {
  // Bijective base-26 has no zero digit: subtract 1 before each division
  let n = c + 1, s = "";
  while (n > 0) { const m = (n - 1) % 26; s = String.fromCharCode(65 + m) + s; n = Math.floor((n - 1) / 26); }
  return s;
}

/** "AB" → 27; undefined beyond XFD or for non-letters. */
export function parseColLabel(s: string): number | undefined {
  // At most three letters (XFD is the last column)
  if (!/^[A-Za-z]{1,3}$/.test(s)) return undefined;
  let n = 0;
  for (const ch of s.toUpperCase()) n = n * 26 + (ch.charCodeAt(0) - 64);
  return n - 1 < MAX_COLS ? n - 1 : undefined;
}

/** 0-based row/col → "B3". */
export function a1(row: number, col: number): string {
  return `${colLabel(col)}${row + 1}`;
}

/** "B3" or "$B$3" → { row, col }; undefined outside the grid. */
export function parseA1(ref: string): { readonly row: number; readonly col: number } | undefined {
  // Optional absolute markers, 1-3 letters, then 1-7 digits
  const m = /^\$?([A-Za-z]{1,3})\$?(\d{1,7})$/.exec(ref.trim());
  if (!m) return undefined;
  const col = parseColLabel(m[1] ?? "");
  const row = Number(m[2]) - 1;
  // Refuse addresses outside 1,048,576 × 16,384
  if (col === undefined || row < 0 || row >= MAX_ROWS) return undefined;
  return { row, col };
}

/** "A1:C20" (or a single cell) → a normalised range; undefined when malformed. */
export function parseRangeRef(ref: string): CellRange | undefined {
  // Whole-sheet name prefixes are stripped by callers; here only the cell part is parsed
  const [a, b] = ref.split(":");
  const p = parseA1(a ?? "");
  const q = b ? parseA1(b) : p;
  if (!p || !q) return undefined;
  // Normalise so the first cell is always top-left
  return { firstRow: Math.min(p.row, q.row), firstCol: Math.min(p.col, q.col), lastRow: Math.max(p.row, q.row), lastCol: Math.max(p.col, q.col) };
}

/** True when the cell lies inside the range. */
export function rangeContains(r: CellRange, row: number, col: number): boolean {
  return row >= r.firstRow && row <= r.lastRow && col >= r.firstCol && col <= r.lastCol;
}

/** Number of cells in a range. */
export function rangeArea(r: CellRange): number {
  return (r.lastRow - r.firstRow + 1) * (r.lastCol - r.firstCol + 1);
}
