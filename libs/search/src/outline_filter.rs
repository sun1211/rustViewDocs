//! Filtering an outline by a query (`$SRC` `features/search/outline-filter.ts`).

use std::borrow::Cow;
use vd_contracts::OutlineItem;

/// Most outline entries considered.
pub const MAX_OUTLINE_ENTRIES: usize = 5000;

/// The outline reduced to matching entries and their ancestors; a blank query returns it unchanged.
#[must_use]
pub fn filter_outline<'a>(items: &'a [OutlineItem], query: &str) -> Cow<'a, [OutlineItem]> {
    todo!()
}
