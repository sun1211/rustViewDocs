// Cell selection for the sheet viewer: moving the active cell with the keyboard, extending ranges, and scrolling it into view.
import type { CellRange } from "@viewdocs/core/domain";
import { MAX_COLS, MAX_ROWS, type GridMetrics } from "@viewdocs/core/features";

/** A cell address. */
export interface CellAddress {
  readonly row: number;
  readonly col: number;
}

/** The selection: an active cell and the range it was extended to (the range always contains the active cell). */
export interface SheetSelection {
  readonly active: CellAddress;
  readonly range: CellRange;
}

/** A selection of a single cell. */
export function selectCell(cell: CellAddress): SheetSelection {
  return { active: cell, range: { firstRow: cell.row, firstCol: cell.col, lastRow: cell.row, lastCol: cell.col } };
}

/** The moving end of the selection: the corner of the range opposite the anchor (the anchor itself for a single cell). */
export function focusCell(sel: SheetSelection): CellAddress {
  const { active, range } = sel;
  // The anchor sits on one edge of the range; the focus is on the other edge of each axis
  return {
    row: active.row === range.firstRow ? range.lastRow : range.firstRow,
    col: active.col === range.firstCol ? range.lastCol : range.firstCol,
  };
}

/** Extends the selection from its anchor to `to` (shift+click, drag, shift+arrow). The anchor is the active cell. */
export function extendSelection(sel: SheetSelection, to: CellAddress): SheetSelection {
  // The new range spans the anchor and the target in any direction
  // The anchor stays the active cell
  return {
    active: sel.active,
    range: {
      firstRow: Math.min(sel.active.row, to.row), lastRow: Math.max(sel.active.row, to.row),
      firstCol: Math.min(sel.active.col, to.col), lastCol: Math.max(sel.active.col, to.col),
    },
  };
}

/** Keys that move the active cell. */
export type MoveKey = "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "PageUp" | "PageDown" | "Home" | "End";

/** The cell one move away, clamped to the sheet; PageUp/Down jump by `pageRows` rows; Home goes to column A. */
export function moveCell(from: CellAddress, key: MoveKey, pageRows: number, usedRows: number, usedCols: number): CellAddress {
  // PageUp and PageDown jump by the visible rows
  // The move limit is the used area plus nothing: a viewer has no reason to wander into the empty rest of the grid
  const maxRow = Math.max(0, Math.min(MAX_ROWS - 1, usedRows - 1));
  const maxCol = Math.max(0, Math.min(MAX_COLS - 1, usedCols - 1));
  const clamp = (v: number, max: number): number => Math.max(0, Math.min(v, max));
  switch (key) {
    case "ArrowUp": return { row: clamp(from.row - 1, maxRow), col: from.col };
    case "ArrowDown": return { row: clamp(from.row + 1, maxRow), col: from.col };
    case "ArrowLeft": return { row: from.row, col: clamp(from.col - 1, maxCol) };
    case "ArrowRight": return { row: from.row, col: clamp(from.col + 1, maxCol) };
    case "PageUp": return { row: clamp(from.row - pageRows, maxRow), col: from.col };
    case "PageDown": return { row: clamp(from.row + pageRows, maxRow), col: from.col };
    case "Home": return { row: from.row, col: 0 };
    case "End": return { row: from.row, col: maxCol };
  }
}

/** Scroll offsets that bring a cell into view with the smallest movement (frozen panes keep their own place). */
export function scrollToReveal(m: GridMetrics, cell: CellAddress, scroll: { readonly x: number; readonly y: number }, viewport: { readonly width: number; readonly height: number }): { readonly x: number; readonly y: number } {
  // Frozen rows and columns never scroll, so they are never "out of view"
  const rect = m.cellRect(cell.row, cell.col);
  // Cells in the frozen block never scroll; for the rest, the body starts after the frozen block
  const frozenW = m.colX(m.freezeCols);
  const frozenH = m.rowY(m.freezeRows);
  const bodyW = viewport.width - m.rowHeaderWidthCss - frozenW;
  const bodyH = viewport.height - m.colHeaderHeightCss - frozenH;
  let x = scroll.x;
  let y = scroll.y;
  if (cell.col >= m.freezeCols) {
    // Position of the cell inside the scrolling body
    const left = rect.x - frozenW;
    if (left < x) x = left;
    else if (left + rect.w > x + bodyW) x = left + rect.w - bodyW;
  }
  if (cell.row >= m.freezeRows) {
    const top = rect.y - frozenH;
    if (top < y) y = top;
    else if (top + rect.h > y + bodyH) y = top + rect.h - bodyH;
  }
  return { x: Math.max(0, x), y: Math.max(0, y) };
}
