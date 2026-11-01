// Copy a cell range as tab-separated text (architect §7.3 step 4).

import type { CellRange, CellView } from "../../domain/sheet.js";

/** Upper bound on copied cells so a whole-sheet selection cannot allocate unbounded memory. */
export const MAX_COPY_CELLS = 5_000_000;

/** Range → TSV using the display text; empty cells are empty fields. */
export function toTsv(cells: readonly CellView[], range: CellRange): string {
  const rows = range.lastRow - range.firstRow + 1, cols = range.lastCol - range.firstCol + 1;
  // Guard: empty or oversized selections copy nothing
  if (rows <= 0 || cols <= 0 || rows * cols > MAX_COPY_CELLS) return "";
  const grid: string[][] = Array.from({ length: rows }, () => new Array<string>(cols).fill(""));
  for (const cell of cells) {
    // The window may hold cells outside the copied range
    if (cell.row < range.firstRow || cell.row > range.lastRow || cell.col < range.firstCol || cell.col > range.lastCol) continue;
    // Tabs and newlines inside a cell would break the TSV structure
    grid[cell.row - range.firstRow]![cell.col - range.firstCol] = cell.text.replace(/[\t\r\n]+/g, " ");
  }
  return grid.map((r) => r.join("\t")).join("\n");
}
