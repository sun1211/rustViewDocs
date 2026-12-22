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
    todo!()
}

/// The word `$SRC` searches as the keyword of a kind.
#[must_use]
pub fn kind_id(kind: DocumentKind) -> &'static str {
    todo!()
}

/// A recent file as a rankable entry: the name is the title, the kind a keyword.
pub(crate) fn recent_entry<T>(recent: &RecentFile, value: T) -> RankableEntry<T> {
    todo!()
}

/// The recent files that match `query` (typos and word starts included), best first; a blank query keeps all.
#[must_use]
pub fn filter_recent_files(recents: &[RecentFile], query: &str) -> Vec<RecentFile> {
    todo!()
}
