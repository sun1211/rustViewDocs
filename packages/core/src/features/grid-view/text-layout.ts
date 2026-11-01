// Cell text decisions (GridCraft ui-egui rules): overflow into empty neighbours, clipping, "####" for numbers.

import type { CellView } from "../../domain/sheet.js";
import type { GridMetrics } from "./metrics.js";
import { MAX_COLS } from "./labels.js";

/** How far a left-aligned, unwrapped text cell may spill into empty cells to its right (in columns). */
export function overflowColumns(m: GridMetrics, row: number, col: number, textWidthCss: number, isEmpty: (r: number, c: number) => boolean): number {
  let avail = m.colW(col), n = 0;
  // Keep borrowing empty neighbours until the text fits or a non-empty cell stops it
  while (avail < textWidthCss && col + n + 1 < MAX_COLS && isEmpty(row, col + n + 1)) { n++; avail += m.colW(col + n); }
  return n;
}

/** Excel shows "####" when a number does not fit its column (text is clipped instead). */
export function shouldShowHashes(cell: CellView, textWidthCss: number, colWidthCss: number): boolean {
  return cell.numeric && textWidthCss > colWidthCss;
}

/** Horizontal alignment after applying Excel's "general" rule (numbers right, text left, booleans/errors centre). */
export function effectiveAlign(cell: CellView, styleAlign: string): "left" | "center" | "right" {
  // An explicit alignment wins over the type-based default
  if (styleAlign === "left" || styleAlign === "center" || styleAlign === "right") return styleAlign;
  if (styleAlign === "centerContinuous" || styleAlign === "distributed") return "center";
  if (cell.error || cell.text === "TRUE" || cell.text === "FALSE") return "center";
  return cell.numeric ? "right" : "left";
}
