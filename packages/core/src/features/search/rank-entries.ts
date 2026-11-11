// Ranking the app's own lists (commands, open tabs, recent files, outline entries) with the same engine as document search.
// A short list is indexed per call: the cost is a few hundred tokens, and nothing is kept between calls.
// Reference: gitextension/docs/researchs/hybrid_search.md §4.1 (command palette: token + fuzzy), SD-8.

import type { SearchSignal, TextRange } from "../../domain/search.js";
import { matchedSignals } from "./fusion.js";
import { HybridIndex, MAX_CANDIDATES } from "./hybrid-index.js";
import { parseSearchQuery } from "./query-parser.js";
import { highlightRanges } from "./snippet.js";

/** Something to rank: a title (matched hardest), extra keywords and the caller's own value. */
export interface RankableEntry<T> {
  readonly id: string;
  readonly title: string;
  readonly keywords?: string;
  readonly value: T;
}

/** A ranked entry with the ranges of its title to emphasise. */
export interface RankedEntry<T> {
  readonly id: string;
  readonly value: T;
  readonly score: number;
  readonly matchedBy: readonly SearchSignal[];
  readonly titleMarks: readonly TextRange[];
}

/** Options of `rankEntries`. */
export interface RankEntriesOptions {
  /** Most entries returned (default all). */
  readonly limit?: number;
  /** Treat the last word as still being typed, so "ren" finds "Rename" (default true). */
  readonly prefix?: boolean;
}

/** Ranks entries for a query; a blank query keeps the given order (the palette's default list). */
export function rankEntries<T>(query: string, entries: readonly RankableEntry<T>[], options: RankEntriesOptions = {}): RankedEntry<T>[] {
  const limit = options.limit ?? entries.length;
  // A trailing space tells the parser the last word is finished, which switches prefix matching off
  const parsed = parseSearchQuery(options.prefix === false ? `${query} ` : query);
  // 1. Nothing to match (blank, or only operators): the list as given, in its own order
  if (!parsed.hasPositive) {
    return entries.slice(0, limit).map((e) => ({ id: e.id, value: e.value, score: 0, matchedBy: [], titleMarks: [] }));
  }
  // 2. Index the entries as one segment: title and keywords are the text, the title is boosted
  const index = new HybridIndex<RankableEntry<T>>();
  for (const entry of entries) index.add("entries", { text: `${entry.title} ${entry.keywords ?? ""}`, title: entry.title, meta: entry });
  // 3. Every entry may be a candidate; the pool is the whole list (capped)
  const result = index.search(parsed, { limit: Math.max(1, limit), candidateLimit: Math.min(MAX_CANDIDATES, Math.max(1, entries.length)) });
  return result.hits.map((hit) => ({
    id: hit.meta.id, value: hit.meta.value, score: hit.score, matchedBy: matchedSignals(hit.ranks),
    titleMarks: highlightRanges(hit.meta.title, result.highlight, result.typed),
  }));
}
