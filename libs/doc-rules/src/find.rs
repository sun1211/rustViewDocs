//! Query handling shared by engines and the app (`$SRC` `features/search/query.ts`). Offsets count UTF-16 units.

use vd_contracts::FindOptions;

/// Longest query accepted, in UTF-16 units; longer input is cut.
pub const MAX_QUERY_LENGTH: usize = 256;

/// `\s` of JavaScript: Unicode white space without U+0085, plus U+FEFF.
#[must_use]
pub fn is_js_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

/// Collapses white space, trims and caps the length.
#[must_use]
pub fn normalize_query(query: &str) -> String {
    let words: Vec<&str> = query.split(is_js_space).filter(|w| !w.is_empty()).collect();
    let units: Vec<u16> = words.join(" ").encode_utf16().take(MAX_QUERY_LENGTH).collect();
    // A cut through a surrogate pair leaves U+FFFD, which a Rust string can hold
    String::from_utf16_lossy(&units)
}

/// A letter, a number or `_`. Half a surrogate pair is none of them, as in `$SRC`.
fn is_word(unit: Option<u16>) -> bool {
    // A surrogate unit is not a character and so not a letter
    let Some(c) = unit.and_then(|u| char::from_u32(u32::from(u))) else { return false };
    let code = u32::from(c);
    // The ranges are sorted: find the last one that starts at or before the character
    let at = crate::unicode::LETTERS_AND_NUMBERS.partition_point(|&(first, _)| first <= code);
    let inside = at
        .checked_sub(1)
        .and_then(|i| crate::unicode::LETTERS_AND_NUMBERS.get(i))
        .is_some_and(|&(_, last)| code <= last);
    inside || c == '_'
}

/// Start offsets of the non-overlapping matches of `query` in `text`.
#[must_use]
pub fn find_in_text(text: &str, query: &str, options: &FindOptions) -> Vec<usize> {
    let query = normalize_query(query);
    // An empty query matches nothing, not everything
    if query.is_empty() {
        return Vec::new();
    }
    // Without matchCase both sides are lowercased once
    let fold = |s: &str| if options.match_case { s.to_owned() } else { s.to_lowercase() };
    let hay: Vec<u16> = fold(text).encode_utf16().collect();
    let needle: Vec<u16> = fold(&query).encode_utf16().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while let Some(found) = hay.get(i..).and_then(|rest| rest.windows(needle.len()).position(|w| w == needle)) {
        let start = i.saturating_add(found);
        let end = start.saturating_add(needle.len());
        i = end;
        // Whole-word mode rejects a match that touches a letter or digit on either side
        let before = start.checked_sub(1).and_then(|p| hay.get(p)).copied();
        if options.whole_word && (is_word(before) || is_word(hay.get(end).copied())) {
            continue;
        }
        out.push(start);
        // Stop at the caller's cap
        if options.max_results.is_some_and(|max| out.len() >= max as usize) {
            break;
        }
    }
    out
}
