// Bidirectional text (Unicode UAX #9) for right-to-left scripts: character classes, resolved embedding levels and the
// visual order of a line. Not in the reference as code: WordCraft and DeckCraft use the `unicode-bidi` crate; this is
// written from UAX #9 (revision 46) and reduced to what documents need:
// - no explicit embeddings, overrides or isolates (LRE/RLE/LRO/RLO/PDF/LRI/RLI/FSI/PDI are neutral): Word marks
//   direction with paragraph and run properties instead of control characters;
// - no bracket pairs (rule N0): brackets resolve as other neutrals;
// - the class table is compact ranges for the scripts and symbols documents use, not the full UnicodeData table.

/** Bidi character classes used here (BN and the explicit classes fold into ON). */
export type BidiClass = "L" | "R" | "AL" | "EN" | "ES" | "ET" | "AN" | "CS" | "NSM" | "B" | "S" | "WS" | "ON";

/** Inclusive code-point ranges per class, checked in order (earlier ranges win). */
const RANGES: readonly (readonly [number, number, BidiClass])[] = [
  [0x09, 0x09, "S"], [0x0a, 0x0a, "B"], [0x0b, 0x0b, "S"], [0x0c, 0x0c, "WS"], [0x0d, 0x0d, "B"], [0x1c, 0x1e, "B"], [0x1f, 0x1f, "S"], [0x20, 0x20, "WS"],
  [0x23, 0x25, "ET"], [0x2b, 0x2b, "ES"], [0x2c, 0x2c, "CS"], [0x2d, 0x2d, "ES"], [0x2e, 0x2f, "CS"], [0x30, 0x39, "EN"], [0x3a, 0x3a, "CS"],
  [0x85, 0x85, "B"], [0xa0, 0xa0, "CS"], [0xa2, 0xa5, "ET"], [0xb0, 0xb1, "ET"], [0xb2, 0xb3, "EN"], [0xb9, 0xb9, "EN"],
  [0x0600, 0x0605, "AN"], [0x0609, 0x060a, "ET"], [0x060c, 0x060c, "CS"], [0x0660, 0x0669, "AN"], [0x066a, 0x066a, "ET"], [0x066b, 0x066c, "AN"],
  [0x06dd, 0x06dd, "AN"], [0x06f0, 0x06f9, "EN"], [0x08e2, 0x08e2, "AN"],
  [0x0590, 0x05ff, "R"], [0x07c0, 0x085f, "R"], [0x0600, 0x07bf, "AL"], [0x0860, 0x08ff, "AL"],
  [0x0e3f, 0x0e3f, "ET"], [0x2000, 0x200a, "WS"], [0x200e, 0x200e, "L"], [0x200f, 0x200f, "R"], [0x2028, 0x2028, "WS"], [0x2029, 0x2029, "B"],
  [0x202f, 0x202f, "CS"], [0x2030, 0x2034, "ET"], [0x2044, 0x2044, "CS"], [0x205f, 0x205f, "WS"], [0x2070, 0x2070, "EN"], [0x2074, 0x2079, "EN"],
  [0x207a, 0x207b, "ES"], [0x2080, 0x2089, "EN"], [0x208a, 0x208b, "ES"], [0x20a0, 0x20cf, "ET"], [0x212e, 0x212e, "ET"], [0x2212, 0x2212, "ES"],
  [0x2213, 0x2213, "ET"], [0x3000, 0x3000, "WS"], [0xfb1d, 0xfb4f, "R"], [0xfb50, 0xfdff, "AL"], [0xfe50, 0xfe50, "CS"], [0xfe52, 0xfe52, "CS"],
  [0xfe55, 0xfe55, "CS"], [0xfe5f, 0xfe5f, "ET"], [0xfe62, 0xfe63, "ES"], [0xfe69, 0xfe6a, "ET"], [0xfe70, 0xfeff, "AL"], [0xff03, 0xff05, "ET"],
  [0xff0b, 0xff0b, "ES"], [0xff0c, 0xff0c, "CS"], [0xff0d, 0xff0d, "ES"], [0xff0e, 0xff0f, "CS"], [0xff10, 0xff19, "EN"], [0xff1a, 0xff1a, "CS"],
  [0xffe0, 0xffe1, "ET"], [0xffe5, 0xffe6, "ET"], [0x10800, 0x10fff, "R"], [0x1e800, 0x1edff, "R"], [0x1ee00, 0x1eeff, "AL"], [0x1ef00, 0x1efff, "R"],
];

/** Non-spacing and enclosing marks. */
const MARK = /^[\p{Mn}\p{Me}]$/u;
/** Letters, spacing marks and digits of other scripts are left-to-right. */
const STRONG_L = /^[\p{L}\p{Mc}\p{Nd}\p{Nl}]$/u;

/** The bidi class of one code point. */
export function bidiClass(cp: number): BidiClass {
  // Marks first (they occur inside the right-to-left blocks too), then the range table, then letters
  const ch = String.fromCodePoint(cp);
  if (MARK.test(ch)) return "NSM";
  for (const [a, b, c] of RANGES) if (cp >= a && cp <= b) return c;
  return STRONG_L.test(ch) ? "L" : "ON";
}

/** True when the text holds a right-to-left character or an Arabic number (only then does a line need reordering). */
export function needsBidi(text: string): boolean {
  // A quick scan: anything below the Hebrew block is never right-to-left
  for (const ch of text) {
    const cp = ch.codePointAt(0) ?? 0;
    if (cp < 0x0590) continue;
    // Hebrew, Arabic and the other right-to-left classes need the algorithm
    const c = bidiClass(cp);
    if (c === "R" || c === "AL" || c === "AN") return true;
  }
  return false;
}

/**
 * Resolved levels of one line (one isolating run sequence at paragraph level `para`): weak types (W1–W7), neutrals
 * (N1–N2), implicit levels (I1–I2) and the trailing-whitespace reset (L1).
 */
export function bidiLevels(classes: readonly BidiClass[], para: 0 | 1): number[] {
  const n = classes.length, t = [...classes], e: BidiClass = para ? "R" : "L";
  // W1: marks take the type of what they follow (the start-of-sequence type at the start)
  for (let i = 0; i < n; i++) if (t[i] === "NSM") t[i] = i ? t[i - 1]! : e;
  // W2: European digits after Arabic letters are Arabic numbers; W3: Arabic letters are right-to-left
  let strong: BidiClass = e;
  for (let i = 0; i < n; i++) {
    const c = t[i]!;
    if (c === "L" || c === "R" || c === "AL") strong = c;
    else if (c === "EN" && strong === "AL") t[i] = "AN";
  }
  for (let i = 0; i < n; i++) if (t[i] === "AL") t[i] = "R";
  // W4: one separator between two numbers of the same kind joins them
  for (let i = 1; i + 1 < n; i++) {
    const a = t[i - 1], b = t[i + 1];
    if (t[i] === "ES" && a === "EN" && b === "EN") t[i] = "EN";
    else if (t[i] === "CS" && a === b && (a === "EN" || a === "AN")) t[i] = a;
  }
  // W5: terminators (%, $, °) next to European numbers become numbers
  for (let i = 0; i < n; i++) {
    if (t[i] !== "ET") continue;
    let j = i;
    while (j < n && t[j] === "ET") j++;
    if ((i > 0 && t[i - 1] === "EN") || (j < n && t[j] === "EN")) for (let k = i; k < j; k++) t[k] = "EN";
    i = j - 1;
  }
  // W6: other separators and terminators are neutral; W7: European numbers after left-to-right text are left-to-right
  for (let i = 0; i < n; i++) if (t[i] === "ES" || t[i] === "ET" || t[i] === "CS") t[i] = "ON";
  strong = e;
  for (let i = 0; i < n; i++) {
    const c = t[i]!;
    if (c === "L" || c === "R") strong = c;
    else if (c === "EN" && strong === "L") t[i] = "L";
  }
  // N1/N2: a run of neutrals between two strong types of the same direction takes it (numbers count as R), else the
  // paragraph direction
  const dir = (c: BidiClass): "L" | "R" | undefined => (c === "L" ? "L" : c === "R" || c === "EN" || c === "AN" ? "R" : undefined);
  for (let i = 0; i < n; i++) {
    if (dir(t[i]!)) continue;
    let j = i;
    while (j < n && !dir(t[j]!)) j++;
    const before = i ? dir(t[i - 1]!)! : e, after = j < n ? dir(t[j]!)! : e;
    const fill: BidiClass = before === after ? before : e;
    for (let k = i; k < j; k++) t[k] = fill;
    i = j - 1;
  }
  // I1/I2: right-to-left and numbers raise the level from the paragraph's
  const levels = t.map((c) => (para === 0 ? (c === "R" ? 1 : c === "AN" || c === "EN" ? 2 : 0) : c === "L" || c === "EN" || c === "AN" ? 2 : 1));
  // L1: segment separators, and whitespace before them or at the line end, return to the paragraph level
  let trailing = true;
  for (let i = n - 1; i >= 0; i--) {
    const c = classes[i]!;
    if (c === "S" || c === "B") { levels[i] = para; trailing = true; }
    else if (trailing && c === "WS") levels[i] = para;
    else trailing = false;
  }
  return levels;
}

/** L2: the logical indices in visual order (from the highest level down, reverse every run at that level or above). */
export function visualOrder(levels: readonly number[]): number[] {
  // Start from logical order; the reversals run from the highest level to the lowest odd one
  const order = levels.map((_, i) => i);
  const max = Math.max(0, ...levels), minOdd = Math.min(...levels.filter((l) => l % 2 === 1), Infinity);
  for (let lv = max; lv >= minOdd && lv > 0; lv--) {
    // Reverse each maximal run whose levels are all at least lv
    for (let i = 0; i < order.length; i++) {
      if ((levels[order[i]!] ?? 0) < lv) continue;
      let j = i;
      while (j < order.length && (levels[order[j]!] ?? 0) >= lv) j++;
      order.splice(i, j - i, ...order.slice(i, j).reverse());
      i = j - 1;
    }
  }
  return order;
}

/** Mirrored glyphs for characters drawn right-to-left (L4, the common pairs of BidiMirroring.txt). */
const MIRROR: Readonly<Record<string, string>> = {
  "(": ")", ")": "(", "[": "]", "]": "[", "{": "}", "}": "{", "<": ">", ">": "<", "«": "»", "»": "«", "‹": "›", "›": "‹",
  "⟨": "⟩", "⟩": "⟨", "≤": "≥", "≥": "≤", "⁅": "⁆", "⁆": "⁅", "⌈": "⌉", "⌉": "⌈", "⌊": "⌋", "⌋": "⌊",
};

/** A right-to-left run in drawing order: clusters (a base and its marks) reversed, mirrored characters swapped. */
export function reverseRun(text: string): string {
  // Marks stay after their base so the reversed string still draws them on the right letter
  const clusters = text.match(/\P{M}\p{M}*|\p{M}+/gu) ?? [];
  return clusters.reverse().map((c) => MIRROR[c] ?? c).join("");
}
