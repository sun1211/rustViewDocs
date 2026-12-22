//! The outline as the list a UI draws (`$SRC` `viewer-ui/outline-rows.ts`). The tree itself (`outline/tree.ts`)
//! lives in `vd-doc-rules`.

use std::collections::HashSet;
use vd_contracts::{OutlineItem, OutlineTarget};
pub use vd_doc_rules::outline::{FlatHeading, build_outline_tree, flatten_outline};

/// Levels deeper than this look like the third.
const MAX_ROW_LEVEL: u32 = 3;
/// Deeper branches are not listed, which also bounds the recursion.
const MAX_ROW_DEPTH: u32 = 8;

/// A visible row of the flattened outline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineRow {
    /// The path of positions, "0.2.1".
    pub key: String,
    pub title: String,
    pub level: u32,
    pub target: OutlineTarget,
    pub expandable: bool,
    pub expanded: bool,
}

/// The rows that are visible given the collapsed keys.
#[must_use]
pub fn flatten_outline_rows(items: &[OutlineItem], collapsed: &HashSet<String>) -> Vec<OutlineRow> {
    let mut rows = Vec::new();
    push_rows(items, collapsed, "", 0, &mut rows);
    rows
}

/// Appends one level and, where open, what is below it.
fn push_rows(items: &[OutlineItem], collapsed: &HashSet<String>, prefix: &str, depth: u32, rows: &mut Vec<OutlineRow>) {
    for (i, item) in items.iter().enumerate() {
        // The key is stable while the outline does not change
        let key = format!("{prefix}{i}");
        let expandable = !item.children.is_empty();
        let expanded = !collapsed.contains(&key);
        let level = MAX_ROW_LEVEL.min(depth.saturating_add(1));
        let title = item.title.clone();
        rows.push(OutlineRow { key: key.clone(), title, level, target: item.target, expandable, expanded });
        // Children of a collapsed heading are not listed
        if expandable && expanded && depth < MAX_ROW_DEPTH {
            push_rows(&item.children, collapsed, &format!("{key}."), depth.saturating_add(1), rows);
        }
    }
}

/// The key of the row holding the current page: the last heading at or before it.
#[must_use]
pub fn active_outline_key(rows: &[OutlineRow], current: u32) -> Option<&str> {
    // Rows are in document order, so the last one not past the page is the section being read
    rows.iter().rev().find(|row| row.target.index <= current).map(|row| row.key.as_str())
}
