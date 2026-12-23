//! The page box (`$SRC` `viewer-ui/pager.ts`).

use vd_doc_rules::find::is_js_space;

/// More digits than this are no page number.
const MAX_PAGE_DIGITS: usize = 7;

/// "12" (from 1) → an index inside `[0, total)`; `None` for anything else.
#[must_use]
pub fn parse_page_input(text: &str, total: u32) -> Option<u32> {
    // Only plain digits count: "1e3", "-2" and "3.5" are mistakes
    let trimmed = text.trim_matches(is_js_space);
    if trimmed.is_empty() || trimmed.len() > MAX_PAGE_DIGITS || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let page: u32 = trimmed.parse().ok()?;
    if page > total {
        return None;
    }
    // Page 0 does not exist
    page.checked_sub(1)
}

/// The text of the box for an index.
#[must_use]
pub fn page_input_text(index: u32) -> String {
    (u64::from(index) + 1).to_string()
}

/// An index inside `[0, total)`; an empty document stays at 0.
#[must_use]
pub fn clamp_index(index: i64, total: i64) -> i64 {
    index.min(total.saturating_sub(1).max(0)).max(0)
}
