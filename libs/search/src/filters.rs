//! Does a passage satisfy the query's filters? (`$SRC` `features/search/filters.ts`).

use crate::chunking::CellStart;
use vd_contracts::{ChunkLocation, ChunkPart, DocumentKind, SearchFilters, SearchScope};

/// What a filter looks at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkSubject {
    pub doc_id: String,
    pub doc_name: String,
    pub doc_kind: DocumentKind,
    pub location: ChunkLocation,
    pub sheet_name: Option<String>,
}

/// Everything the index keeps next to a passage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkMeta {
    pub subject: ChunkSubject,
    pub part: ChunkPart,
    pub title: Option<String>,
    pub cells: Option<Vec<CellStart>>,
}

/// The predicate for a scope and the query's filters.
pub fn make_chunk_filter<'a>(
    scope: &'a SearchScope,
    filters: &'a SearchFilters,
) -> impl Fn(&ChunkSubject) -> bool + 'a {
    |_| todo!()
}
