//! Text folding for search: case, accents and compatibility forms (`$SRC` `features/search/fold.ts`).

/// True when `c` is Han, Hiragana, Katakana or Hangul (by Script_Extensions).
#[must_use]
pub fn is_cjk_char(c: char) -> bool {
    todo!()
}

/// Folds text for matching: accents stripped and lowercased outside CJK, compatibility-composed inside it.
#[must_use]
pub fn fold_text(text: &str) -> String {
    todo!()
}

/// A comparison key for phrases: folded, every run of other characters collapsed to one space.
#[must_use]
pub fn phrase_text(text: &str) -> String {
    todo!()
}

/// Whole-word occurrences of `phrase` in `haystack` (both `phrase_text` keys).
#[must_use]
pub fn count_phrase(haystack: &str, phrase: &str) -> usize {
    todo!()
}
