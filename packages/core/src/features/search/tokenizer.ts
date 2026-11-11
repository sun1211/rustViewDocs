// Identifier-aware tokenizer: no stemming, no stop words (documents mix languages, codes and numbers), CJK as unigrams and bigrams.
// Reference: gitextension/docs/researchs/hybrid_search.md §4.5 (tokenizer rules, fixtures for SHAs, issue keys, camelCase, CJK).

import { foldText } from "./fold.js";

/** Version of the tokenizer rules. Indexes live in memory only, so it is informational; a change must keep tests green. */
export const TOKENIZER_VERSION = 1;

/** Most tokens one call returns: text from a hostile document can be arbitrarily long. */
export const MAX_TOKENS = 100_000;

/** One term with the range it came from in the original (unfolded) text, so highlights point at what the user sees. */
export interface Token {
  /** Folded term. */
  readonly term: string;
  readonly start: number;
  readonly end: number;
}

/** A word: letters, digits and marks, optionally joined by one of `- . @ / : ' ’` between word characters (file names, URLs, keys). */
const WORD = /[\p{L}\p{N}\p{M}_]+(?:[-.@/:'’][\p{L}\p{N}\p{M}_]+)*/gu;
/** Alternating runs of one script class: group 1 is CJK, group 2 everything else. */
const SCRIPT_RUNS = /([\p{scx=Han}\p{scx=Hira}\p{scx=Kana}\p{scx=Hang}]+)|([^\p{scx=Han}\p{scx=Hira}\p{scx=Kana}\p{scx=Hang}]+)/gu;
/** A hexadecimal run of 7 to 64 digits (abbreviated and full hashes, colours): kept whole, never split. */
const HEX_RUN = /^[0-9a-f]{7,64}$/i;
/** Characters that join the parts of a compound. */
const JOINERS = new Set(["-", ".", "@", "/", ":", "'", "’", "_"]);

/** Splits `text` into folded terms with their offsets. Compounds are kept and their parts added; see the fixtures. */
export function tokenize(text: string): Token[] {
  const out: Token[] = [];
  // 1. Words first: whitespace and punctuation never join anything but the joiners above
  for (const m of text.matchAll(WORD)) {
    if (out.length >= MAX_TOKENS) break;
    const word = m[0];
    const base = m.index;
    // 2. Each word is cut into script runs, because CJK and Latin need different treatment ("abc東京" is two words to search)
    for (const run of word.matchAll(SCRIPT_RUNS)) {
      const cjk = run[1];
      const other = run[2];
      if (cjk !== undefined) pushCjk(cjk, base + run.index, out);
      else if (other !== undefined) pushLatin(other, base + run.index, out);
    }
  }
  return out;
}

/** The folded terms of `text`, in order, with repeats (term frequency counts them). */
export function termsOf(text: string): string[] {
  return tokenize(text).map((t) => t.term);
}

/** CJK runs have no spaces, so every character is a term and every neighbouring pair is a term too (the usual bigram scheme). */
function pushCjk(run: string, base: number, out: Token[]): void {
  // Characters are walked by code point so a surrogate pair is never split
  const chars = Array.from(run);
  let offset = 0;
  for (let i = 0; i < chars.length; i++) {
    const ch = chars[i] ?? "";
    const next = chars[i + 1];
    // Unigram: one character
    out.push({ term: foldText(ch), start: base + offset, end: base + offset + ch.length });
    // Bigram: this character and the next one
    if (next !== undefined) out.push({ term: foldText(ch + next), start: base + offset, end: base + offset + ch.length + next.length });
    offset += ch.length;
  }
}

/** A Latin-like run: the whole compound first, then its parts (split at joiners and camelCase), except hex runs. */
function pushLatin(piece: string, base: number, out: Token[]): void {
  const whole = foldText(piece);
  // The compound is always a term: "gx-1234", "report_v2.xlsx", "a3f9c21" are searchable as typed
  out.push({ term: whole, start: base, end: base + piece.length });
  // Hashes and similar runs must not be cut at their digit/letter changes
  if (HEX_RUN.test(piece)) return;
  const ranges = partRanges(piece);
  // One part means the compound is the part
  if (ranges.length < 2) return;
  for (const [s, e] of ranges) {
    const part = piece.slice(s, e);
    // A lone letter ("e" of "e.g") is noise; a lone digit is a number and stays
    if (part.length < 2 && !/\p{N}/u.test(part)) continue;
    const term = foldText(part);
    if (term !== whole) out.push({ term, start: base + s, end: base + e });
  }
}

/** Ranges of the parts of a compound: pieces between joiners, cut again where camelCase changes case. */
function partRanges(piece: string): Array<readonly [number, number]> {
  const ranges: Array<readonly [number, number]> = [];
  let start = -1;
  for (let i = 0; i <= piece.length; i++) {
    const ch = piece[i];
    const joiner = ch !== undefined && JOINERS.has(ch);
    // A part ends at the end of the piece, at a joiner, or where lower→UPPER / UPPERUpper changes case
    const boundary = ch === undefined || joiner || (start >= 0 && isCamelBoundary(piece, i));
    if (boundary && start >= 0) {
      ranges.push([start, i]);
      start = -1;
    }
    // A new part starts at the first character that is not a joiner
    if (ch !== undefined && !joiner && start < 0) start = i;
  }
  return ranges;
}

/** True when a new camelCase word begins at `i`: "retryPolicy" at "P", "HTTPServer" at "S". */
function isCamelBoundary(s: string, i: number): boolean {
  const prev = s.charAt(i - 1);
  const cur = s.charAt(i);
  const next = s.charAt(i + 1);
  // lower or digit followed by upper: "retryPolicy", "v2Beta"
  if (/[\p{Ll}\p{N}]/u.test(prev) && /\p{Lu}/u.test(cur)) return true;
  // an acronym followed by a word: "HTTPServer" splits before "S" because "e" follows
  return /\p{Lu}/u.test(prev) && /\p{Lu}/u.test(cur) && next !== "" && /\p{Ll}/u.test(next);
}
