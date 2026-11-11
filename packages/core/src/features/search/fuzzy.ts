// Typo and prefix tolerance on the vocabulary: bounded edit distance and how many edits a word of a given length may have.
// Reference: gitextension/docs/researchs/hybrid_search.md §2.10 (no typo tolerance in pghybrid) and §3.5 (fuzzy as a separate signal).

/** Prefixes shorter than this are not expanded (a single letter would match half the vocabulary). */
export const MIN_PREFIX_LENGTH = 2;

/** Edits allowed for a term: none up to 3 letters, one up to 6, two beyond (Lucene's AUTO rule), none for identifiers. */
export function maxEditsFor(term: string): number {
  // Identifiers must match exactly: "1234" is not a typo of "1235", and "gx-1234" is not "gx-1235"
  if (/[\p{N}\-.@/:'_]/u.test(term)) return 0;
  // CJK terms are unigrams and bigrams: one edit would change the word
  if (/[\p{scx=Han}\p{scx=Hira}\p{scx=Kana}\p{scx=Hang}]/u.test(term)) return 0;
  const length = Array.from(term).length;
  if (length <= 3) return 0;
  return length <= 6 ? 1 : 2;
}

/**
 * Optimal-string-alignment distance (insert, delete, replace, swap of neighbours) between `a` and `b`, or `max + 1` as soon
 * as it is certain to exceed `max`. Bounded so that scanning a large vocabulary stays cheap.
 */
export function editDistance(a: string, b: string, max: number): number {
  // Strings whose lengths differ by more than `max` cannot be that close
  if (Math.abs(a.length - b.length) > max) return max + 1;
  if (a === b) return 0;
  // Three rolling rows: two back (for swaps), the previous, and the one being filled
  let twoBack: number[] = [];
  let prev: number[] = Array.from({ length: b.length + 1 }, (_, j) => j);
  for (let i = 1; i <= a.length; i++) {
    const row: number[] = [i];
    let rowMin = i;
    for (let j = 1; j <= b.length; j++) {
      const cost = a.charCodeAt(i - 1) === b.charCodeAt(j - 1) ? 0 : 1;
      let best = Math.min((prev[j] ?? 0) + 1, (row[j - 1] ?? 0) + 1, (prev[j - 1] ?? 0) + cost);
      // Swapping two neighbouring letters ("teh" → "the") costs one edit, not two
      if (i > 1 && j > 1 && a.charCodeAt(i - 1) === b.charCodeAt(j - 2) && a.charCodeAt(i - 2) === b.charCodeAt(j - 1)) {
        best = Math.min(best, (twoBack[j - 2] ?? 0) + 1);
      }
      row.push(best);
      if (best < rowMin) rowMin = best;
    }
    // Every cell of this row already exceeds the bound, so every later row will too
    if (rowMin > max) return max + 1;
    twoBack = prev;
    prev = row;
  }
  return Math.min(prev[b.length] ?? max + 1, max + 1);
}
