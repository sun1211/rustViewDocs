// Text folding for search: case, accents and compatibility forms are removed so "Café", "CAFE" and "café" are one word.
// Reference: gitextension/docs/researchs/hybrid_search.md §4.5 (tokenizer rules) and §1.4 (text-config mismatch).

/** One CJK character: Han, Hiragana, Katakana or Hangul (Script_Extensions, so the prolonged sound mark counts). */
const CJK_CHAR = /[\p{scx=Han}\p{scx=Hira}\p{scx=Kana}\p{scx=Hang}]/u;
/** Alternating runs: group 1 is a run of CJK characters, group 2 a run of anything else. */
const SCRIPT_RUNS = /([\p{scx=Han}\p{scx=Hira}\p{scx=Kana}\p{scx=Hang}]+)|([^\p{scx=Han}\p{scx=Hira}\p{scx=Kana}\p{scx=Hang}]+)/gu;
/** Letters that Unicode decomposition leaves alone but search should treat as their ASCII spelling. */
const SPECIAL_LETTERS = /[ßæœøđðþłı]/g;
const SPECIAL_MAP: Readonly<Record<string, string>> = { "ß": "ss", "æ": "ae", "œ": "oe", "ø": "o", "đ": "d", "ð": "d", "þ": "th", "ł": "l", "ı": "i" };

/** True when `ch` (one character) is Han, Hiragana, Katakana or Hangul. */
export function isCjkChar(ch: string): boolean {
  return CJK_CHAR.test(ch);
}

/** Folds a non-CJK run: lowercase, decompose, drop combining marks, spell out the few letters that do not decompose. */
function foldLatinRun(run: string): string {
  // Lowercase first so "İ" and "Σ" fold the same way in a query and in a document
  const decomposed = run.toLowerCase().normalize("NFKD").replace(/\p{M}/gu, "");
  return decomposed.replace(SPECIAL_LETTERS, (c) => SPECIAL_MAP[c] ?? c);
}

/** Folds text for matching: accents stripped and lowercased outside CJK, compatibility-composed (full width → normal) inside it. */
export function foldText(text: string): string {
  // Fast path: pure ASCII needs only lowercasing
  if (/^\p{ASCII}*$/u.test(text)) return text.toLowerCase();
  // Each script run is normalised on its own: stripping marks must never damage Hangul or kana
  return text.replace(SCRIPT_RUNS, (_whole, cjk: string | undefined, other: string | undefined) => {
    if (cjk !== undefined) return cjk.normalize("NFKC");
    return foldLatinRun(other ?? "");
  });
}

/**
 * A comparison key for phrase matching: folded, with every run of non-letters and non-digits collapsed to one space, so
 * "Renewal,  Notice" and "renewal notice" are the same phrase and "GX-1234" is "gx 1234".
 */
export function phraseText(text: string): string {
  return foldText(text).replace(/[^\p{L}\p{N}\p{M}]+/gu, " ").trim();
}

/**
 * Number of whole-word occurrences of `phrase` (a `phraseText` key) in `haystack` (also a key). A match may not touch a
 * letter or digit on either side, except next to CJK characters, which have no spaces between words.
 */
export function countPhrase(haystack: string, phrase: string): number {
  // An empty phrase matches nothing (it would match everywhere)
  if (phrase === "") return 0;
  const wordChar = /[\p{L}\p{N}\p{M}]/u;
  const startsCjk = isCjkChar(phrase.charAt(0));
  const endsCjk = isCjkChar(phrase.charAt(phrase.length - 1));
  let count = 0;
  for (let i = haystack.indexOf(phrase); i >= 0; i = haystack.indexOf(phrase, i + phrase.length)) {
    // Whole-word rule: the characters around the match must not continue a word (unless the edge is CJK)
    const before = haystack.charAt(i - 1);
    const after = haystack.charAt(i + phrase.length);
    const leftOk = startsCjk || before === "" || !wordChar.test(before);
    const rightOk = endsCjk || after === "" || !wordChar.test(after);
    if (leftOk && rightOk) count += 1;
  }
  return count;
}
