//! Merges the answers of several indexes into one page (`$SRC` `features/search/merge.ts`).

use crate::fusion::{RRF_K, RankedSignal, SEARCH_SIGNALS, compare_ids, fuse_ranks, matched_signals};
use crate::hybrid_index::default_weight;
use std::collections::BTreeMap;
use vd_contracts::{SearchHit, SearchResponse};

/// Page size of a merged answer when the caller gives none.
pub const DEFAULT_MERGE_LIMIT: usize = 20;

/// Merges responses to one query into one.
#[must_use]
pub fn merge_search_responses(responses: &[SearchResponse], limit: usize) -> SearchResponse {
    // 1. All hits by key: the response position keeps apart two responses that reuse an id
    let by_key: BTreeMap<String, &SearchHit> = responses
        .iter()
        .enumerate()
        .flat_map(|(i, r)| r.hits.iter().map(move |hit| (format!("{i}\u{0}{}", hit.id), hit)))
        .collect();
    // 2. One interleaved ranking per signal: a hit's rank inside its response, then its score, then a stable id order
    let signals: Vec<RankedSignal> = SEARCH_SIGNALS
        .into_iter()
        .map(|name| {
            let mut found: Vec<(&String, u32, f64)> = by_key
                .iter()
                // Only the hits this signal found take part in its ranking
                .filter_map(|(key, hit)| hit.ranks.get(&name).map(|&rank| (key, rank, hit.score)))
                .collect();
            found.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| b.2.total_cmp(&a.2)).then_with(|| compare_ids(a.0, b.0)));
            let ranked = found.into_iter().map(|(key, _, _)| key.clone()).collect();
            RankedSignal { name, weight: default_weight(name), ranked }
        })
        .collect();
    // 3. Fuse across documents, then rebuild each hit with its merged score and ranks
    let hits = fuse_ranks(&signals, RRF_K)
        .into_iter()
        .take(limit)
        .filter_map(|entry| {
            let hit = *by_key.get(&entry.id)?;
            let matched_by = matched_signals(&entry.ranks);
            Some(SearchHit { score: entry.score, ranks: entry.ranks, matched_by, ..hit.clone() })
        })
        .collect();
    // 4. The envelope: the first query, summed totals, every document's coverage, any cut or ignored part
    let mut ignored: Vec<String> = Vec::new();
    for part in responses.iter().flat_map(|r| &r.ignored) {
        if !ignored.contains(part) {
            ignored.push(part.clone());
        }
    }
    SearchResponse {
        query: responses.first().map(|r| r.query.clone()).unwrap_or_default(),
        hits,
        total: responses.iter().fold(0, |sum, r| sum.saturating_add(r.total)),
        offset: 0,
        coverage: responses.iter().flat_map(|r| r.coverage.iter().cloned()).collect(),
        pending: responses.iter().fold(0, |sum, r| sum.saturating_add(r.pending)),
        truncated_query: responses.iter().any(|r| r.truncated_query),
        ignored,
    }
}
