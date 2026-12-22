//! Typo and prefix tolerance (`$SRC` `features/search/fuzzy.ts`).

/// Prefixes shorter than this are not expanded.
pub const MIN_PREFIX_LENGTH: usize = 2;

/// Edits allowed for a term.
#[must_use]
pub fn max_edits_for(term: &str) -> usize {
    todo!()
}

/// Optimal-string-alignment distance, or `max + 1` once it must exceed `max`.
#[must_use]
pub fn edit_distance(a: &str, b: &str, max: usize) -> usize {
    todo!()
}
