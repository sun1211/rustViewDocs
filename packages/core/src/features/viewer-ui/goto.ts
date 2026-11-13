// "Go to" for cells: `D25` or `Sheet2!B3` (design "GoToPopover"). Pure; the sheet list comes from the document.
import { parseA1 } from "../grid-view/index.js";
import { parseSheetLocation } from "../links/index.js";

/** A resolved cell location. */
export interface CellLocation {
  readonly sheet: number;
  readonly row: number;
  readonly col: number;
}

/** Resolves text such as "B7" or "Sheet2!A1" against the sheet names; `undefined` when it does not name a cell. */
export function resolveCellLocation(text: string, sheetNames: readonly string[], currentSheet: number): CellLocation | undefined {
  const input = text.trim();
  if (input === "") return undefined;
  // 1. A qualified reference names its sheet; an unqualified one stays on the current sheet
  const qualified = parseSheetLocation(input);
  const sheetName = qualified?.sheet;
  const ref = qualified?.ref ?? input;
  const sheet = sheetName === undefined ? currentSheet : sheetNames.findIndex((n) => n.toLowerCase() === sheetName.toLowerCase());
  if (sheet < 0) return undefined;
  // 2. The reference itself ("B7") becomes zero-based row and column
  const cell = parseA1(ref);
  if (!cell) return undefined;
  return { sheet, row: cell.row, col: cell.col };
}
