//! Does a passage satisfy the query's filters? (`$SRC` `features/search/filters.ts`).

use crate::chunking::CellStart;
use crate::fold::fold_text;
use std::cell::RefCell;
use std::collections::HashMap;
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
    // Names in the query are already folded by the parser; each document name is folded once per call
    let folded: RefCell<HashMap<String, String>> = RefCell::default();
    move |subject| {
        // 1. Scope: one document or all of them
        if matches!(scope, SearchScope::Document { doc_id } if *doc_id != subject.doc_id) {
            return false;
        }
        // 2. Document name and kind (alternatives within a key, all keys must hold)
        if !filters.docs.is_empty() {
            let mut names = folded.borrow_mut();
            let name = names.entry(subject.doc_name.clone()).or_insert_with(|| fold_text(&subject.doc_name));
            if !filters.docs.iter().any(|d| name.contains(d.as_str())) {
                return false;
            }
        }
        if !filters.kinds.is_empty() && !filters.kinds.contains(&subject.doc_kind) {
            return false;
        }
        // 3. Page or slide number: only passages that have one can satisfy it
        if let Some(pages) = filters.pages {
            let index = match subject.location {
                ChunkLocation::Page { index } | ChunkLocation::Slide { index } => index,
                ChunkLocation::Cell { .. } => return false,
            };
            let number = index.saturating_add(1);
            if number < pages.from || number > pages.to {
                return false;
            }
        }
        // 4. Sheet name: only cell passages have one
        if !filters.sheets.is_empty() {
            if !matches!(subject.location, ChunkLocation::Cell { .. }) {
                return false;
            }
            let sheet = fold_text(subject.sheet_name.as_deref().unwrap_or_default());
            return filters.sheets.iter().any(|f| sheet.contains(f.as_str()));
        }
        true
    }
}
