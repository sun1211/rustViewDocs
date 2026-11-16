// The text the formula bar shows for a cell (design "CellBar"). Pure, so ui-dom and ui-native show the same text.

/** Most characters the formula bar shows: Excel's own per-cell limit, so a real workbook is never cut but a crafted file cannot freeze the UI. */
export const MAX_FORMULA_CHARS = 32_767;

/** The text for the formula bar, cut at the cap (never in the middle of a surrogate pair). */
export function clipFormulaText(text: string): string {
  // 1. Within the cap: show everything, exactly as the cell holds it
  if (text.length <= MAX_FORMULA_CHARS) return text;
  // 2. Over the cap (only a crafted file gets here): cut at the cap
  const cut = text.slice(0, MAX_FORMULA_CHARS);
  // 3. A cut between the two halves of an emoji would leave a lone high surrogate: drop it
  const last = cut.charCodeAt(cut.length - 1);
  if (last >= 0xd800 && last <= 0xdbff) return cut.slice(0, -1);
  return cut;
}
