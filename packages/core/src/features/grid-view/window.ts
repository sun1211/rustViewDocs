// Turns a visible range into a fetch window with a prefetch margin, capped by `maxCellWindow` (convention §11.2).

import type { CellRange } from "../../domain/sheet.js";
import { MAX_COLS, MAX_ROWS, rangeArea } from "./labels.js";

/** Expands the visible range by a margin and shrinks it until it fits the cell cap. */
export function planGridWindow(visible: CellRange, marginRows: number, marginCols: number, maxCells: number): CellRange {
  // Prefetch margin on every side, clamped to the grid
  let w: CellRange = {
    firstRow: Math.max(0, visible.firstRow - marginRows), lastRow: Math.min(MAX_ROWS - 1, visible.lastRow + marginRows),
    firstCol: Math.max(0, visible.firstCol - marginCols), lastCol: Math.min(MAX_COLS - 1, visible.lastCol + marginCols),
  };
  // Drop the margin when even the visible part is huge; then clip rows so the window never exceeds the cap
  if (rangeArea(w) > maxCells) w = visible;
  if (rangeArea(w) > maxCells) {
    const cols = w.lastCol - w.firstCol + 1;
    w = { ...w, lastRow: w.firstRow + Math.max(0, Math.floor(maxCells / cols) - 1) };
  }
  return w;
}
