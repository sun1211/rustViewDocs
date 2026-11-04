// Quick statistics for the sheet status strip (design system "SheetTabs": Sum, Average, Count of the selection).
import type { CellView } from "../../domain/sheet.js";

/** Sum, average and count of a selected range. */
export interface QuickStats {
  /** Cells with content. */
  readonly count: number;
  /** Cells that hold a number. */
  readonly numericCount: number;
  readonly sum: number;
  /** Mean of the numeric cells; `undefined` when there are none. */
  readonly average: number | undefined;
}

/** Matches the first number in a display string: digits with optional thousands commas, decimals and an exponent. */
const NUMBER_IN_TEXT = /(\d[\d,]*\.?\d*|\.\d+)(?:[eE]([+-]?\d+))?/;

/** Parses a formatted number ("1,200.50", "$5", "(3)", "-7", "12%") to its displayed value; `undefined` for text. */
export function parseDisplayNumber(text: string): number | undefined {
  // 1. Find the digits; text without any is not a number
  const m = NUMBER_IN_TEXT.exec(text.trim());
  if (!m || !m[1]) return undefined;
  // 2. Drop thousands separators and apply the exponent
  const base = Number.parseFloat(m[1].replace(/,/g, ""));
  const value = m[2] ? base * 10 ** Number.parseInt(m[2], 10) : base;
  if (!Number.isFinite(value)) return undefined;
  // 3. Negative when written with a leading minus, a trailing minus or accounting parentheses
  const t = text.trim();
  const negative = t.startsWith("-") || t.endsWith("-") || /^\(.*\)$/.test(t);
  return negative ? -value : value;
}

/** Statistics over the cells of a selection; only cells flagged numeric by the engine feed Sum and Average. */
export function quickStats(cells: readonly CellView[]): QuickStats {
  let count = 0;
  let numericCount = 0;
  let sum = 0;
  for (const cell of cells) {
    // Empty display text is an empty cell: it is not counted (Excel's Count ignores blanks)
    if (cell.text === "" && cell.error === undefined) continue;
    count += 1;
    // Only engine-flagged numbers (numbers and dates) are summed; text that looks numeric stays text
    if (!cell.numeric) continue;
    const n = parseDisplayNumber(cell.text);
    if (n === undefined) continue;
    numericCount += 1;
    sum += n;
  }
  return { count, numericCount, sum, average: numericCount > 0 ? sum / numericCount : undefined };
}
