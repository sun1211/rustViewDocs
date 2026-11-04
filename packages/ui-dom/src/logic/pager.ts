// Page box input: parsing what the user typed and validating it against the page count (design "PageInput").

/** Parses "12" (1-based) into a 0-based index inside `[0, total)`; `undefined` for anything else. */
export function parsePageInput(text: string, total: number): number | undefined {
  // Only plain digits count: "1e3", "-2" and "3.5" are mistakes, not page numbers
  const trimmed = text.trim();
  if (!/^\d{1,7}$/.test(trimmed)) return undefined;
  const page = Number.parseInt(trimmed, 10);
  if (page < 1 || page > total) return undefined;
  return page - 1;
}

/** The text shown in the box for a 0-based index. */
export function pageInputText(index: number): string {
  return String(index + 1);
}

/** Clamps an index into `[0, total)`; an empty document stays at 0. */
export function clampIndex(index: number, total: number): number {
  return Math.max(0, Math.min(index, Math.max(0, total - 1)));
}
