//! Snippets with matched ranges as data, never HTML (`$SRC` `features/search/snippet.ts`).

use crate::tokenizer::tokenize;
use std::collections::HashSet;
use vd_contracts::{Snippet, TextRange};

/// How far before the first match the excerpt starts, so the match has some context.
const LEAD_CHARS: usize = 48;
/// How far a window's start may move forward to reach a word boundary.
const EDGE_SLACK: usize = 12;

/// A UTF-16 offset as an index.
fn index(offset: u32) -> usize {
    usize::try_from(offset).unwrap_or(usize::MAX)
}

/// An index as a UTF-16 offset.
fn offset(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}

/// Default snippet length.
pub const SNIPPET_CHARS: usize = 160;
/// Most ranges one text yields.
pub const MAX_MARKS: usize = 200;

/// Sorts ranges and merges those that overlap or touch.
#[must_use]
pub fn merge_ranges(ranges: &[TextRange]) -> Vec<TextRange> {
    // Sorted by start, a single pass can merge neighbours
    let mut sorted = ranges.to_vec();
    sorted.sort_by_key(|r| (r.start, r.end));
    let mut out: Vec<TextRange> = Vec::new();
    for r in sorted.into_iter().filter(|r| r.end > r.start) {
        match out.last_mut() {
            // Overlapping or touching ranges become one mark
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

/// Ranges of the tokens of `text` whose term is in `terms`; `typed` are the terms the user typed.
#[must_use]
pub fn highlight_ranges(text: &str, terms: &HashSet<String>, typed: &HashSet<String>) -> Vec<TextRange> {
    // Every token whose folded term was asked for is a candidate range in the original text
    let mut matched = tokenize(text);
    matched.retain(|token| terms.contains(&token.term));
    let mut ranges = Vec::new();
    for (i, token) in matched.iter().enumerate() {
        // A near-word compound that contains a shorter matched token is covered by that token's own range
        let covers = !typed.contains(&token.term)
            && matched.iter().enumerate().any(|(j, o)| {
                j != i && o.start >= token.start && o.end <= token.end && o.end - o.start < token.end - token.start
            });
        if covers {
            continue;
        }
        ranges.push(TextRange { start: token.start, end: token.end });
        // A very repetitive passage cannot produce an unbounded number of marks
        if ranges.len() >= MAX_MARKS {
            break;
        }
    }
    merge_ranges(&ranges)
}

/// An excerpt of at most `max_chars` holding as many marks as possible.
#[must_use]
pub fn build_snippet(text: &str, ranges: &[TextRange], max_chars: usize) -> Snippet {
    let marks = merge_ranges(ranges);
    let wide: Vec<u16> = text.encode_utf16().collect();
    // Short text: show it whole
    if wide.len() <= max_chars {
        return Snippet { text: text.to_owned(), marks, cut_before: false, cut_after: false };
    }
    // 1. The window start (a match start minus some lead) whose window covers the most marks
    let mut start = 0usize;
    let mut best: Option<usize> = None;
    for mark in &marks {
        let from = index(mark.start).saturating_sub(LEAD_CHARS);
        let end = from.saturating_add(max_chars);
        let covered = marks.iter().filter(|m| index(m.start) >= from && index(m.end) <= end).count();
        // The first window with the highest count wins, so the earliest dense match is shown
        if best.is_none_or(|b| covered > b) {
            (best, start) = (Some(covered), from);
        }
    }
    // 2. Move the edges to word boundaries when a space is close, so words are not cut in half
    let mut from = start.min(wide.len());
    if from > 0 {
        let space = wide.iter().skip(from).position(|&u| u == 0x20);
        if let Some(ahead) = space.filter(|&ahead| ahead < EDGE_SLACK) {
            from += ahead + 1;
        }
    }
    let mut to = wide.len().min(from.saturating_add(max_chars));
    if to < wide.len() {
        let space = wide.iter().take(to + 1).rposition(|&u| u == 0x20);
        // Only a space in the second half of the window is used: the excerpt stays long enough
        if let Some(space) = space.filter(|&s| 2 * s > 2 * from + max_chars) {
            to = space;
        }
    }
    // 3. Marks are clipped to the window and moved to its own coordinates
    let clipped = marks
        .iter()
        .filter(|m| index(m.end) > from && index(m.start) < to)
        .map(|m| TextRange { start: offset(index(m.start).max(from) - from), end: offset(index(m.end).min(to) - from) })
        .collect();
    let shown = String::from_utf16_lossy(wide.get(from..to).unwrap_or_default());
    Snippet { text: shown, marks: clipped, cut_before: from > 0, cut_after: to < wide.len() }
}
