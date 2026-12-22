//! Ranking the app's own lists with the document search engine (`$SRC` `features/search/rank-entries.ts`).

use crate::fusion::matched_signals;
use crate::hybrid_index::{HybridIndex, HybridSearchOptions, IndexedChunk, MAX_CANDIDATES};
use crate::query_parser::parse_search_query;
use crate::snippet::highlight_ranges;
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
        Self { limit: None, prefix: true }
    }
}

/// Ranks entries for a query; a blank query keeps the given order.
#[must_use]
pub fn rank_entries<T: Clone>(
    query: &str,
    entries: &[RankableEntry<T>],
    options: RankEntriesOptions,
) -> Vec<RankedEntry<T>> {
    let limit = options.limit.unwrap_or(entries.len());
    // A trailing space tells the parser the last word is finished, which switches prefix matching off
    let parsed = parse_search_query(&if options.prefix { query.to_owned() } else { format!("{query} ") });
    // 1. Nothing to match (blank, or only operators): the list as given, in its own order
    if !parsed.has_positive {
        let plain = |e: &RankableEntry<T>| {
            let (id, value) = (e.id.clone(), e.value.clone());
            RankedEntry { id, value, score: 0.0, matched_by: Vec::new(), title_marks: Vec::new() }
        };
        return entries.iter().take(limit).map(plain).collect();
    }
    // 2. Index the entries as one segment: title and keywords are the text, the title is boosted
    let mut index: HybridIndex<usize> = HybridIndex::new();
    for (at, entry) in entries.iter().enumerate() {
        let text = format!("{} {}", entry.title, entry.keywords.as_deref().unwrap_or_default());
        index.add("entries", IndexedChunk { text, title: Some(entry.title.clone()), meta: at });
    }
    // 3. Every entry may be a candidate; the pool is the whole list (capped)
    let search = HybridSearchOptions {
        limit: Some(limit.max(1)),
        candidate_limit: Some(entries.len().clamp(1, MAX_CANDIDATES)),
        ..HybridSearchOptions::default()
    };
    // Neither error can happen here: there is no cancel token and no offset
    let Ok(result) = index.search(&parsed, &search) else { return Vec::new() };
    result
        .hits
        .into_iter()
        .filter_map(|hit| {
            let entry = entries.get(hit.meta)?;
            Some(RankedEntry {
                id: entry.id.clone(),
                value: entry.value.clone(),
                score: hit.score,
                matched_by: matched_signals(&hit.ranks),
                title_marks: highlight_ranges(&entry.title, &result.highlight, &result.typed),
            })
        })
        .collect()
}
