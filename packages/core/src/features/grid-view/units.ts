// Sheet unit conversions (convention §7): the only place sheet sizes change units.
// GridCraft stores sizes as CSS px at 96 dpi; files store row heights in points and widths in characters.

/** Maximum digit width of the default font (Calibri 11) in CSS px, the unit of Excel column widths. */
export const MAX_DIGIT_WIDTH_CSS = 7;

/** Row height in points → CSS px. */
export function rowPtToCss(pt: number): number {
  return (pt * 96) / 72;
}
/** Column width in characters (as stored in the file, padding included) → CSS px. */
export function colCharsToCss(chars: number): number {
  return Math.round(chars * MAX_DIGIT_WIDTH_CSS);
}
/** Default column width when only `baseColWidth` is known: base chars + 5 px padding, rounded up to 8 px. */
export function defaultColCss(baseChars: number): number {
  // Excel rounds to a multiple of 8 px (8 chars → 64 px)
  return Math.ceil((baseChars * MAX_DIGIT_WIDTH_CSS + 5) / 8) * 8;
}
/** EMU (drawing offsets) → CSS px. */
export function emuToCss(emu: number): number {
  return emu / 9525;
}
