//! Query syntax: free words, quoted phrases, `-exclusions`, `key:value` filters
//! (`$SRC` `features/search/query-parser.ts`).

use vd_contracts::SearchFilters;

/// Most distinct terms a query contributes.
pub const MAX_QUERY_TERMS: usize = 48;
/// Most quoted phrases kept.
pub const MAX_PHRASES: usize = 8;
/// Most exclusions kept.
pub const MAX_EXCLUSIONS: usize = 16;
/// Most values kept per filter key.
pub const MAX_FILTER_VALUES: usize = 8;

/// A phrase compared as folded words, with the terms a chunk must contain to possibly hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhraseQuery {
    pub key: String,
    pub terms: Vec<String>,
}

/// A query split into what each signal needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedQuery {
    pub raw: String,
    pub terms: Vec<String>,
    pub phrases: Vec<PhraseQuery>,
    pub free_phrase: Option<PhraseQuery>,
    pub prefix_terms: Vec<String>,
    pub excludes: Vec<PhraseQuery>,
    pub filters: SearchFilters,
    pub has_positive: bool,
    pub ignored: Vec<String>,
    pub truncated: bool,
}

/// Parses a query; what cannot be understood is listed in `ignored`.
#[must_use]
pub fn parse_search_query(input: &str) -> ParsedQuery {
    todo!()
}
