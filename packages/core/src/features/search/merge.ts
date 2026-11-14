// Merges the answers of several searches into one ranked page. An app that keeps one search index per open document (a VS Code editor
// tab has its own viewer) asks each index and merges here, with the same fusion rule the single index uses, so the result reads like one
// index had answered. Pure and deterministic; additive (ADR 0025, plan `vscode-extension-plan.md` VS3-09).

import { SEARCH_SIGNALS, type SearchHit, type SearchResponse, type SearchSignal } from "../../domain/search.js";
import { DEFAULT_WEIGHTS } from "./hybrid-index.js";
import { compareIds, fuseRanks, matchedSignals, type RankedSignal } from "./fusion.js";

/** The page size of a merged answer when the caller gives none. */
export const DEFAULT_MERGE_LIMIT = 20;

/**
 * One hit's key in the merge: the response it came from plus its own id. Two responses may reuse an id (documents opened with a counter),
 * so the position of the response keeps them apart.
 */
function keyOf(responseIndex: number, hit: SearchHit): string {
  return `${responseIndex}\u0000${hit.id}`;
}

/**
 * Merges responses to one query into one. For each signal the hits of every response are interleaved by the rank each had inside its own
 * response (best first, ties by that response's score and then by id), which gives one ranking per signal across documents; weighted
 * reciprocal rank fusion then orders them as the index does. `total` adds up, coverage is concatenated, and the page is cut to `limit`.
 */
export function mergeSearchResponses(responses: readonly SearchResponse[], limit: number = DEFAULT_MERGE_LIMIT): SearchResponse {
  // 1. All hits by key, remembering which response each came from
  const byKey = new Map<string, SearchHit>();
  const origin = new Map<string, number>();
  responses.forEach((response, index) => {
    for (const hit of response.hits) { const key = keyOf(index, hit); byKey.set(key, hit); origin.set(key, index); }
  });

  // 2. One interleaved ranking per signal: a hit's rank inside its response, then its score, then a stable id order
  const signals: RankedSignal[] = SEARCH_SIGNALS.map((name: SearchSignal) => {
    // Only hits some signal found take part in that signal's ranking
    const ranked = [...byKey.entries()]
      .filter(([, hit]) => hit.ranks[name] !== undefined)
      .sort(([ka, a], [kb, b]) => (a.ranks[name] ?? 0) - (b.ranks[name] ?? 0) || b.score - a.score || compareIds(ka, kb))
      .map(([key]) => key);
    return { name, weight: DEFAULT_WEIGHTS[name], ranked };
  });

  // 3. Fuse across documents, then rebuild each hit with its merged score and ranks
  const fused = fuseRanks(signals);
  const hits: SearchHit[] = [];
  for (const entry of fused.slice(0, Math.max(0, Math.floor(limit)))) {
    const hit = byKey.get(entry.id);
    if (hit) hits.push({ ...hit, score: entry.score, ranks: entry.ranks, matchedBy: matchedSignals(entry.ranks) });
  }

  // 4. The envelope: the first response's normalised query, summed totals, every document's coverage, any cut or ignored part
  const coverage = responses.flatMap((r) => r.coverage);
  const ignored = [...new Set(responses.flatMap((r) => r.ignored))];
  return {
    query: responses[0]?.query ?? "",
    hits,
    total: responses.reduce((sum, r) => sum + r.total, 0),
    offset: 0,
    coverage,
    pending: responses.reduce((sum, r) => sum + r.pending, 0),
    truncatedQuery: responses.some((r) => r.truncatedQuery),
    ignored,
  };
}
