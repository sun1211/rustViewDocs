//! Ranking the app's own lists with the document search engine (`$SRC` `features/search/rank-entries.ts`).

use vd_contracts::{SearchSignal, TextRange};

/// Something to rank.
#[derive(Clone, Debug)]
pub struct RankableEntry<T> {
    pub id: String,
    pub title: String,
    pub keywords: Option<String>,
    pub value: T,
}

/// A ranked entry with the ranges of its title to emphasise.
#[derive(Clone, Debug, PartialEq)]
pub struct RankedEntry<T> {
    pub id: String,
    pub value: T,
    pub score: f64,
    pub matched_by: Vec<SearchSignal>,
    pub title_marks: Vec<TextRange>,
}

/// Options of `rank_entries`.
#[derive(Clone, Copy, Debug)]
pub struct RankEntriesOptions {
    /// Most entries returned (default all).
    pub limit: Option<usize>,
    /// Treat the last word as still being typed (default true).
    pub prefix: bool,
}

impl Default for RankEntriesOptions {
    fn default() -> Self {
        todo!()
    }
}

/// Ranks entries for a query; a blank query keeps the given order.
#[must_use]
pub fn rank_entries<T: Clone>(
    query: &str,
    entries: &[RankableEntry<T>],
    options: RankEntriesOptions,
) -> Vec<RankedEntry<T>> {
    todo!()
}
