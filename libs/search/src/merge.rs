//! Merges the answers of several indexes into one page (`$SRC` `features/search/merge.ts`).

use vd_contracts::SearchResponse;

/// Page size of a merged answer when the caller gives none.
pub const DEFAULT_MERGE_LIMIT: usize = 20;

/// Merges responses to one query into one.
#[must_use]
pub fn merge_search_responses(responses: &[SearchResponse], limit: usize) -> SearchResponse {
    todo!()
}
