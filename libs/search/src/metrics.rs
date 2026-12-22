//! Ranking quality metrics (`$SRC` `features/search/metrics.ts`).

use std::collections::HashSet;

/// One labelled query.
#[derive(Clone, Debug)]
pub struct LabelledQuery {
    pub query: String,
    pub relevant: HashSet<String>,
}

/// Mean metrics over a labelled set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MetricSummary {
    pub recall_at_10: f64,
    pub mrr: f64,
    pub ndcg_at_10: f64,
}

/// Fraction of the relevant ids found in the first `k` results.
#[must_use]
pub fn recall_at_k<S: AsRef<str>>(ranked: &[S], relevant: &HashSet<String>, k: usize) -> f64 {
    // Nothing relevant means nothing was missed
    if relevant.is_empty() {
        return 1.0;
    }
    // Only the first k results count, and each relevant id counts once
    let top: HashSet<&str> = ranked.iter().take(k).map(AsRef::as_ref).collect();
    let found = top.iter().filter(|id| relevant.contains(**id)).count();
    found as f64 / relevant.len() as f64
}

/// 1 / rank of the first relevant result, 0 when none appears.
#[must_use]
pub fn reciprocal_rank<S: AsRef<str>>(ranked: &[S], relevant: &HashSet<String>) -> f64 {
    ranked.iter().position(|id| relevant.contains(id.as_ref())).map_or(0.0, |i| 1.0 / (i + 1) as f64)
}

/// Normalised discounted cumulative gain at `k`.
#[must_use]
pub fn ndcg_at_k<S: AsRef<str>>(ranked: &[S], relevant: &HashSet<String>, k: usize) -> f64 {
    if relevant.is_empty() {
        return 1.0;
    }
    // A relevant result at 1-based position p gains 1 / log2(p + 1)
    let gain = |i: usize| 1.0 / libm::log2((i + 2) as f64);
    let dcg: f64 = ranked
        .iter()
        .take(k)
        .enumerate()
        .filter(|(_, id)| relevant.contains(id.as_ref()))
        .fold(0.0, |sum, (i, _)| sum + gain(i));
    // Ideal: every relevant result first
    let ideal = (0..k.min(relevant.len())).fold(0.0, |sum, i| sum + gain(i));
    dcg / ideal
}

/// Runs `search` for every labelled query and averages the metrics.
pub fn evaluate(set: &[LabelledQuery], search: impl FnMut(&str) -> Vec<String>) -> MetricSummary {
    let mut summary = MetricSummary { recall_at_10: 0.0, mrr: 0.0, ndcg_at_10: 0.0 };
    // An empty set scores zero everywhere
    if set.is_empty() {
        return summary;
    }
    let mut search = search;
    for item in set {
        // Each labelled query is run exactly as a user would type it
        let ranked = search(&item.query);
        summary.recall_at_10 += recall_at_k(&ranked, &item.relevant, 10);
        summary.mrr += reciprocal_rank(&ranked, &item.relevant);
        summary.ndcg_at_10 += ndcg_at_k(&ranked, &item.relevant, 10);
    }
    // Summed over the queries, divided once at the end
    let n = set.len() as f64;
    MetricSummary { recall_at_10: summary.recall_at_10 / n, mrr: summary.mrr / n, ndcg_at_10: summary.ndcg_at_10 / n }
}
