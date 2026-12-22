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
    todo!()
}

/// 1 / rank of the first relevant result, 0 when none appears.
#[must_use]
pub fn reciprocal_rank<S: AsRef<str>>(ranked: &[S], relevant: &HashSet<String>) -> f64 {
    todo!()
}

/// Normalised discounted cumulative gain at `k`.
#[must_use]
pub fn ndcg_at_k<S: AsRef<str>>(ranked: &[S], relevant: &HashSet<String>, k: usize) -> f64 {
    todo!()
}

/// Runs `search` for every labelled query and averages the metrics.
pub fn evaluate(set: &[LabelledQuery], search: impl FnMut(&str) -> Vec<String>) -> MetricSummary {
    todo!()
}
