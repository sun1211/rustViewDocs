//! Recent files: order (`$SRC` `recents/recents.ts`) and filter (`viewer-ui/recents-filter.ts`). Name and opaque
//! id only.

use std::collections::HashMap;
use vd_contracts::{DocumentKind, RecentFile};
use vd_search::{RankEntriesOptions, RankableEntry, rank_entries};

/// Default length of the recent list.
pub const MAX_RECENTS: usize = 20;

/// Puts `entry` first, removes older entries of the same source and caps the list.
#[must_use]
pub fn add_recent(list: &[RecentFile], entry: RecentFile, max: usize) -> Vec<RecentFile> {
    // Re-opening moves the file to the top instead of duplicating it
    let rest: Vec<RecentFile> = list.iter().filter(|r| r.source_id != entry.source_id).cloned().collect();
    std::iter::once(entry).chain(rest).take(max).collect()
}

/// The word `$SRC` searches as the keyword of a kind.
#[must_use]
pub fn kind_id(kind: DocumentKind) -> &'static str {
    // The `$SRC` kind names
    // They are search keywords, not shown text
    match kind {
        DocumentKind::Word => "word",
        DocumentKind::Sheet => "sheet",
        DocumentKind::Slides => "slides",
        DocumentKind::Pdf => "pdf",
        DocumentKind::Vector => "vector",
        DocumentKind::Design => "design",
    }
}

/// A recent file as a rankable entry: the name is the title, the kind a keyword.
pub(crate) fn recent_entry<T>(recent: &RecentFile, value: T) -> RankableEntry<T> {
    let keywords = recent.kind.map_or("", kind_id).to_owned();
    let id = format!("recent:{}", recent.source_id);
    RankableEntry { id, title: recent.name.clone(), keywords: Some(keywords), value }
}

/// The recent files that match `query` (typos and word starts included), best first; a blank query keeps all.
#[must_use]
pub fn filter_recent_files(recents: &[RecentFile], query: &str) -> Vec<RecentFile> {
    // Nothing typed: the list as it is, newest first
    if query.trim_matches(vd_doc_rules::find::is_js_space).is_empty() {
        return recents.to_vec();
    }
    // Ranking keys on the source id, so two files of one name stay two rows
    let by_id: HashMap<&str, &RecentFile> = recents.iter().map(|r| (r.source_id.as_str(), r)).collect();
    let entries: Vec<_> = recents.iter().map(|r| recent_entry(r, r.source_id.clone())).collect();
    // Entries come back in rank order
    rank_entries(query, &entries, RankEntriesOptions::default())
        .iter()
        .filter_map(|ranked| by_id.get(ranked.value.as_str()).map(|r| (*r).clone()))
        .collect()
}
