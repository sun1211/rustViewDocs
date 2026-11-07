// Automatic hyphenation: Liang's algorithm over TeX hyphenation patterns, per language.
// Engine: $WORDCRAFT proof::patterns (Patterns::parse, values, points) and proof::hyphen (language choice: German, Italian
// and Polish have their own patterns, every other language uses the English ones). Reduced: no Moby dictionary lookup
// before the patterns, no syllable heuristic for letters outside a pattern set, no Portuguese (BSD licence) or Bulgarian.

import { DE_PATTERNS, EN_US_PATTERNS, IT_PATTERNS, PL_PATTERNS } from "./hyphen-patterns.js";

/** Word's hyphenation settings (w:settings): on/off, zone in points, capitals, and the most hyphens in a row (0 = any). */
export interface HyphenSettings { readonly auto: boolean; readonly zone: number; readonly caps: boolean; readonly limit: number }

/** A parsed pattern set: inter-letter values by letter string, the longest pattern, and exception words. */
interface Patterns { readonly values: ReadonlyMap<string, readonly number[]>; readonly maxLen: number; readonly exceptions: ReadonlyMap<string, readonly number[]> }

/** Longest word hyphenated (longer "words" are URLs, hashes and the like). */
const MAX_WORD = 64;

/** The body of a TeX command's braces (`\patterns{…}`), or undefined. */
function block(text: string, command: string): string | undefined {
  const i = text.indexOf(`\\${command}{`);
  if (i < 0) return undefined;
  // The block ends at its closing brace (pattern files contain no nested braces)
  const start = i + command.length + 2, end = text.indexOf("}", start);
  return text.slice(start, end < 0 ? undefined : end);
}

/** Parses TeX pattern text: `\patterns{…}` and `\hyphenation{…}` blocks, or bare patterns; % starts a comment. */
function parse(src: string): Patterns {
  // Comments run to the end of the line
  const text = src.split("\n").map((l) => { const k = l.indexOf("%"); return k < 0 ? l : l.slice(0, k); }).join("\n");
  const body = block(text, "patterns") ?? (text.includes("\\") ? "" : text);
  const values = new Map<string, number[]>();
  let maxLen = 0;
  for (const tok of body.split(/\s+/)) {
    if (!tok) continue;
    // "a1b2c" → letters "abc" with the digit before each letter and after the last
    const letters: string[] = [], vals: number[] = [0];
    for (const ch of tok) {
      if (ch >= "0" && ch <= "9") vals[vals.length - 1] = Number(ch);
      else { letters.push(ch); vals.push(0); }
    }
    const key = letters.join("");
    values.set(key, vals);
    maxLen = Math.max(maxLen, letters.length);
  }
  // Exceptions: words written with their hyphens ("ta-ble"); the break points are where the hyphens were
  const exceptions = new Map<string, number[]>();
  for (const w of (block(text, "hyphenation") ?? "").split(/\s+/)) {
    if (!w) continue;
    const pts: number[] = [];
    let n = 0;
    for (const ch of w) { if (ch === "-") pts.push(n); else n++; }
    exceptions.set(w.replace(/-/g, ""), pts);
  }
  return { values, maxLen, exceptions };
}

/** The pattern set and the shortest fragments before and after a hyphen for a language tag ("de-DE", "en-US"). */
function patternsFor(lang: string | undefined): { key: string; src: string; left: number; right: number } {
  const l = (lang ?? "en").toLowerCase();
  // TeX's \lefthyphenmin/\righthyphenmin per language; everything without its own set uses English
  if (l.startsWith("de")) return { key: "de", src: DE_PATTERNS, left: 2, right: 2 };
  if (l.startsWith("it")) return { key: "it", src: IT_PATTERNS, left: 2, right: 2 };
  if (l.startsWith("pl")) return { key: "pl", src: PL_PATTERNS, left: 2, right: 2 };
  return { key: "en", src: EN_US_PATTERNS, left: 2, right: 3 };
}

/** Finds hyphenation points of words. Pattern sets are parsed on first use and kept by this instance. */
export class Hyphenator {
  private readonly sets = new Map<string, Patterns>();

  /**
   * Character offsets in `word` where a hyphen may go (a break before that character), for the language. Leading and
   * trailing punctuation is kept out of the analysis; words of fewer than five letters are never broken.
   */
  points(word: string, lang: string | undefined): number[] {
    // The letters inside any surrounding punctuation ("(information)," → "information")
    const m = /^([^\p{L}]*)([\p{L}'’]+)([^\p{L}]*)$/u.exec(word);
    if (!m || [...m[2]!].length < 5 || word.length > MAX_WORD) return [];
    const lead = m[1]!.length, core = m[2]!.toLowerCase();
    const spec = patternsFor(lang);
    let set = this.sets.get(spec.key);
    if (!set) { set = parse(spec.src); this.sets.set(spec.key, set); }
    const chars = [...core];
    // Exception words give their points directly
    const exc = set.exceptions.get(core);
    let pts: number[];
    if (exc) pts = [...exc];
    else {
      // Liang: every substring of ".word." that is a pattern raises the values between its letters; odd values break
      const w = [".", ...chars, "."], vals = new Array<number>(w.length + 1).fill(0);
      for (let i = 0; i < w.length; i++) {
        let key = "";
        for (let j = i; j < w.length && j - i < set.maxLen; j++) {
          key += w[j];
          const v = set.values.get(key);
          if (v) for (let k = 0; k < v.length; k++) vals[i + k] = Math.max(vals[i + k]!, v[k]!);
        }
      }
      // vals[i + 1] is the value before chars[i] (the leading dot shifts everything by one)
      pts = [];
      for (let i = 1; i < chars.length; i++) if ((vals[i + 1] ?? 0) % 2 === 1) pts.push(i);
    }
    // Keep the language's shortest fragments, then map back to offsets in the original word (UTF-16 units)
    const unitsBefore = (n: number): number => chars.slice(0, n).join("").length;
    return pts.filter((i) => i >= spec.left && chars.length - i >= spec.right).map((i) => lead + unitsBefore(i));
  }
}
