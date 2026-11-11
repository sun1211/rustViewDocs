// Weighted Reciprocal Rank Fusion over any number of ranked id lists.
// score(id) = sum over signals of weight / (k + rank), rank 1-based. Ranks share one scale by construction, so no score
// normalisation is needed; a chunk found by one signal still scores (union, never intersection); ties break by id.
// Reference: gitextension/docs/researchs/hybrid_search.md §1.3 (RRF, k = 60, Cormack et al. 2009) and §4.6 (fusion core).

import { SEARCH_SIGNALS, type SearchSignal } from "../../domain/search.js";

/** The standard RRF constant: it flattens the gap between the first few ranks. */
export const RRF_K = 60;

/** One retriever's output: ids best first, with the weight of its vote. */
export interface RankedSignal {
  readonly name: SearchSignal;
  readonly weight: number;
  readonly ranked: readonly string[];
}

/** A fused entry with the evidence behind its score. */
export interface FusedEntry {
  readonly id: string;
  readonly score: number;
  /** 1-based rank per signal that listed the id. */
  readonly ranks: Readonly<Partial<Record<SearchSignal, number>>>;
  /** What each signal added to `score`. */
  readonly contributions: Readonly<Partial<Record<SearchSignal, number>>>;
}

/**
 * Orders two ids naturally: digit runs compare as numbers, so "a#2" comes before "a#10" and equal-scoring passages of a
 * document keep their reading order. Deterministic, and total (equal only when the strings are equal).
 */
export function compareIds(a: string, b: string): number {
  if (a === b) return 0;
  const parts = /(\d+)|(\D+)/g;
  const pa = a.match(parts) ?? [];
  const pb = b.match(parts) ?? [];
  for (let i = 0; i < Math.min(pa.length, pb.length); i++) {
    const x = pa[i] ?? "";
    const y = pb[i] ?? "";
    if (x === y) continue;
    if (/^\d/.test(x) && /^\d/.test(y)) {
      // Digit runs: compare without leading zeros, longer is bigger, then digit by digit (no Number(), so no precision loss)
      const nx = x.replace(/^0+/, "");
      const ny = y.replace(/^0+/, "");
      if (nx.length !== ny.length) return nx.length - ny.length;
      if (nx !== ny) return nx < ny ? -1 : 1;
      // Same value with different leading zeros: the shorter spelling first
      if (x.length !== y.length) return x.length - y.length;
      continue;
    }
    return x < y ? -1 : 1;
  }
  // One is a prefix of the other in parts: the shorter first
  return pa.length - pb.length || (a < b ? -1 : 1);
}

/** Fuses ranked lists; the result is every id any signal listed, best first (the caller slices the page). */
export function fuseRanks(signals: readonly RankedSignal[], k: number = RRF_K): FusedEntry[] {
  const acc = new Map<string, { score: number; ranks: Partial<Record<SearchSignal, number>>; contributions: Partial<Record<SearchSignal, number>> }>();
  for (const signal of signals) {
    // A signal with no weight casts no vote
    if (!(signal.weight > 0)) continue;
    signal.ranked.forEach((id, i) => {
      const entry = acc.get(id) ?? { score: 0, ranks: {}, contributions: {} };
      // Rank is 1-based: the best item of a list contributes weight / (k + 1)
      const rank = i + 1;
      const vote = signal.weight / (k + rank);
      entry.score += vote;
      // A repeated id inside one list keeps its best (first) rank
      if (entry.ranks[signal.name] === undefined) {
        entry.ranks[signal.name] = rank;
        entry.contributions[signal.name] = vote;
      }
      acc.set(id, entry);
    });
  }
  const fused: FusedEntry[] = [];
  for (const [id, e] of acc) fused.push({ id, score: e.score, ranks: e.ranks, contributions: e.contributions });
  // Highest score first; identical scores order by id so two runs give the same page
  return fused.sort((a, b) => b.score - a.score || compareIds(a.id, b.id));
}

/** The signals present in a `ranks` record, in the fixed `SEARCH_SIGNALS` order (a stable badge order for the UI). */
export function matchedSignals(ranks: Readonly<Partial<Record<SearchSignal, number>>>): SearchSignal[] {
  return SEARCH_SIGNALS.filter((s) => ranks[s] !== undefined);
}
