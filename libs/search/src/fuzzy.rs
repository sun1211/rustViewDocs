//! Typo and prefix tolerance (`$SRC` `features/search/fuzzy.ts`).

use crate::fold::{is_cjk_char, is_number};

/// Prefixes shorter than this are not expanded.
pub const MIN_PREFIX_LENGTH: usize = 2;

/// Edits allowed for a term.
#[must_use]
pub fn max_edits_for(term: &str) -> usize {
    // Identifiers must match exactly: "1234" is not a typo of "1235". CJK terms are too short for an edit
    let exact = |c: char| is_number(c) || "-.@/:'_".contains(c) || is_cjk_char(c);
    if term.chars().any(exact) {
        return 0;
    }
    // Lucene's AUTO rule: none up to 3 letters, one up to 6, two beyond
    match term.chars().count() {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    }
}

/// Optimal-string-alignment distance, or `max + 1` once it must exceed `max`.
#[must_use]
pub fn edit_distance(a: &str, b: &str, max: usize) -> usize {
    let a: Vec<u16> = a.encode_utf16().collect();
    let b: Vec<u16> = b.encode_utf16().collect();
    let over = max.saturating_add(1);
    // Strings whose lengths differ by more than `max` cannot be that close
    if a.len().abs_diff(b.len()) > max {
        return over;
    }
    if a == b {
        return 0;
    }
    // Three rolling rows: two back (for swaps), the previous, and the one being filled
    let mut two_back: Vec<usize> = Vec::new();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let at = |row: &[usize], j: usize| row.get(j).copied().unwrap_or(0);
    // `left` is the cell just filled; `row_min` is the lowest cell of this row
    for (i, &x) in a.iter().enumerate() {
        let mut row = vec![i + 1];
        let (mut left, mut row_min) = (i + 1, i + 1);
        for (j, &y) in b.iter().enumerate() {
            let cost = usize::from(x != y);
            let mut best = (at(&prev, j + 1) + 1).min(left + 1).min(at(&prev, j) + cost);
            // Swapping two neighbouring letters ("teh" → "the") costs one edit, not two
            let before = (i.checked_sub(1).and_then(|p| a.get(p)), j.checked_sub(1).and_then(|p| b.get(p)));
            if let (Some(&px), Some(&py)) = before
                && x == py
                && px == y
            {
                best = best.min(at(&two_back, j - 1) + 1);
            }
            row.push(best);
            left = best;
            row_min = row_min.min(best);
        }
        // Every cell of this row already exceeds the bound, so every later row will too
        if row_min > max {
            return over;
        }
        two_back = std::mem::replace(&mut prev, row);
    }
    prev.last().map_or(over, |&d| d.min(over))
}
