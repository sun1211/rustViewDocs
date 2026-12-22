//! Filtering an outline by a query (`$SRC` `features/search/outline-filter.ts`).

use crate::rank_entries::{RankEntriesOptions, RankableEntry, rank_entries};
use std::borrow::Cow;
use std::collections::HashSet;
use vd_contracts::OutlineItem;
use vd_doc_rules::find::is_js_space;

/// The path id of the `i`th child under `prefix`: "0.2.1".
fn path_id(prefix: &str, i: usize) -> String {
    if prefix.is_empty() { i.to_string() } else { format!("{prefix}.{i}") }
}

/// Lists the tree depth first, so entries come out in document order.
fn collect(items: &[OutlineItem], prefix: &str, entries: &mut Vec<RankableEntry<()>>) {
    for (i, item) in items.iter().enumerate() {
        // A hostile outline stops here; this also bounds the recursion, one entry per level
        if entries.len() >= MAX_OUTLINE_ENTRIES {
            return;
        }
        // The path id is unique even when two entries share a title
        let id = path_id(prefix, i);
        entries.push(RankableEntry { id: id.clone(), title: item.title.clone(), keywords: None, value: () });
        collect(&item.children, &id, entries);
    }
}

/// Keeps an entry when it matches or one of its descendants does.
fn prune(items: &[OutlineItem], prefix: &str, listed: &HashSet<String>, matched: &HashSet<String>) -> Vec<OutlineItem> {
    let mut kept = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let id = path_id(prefix, i);
        // An entry past the cap was never searched, so neither it nor anything below it can match
        if !listed.contains(&id) {
            continue;
        }
        let children = prune(&item.children, &id, listed, matched);
        // An ancestor of a match stays so the user sees where the match sits
        if matched.contains(&id) || !children.is_empty() {
            kept.push(OutlineItem { title: item.title.clone(), level: item.level, target: item.target, children });
        }
    }
    kept
}

/// Most outline entries considered.
pub const MAX_OUTLINE_ENTRIES: usize = 5000;

/// The outline reduced to matching entries and their ancestors; a blank query returns it unchanged.
#[must_use]
pub fn filter_outline<'a>(items: &'a [OutlineItem], query: &str) -> Cow<'a, [OutlineItem]> {
    if query.trim_matches(is_js_space).is_empty() {
        return Cow::Borrowed(items);
    }
    // 1. Flatten with a path id, so a match can be found again
    let mut entries = Vec::new();
    collect(items, "", &mut entries);
    // 2. The engine decides which entries match; its order is dropped, the outline keeps its own
    let matched: HashSet<String> =
        rank_entries(query, &entries, RankEntriesOptions::default()).into_iter().map(|r| r.id).collect();
    let listed: HashSet<String> = entries.into_iter().map(|e| e.id).collect();
    // 3. Keep the matches and their ancestors
    Cow::Owned(prune(items, "", &listed, &matched))
}
