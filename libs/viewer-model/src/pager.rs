//! The page box (`$SRC` `viewer-ui/pager.ts`).

use vd_doc_rules::find::is_js_space;

/// More digits than this are no page number.
const MAX_PAGE_DIGITS: usize = 7;

/// "12" (from 1) → an index inside `[0, total)`; `None` for anything else.
#[must_use]
pub fn parse_page_input(text: &str, total: u32) -> Option<u32> {
    todo!()
}

/// The text of the box for an index.
#[must_use]
pub fn page_input_text(index: u32) -> String {
    todo!()
}

/// An index inside `[0, total)`; an empty document stays at 0.
#[must_use]
pub fn clamp_index(index: i64, total: i64) -> i64 {
    todo!()
}
