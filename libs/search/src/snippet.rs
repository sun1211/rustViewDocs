//! Snippets with matched ranges as data, never HTML (`$SRC` `features/search/snippet.ts`).

use std::collections::HashSet;
use vd_contracts::{Snippet, TextRange};

/// Default snippet length.
pub const SNIPPET_CHARS: usize = 160;
/// Most ranges one text yields.
pub const MAX_MARKS: usize = 200;

/// Sorts ranges and merges those that overlap or touch.
#[must_use]
pub fn merge_ranges(ranges: &[TextRange]) -> Vec<TextRange> {
    todo!()
}

/// Ranges of the tokens of `text` whose term is in `terms`; `typed` are the terms the user typed.
#[must_use]
pub fn highlight_ranges(text: &str, terms: &HashSet<String>, typed: &HashSet<String>) -> Vec<TextRange> {
    todo!()
}

/// An excerpt of at most `max_chars` holding as many marks as possible.
#[must_use]
pub fn build_snippet(text: &str, ranges: &[TextRange], max_chars: usize) -> Snippet {
    todo!()
}
