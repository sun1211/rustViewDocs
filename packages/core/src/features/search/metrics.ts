// Ranking quality metrics for the labelled query set: Recall@k, reciprocal rank and nDCG@k with binary relevance.
// Reference: gitextension/docs/researchs/hybrid_search.md §8 (evaluation plan: Recall@10, MRR, nDCG@10; hybrid must win or tie).

/** Fraction of the relevant ids found in the first `k` results (1 when nothing is relevant: nothing was missed). */
export function recallAtK(ranked: readonly string[], relevant: ReadonlySet<string>, k: number): number {
  if (relevant.size === 0) return 1;
  let found = 0;
  // Only the first k results count, and each relevant id counts once
  for (const id of new Set(ranked.slice(0, k))) if (relevant.has(id)) found += 1;
  return found / relevant.size;
}

/** 1 / rank of the first relevant result, 0 when none appears. */
export function reciprocalRank(ranked: readonly string[], relevant: ReadonlySet<string>): number {
  const i = ranked.findIndex((id) => relevant.has(id));
  return i < 0 ? 0 : 1 / (i + 1);
}

/** Normalised discounted cumulative gain at `k` with binary relevance (1 when nothing is relevant). */
export function ndcgAtK(ranked: readonly string[], relevant: ReadonlySet<string>, k: number): number {
  if (relevant.size === 0) return 1;
  // DCG: a relevant result at 1-based position p gains 1 / log2(p + 1)
  let dcg = 0;
  ranked.slice(0, k).forEach((id, i) => { if (relevant.has(id)) dcg += 1 / Math.log2(i + 2); });
  // Ideal DCG: every relevant result first
  let ideal = 0;
  for (let i = 0; i < Math.min(k, relevant.size); i++) ideal += 1 / Math.log2(i + 2);
  return dcg / ideal;
}

/** One labelled query: what to ask and which passages are right. */
export interface LabelledQuery {
  readonly query: string;
  readonly relevant: ReadonlySet<string>;
}

/** Mean metrics over a labelled set. */
export interface MetricSummary { readonly recallAt10: number; readonly mrr: number; readonly ndcgAt10: number }

/** Runs `search` for every labelled query and averages the metrics (an empty set scores zero everywhere). */
export function evaluate(set: readonly LabelledQuery[], search: (query: string) => readonly string[]): MetricSummary {
  if (set.length === 0) return { recallAt10: 0, mrr: 0, ndcgAt10: 0 };
  // The three metrics are summed over the queries and divided once at the end
  let recall = 0;
  let mrr = 0;
  let ndcg = 0;
  for (const item of set) {
    // Each labelled query is run exactly as a user would type it
    const ranked = search(item.query);
    recall += recallAtK(ranked, item.relevant, 10);
    mrr += reciprocalRank(ranked, item.relevant);
    ndcg += ndcgAtK(ranked, item.relevant, 10);
  }
  return { recallAt10: recall / set.length, mrr: mrr / set.length, ndcgAt10: ndcg / set.length };
}
