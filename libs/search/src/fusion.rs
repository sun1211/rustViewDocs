//! Weighted Reciprocal Rank Fusion (`$SRC` `features/search/fusion.ts`).

use std::cmp::Ordering;
use std::collections::BTreeMap;
use vd_contracts::SearchSignal;

/// The standard RRF constant.
pub const RRF_K: f64 = 60.0;
/// The signals in their fixed order (`SEARCH_SIGNALS`).
pub const SEARCH_SIGNALS: [SearchSignal; 3] = [SearchSignal::Exact, SearchSignal::Lexical, SearchSignal::Approximate];

/// One retriever's output: ids best first, with the weight of its vote.
#[derive(Clone, Debug, PartialEq)]
pub struct RankedSignal {
    pub name: SearchSignal,
    pub weight: f64,
    pub ranked: Vec<String>,
}

/// A fused entry with the evidence behind its score.
#[derive(Clone, Debug, PartialEq)]
pub struct FusedEntry {
    pub id: String,
    pub score: f64,
    pub ranks: BTreeMap<SearchSignal, u32>,
    pub contributions: BTreeMap<SearchSignal, f64>,
}

/// Natural order of two ids: digit runs compare as numbers.
#[must_use]
pub fn compare_ids(a: &str, b: &str) -> Ordering {
    todo!()
}

/// Fuses ranked lists, best first.
#[must_use]
pub fn fuse_ranks(signals: &[RankedSignal], k: f64) -> Vec<FusedEntry> {
    todo!()
}

/// The signals present in `ranks`, in `SEARCH_SIGNALS` order.
#[must_use]
pub fn matched_signals(ranks: &BTreeMap<SearchSignal, u32>) -> Vec<SearchSignal> {
    todo!()
}
