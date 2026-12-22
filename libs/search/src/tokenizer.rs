//! Identifier-aware tokenizer (`$SRC` `features/search/tokenizer.ts`).

use crate::fold::{fold_text, is_lower, is_number, is_upper, is_word_mark, script_runs, unit_char};

/// A letter, digit, mark or `_`.
fn is_word(c: char) -> bool {
    c == '_' || is_word_mark(c)
}

/// The characters that join two words into one compound (file names, URLs, keys).
fn is_joiner(c: char) -> bool {
    matches!(c, '-' | '.' | '@' | '/' | ':' | '\'' | '’')
}

/// Byte ranges of the words: word characters, optionally joined by one joiner between them.
fn words(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut chars = text.char_indices().peekable();
    // A word starts at a word character; anything before it is skipped
    while let Some((start, first)) = chars.next() {
        if !is_word(first) {
            continue;
        }
        let mut end = start + first.len_utf8();
        while let Some(&(at, c)) = chars.peek() {
            // A joiner belongs to the word only when a word character follows it at once
            let joins =
                is_joiner(c) && text.get(at + c.len_utf8()..).and_then(|r| r.chars().next()).is_some_and(is_word);
            if !is_word(c) && !joins {
                break;
            }
            end = at + c.len_utf8();
            chars.next();
        }
        // A byte range, always on character boundaries
        out.push((start, end));
    }
    out
}

/// Length in UTF-16 units, as a `$SRC` offset.
fn units(text: &str) -> u32 {
    u32::try_from(text.encode_utf16().count()).unwrap_or(u32::MAX)
}

/// CJK runs have no spaces: every character is a term, and so is every neighbouring pair.
fn push_cjk(run: &str, base: u32, out: &mut Vec<Token>) {
    let mut offset = base;
    let mut chars = run.chars().peekable();
    while let Some(c) = chars.next() {
        let width = c.len_utf16() as u32;
        let one = c.to_string();
        // Unigram: one character
        out.push(Token { term: fold_text(&one), start: offset, end: offset.saturating_add(width) });
        // Bigram: this character and the next one
        if let Some(&next) = chars.peek() {
            let end = offset.saturating_add(width + next.len_utf16() as u32);
            out.push(Token { term: fold_text(&format!("{one}{next}")), start: offset, end });
        }
        offset = offset.saturating_add(width);
    }
}

/// True when a new camelCase word begins at unit `i`: "retryPolicy" at "P", "HTTPServer" at "S".
fn is_camel_boundary(piece: &[u16], i: usize) -> bool {
    let at = |p: Option<usize>| p.and_then(|p| piece.get(p)).and_then(|&u| unit_char(u));
    let (prev, cur, next) = (at(i.checked_sub(1)), at(Some(i)), at(Some(i + 1)));
    if !cur.is_some_and(is_upper) {
        return false;
    }
    // lower or digit followed by upper, or an acronym followed by a word
    prev.is_some_and(|p| is_lower(p) || is_number(p)) || (prev.is_some_and(is_upper) && next.is_some_and(is_lower))
}

/// Unit ranges of the parts of a compound: pieces between joiners, cut again where camelCase changes case.
fn part_ranges(piece: &[u16]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start: Option<usize> = None;
    for i in 0..=piece.len() {
        let ch = piece.get(i).map(|&u| unit_char(u));
        let joiner = ch.flatten().is_some_and(|c| c == '_' || is_joiner(c));
        // A part ends at the end of the piece, at a joiner, or where the case changes
        let boundary = ch.is_none() || joiner || (start.is_some() && is_camel_boundary(piece, i));
        if let Some(from) = start.filter(|_| boundary) {
            ranges.push((from, i));
            start = None;
        }
        // A new part starts at the first character that is not a joiner
        if ch.is_some() && !joiner && start.is_none() {
            start = Some(i);
        }
    }
    ranges
}

/// A Latin-like run: the whole compound first, then its parts, except for hex runs.
fn push_latin(piece: &str, base: u32, out: &mut Vec<Token>) {
    let whole = fold_text(piece);
    // The compound is always a term: "gx-1234" and "report_v2.xlsx" are searchable as typed
    out.push(Token { term: whole.clone(), start: base, end: base.saturating_add(units(piece)) });
    // A hexadecimal run of 7 to 64 digits (a hash) is never cut at its digit/letter changes
    if (7..=64).contains(&piece.len()) && piece.bytes().all(|b| b.is_ascii_hexdigit()) {
        return;
    }
    let wide: Vec<u16> = piece.encode_utf16().collect();
    let ranges = part_ranges(&wide);
    // One part means the compound is the part
    if ranges.len() < 2 {
        return;
    }
    for (from, to) in ranges {
        let part = String::from_utf16_lossy(wide.get(from..to).unwrap_or_default());
        // A lone letter ("e" of "e.g") is noise; a lone digit is a number and stays
        if to - from < 2 && !part.chars().any(is_number) {
            continue;
        }
        let term = fold_text(&part);
        if term != whole {
            out.push(Token { term, start: base.saturating_add(from as u32), end: base.saturating_add(to as u32) });
        }
    }
}

/// Version of the tokenizer rules.
pub const TOKENIZER_VERSION: u32 = 1;
/// Most tokens one call returns (checked between words).
pub const MAX_TOKENS: usize = 100_000;

/// One term with the UTF-16 range it came from in the original text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub term: String,
    pub start: u32,
    pub end: u32,
}

/// Splits `text` into folded terms with their offsets.
#[must_use]
pub fn tokenize(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    // The UTF-16 offset of `seen` bytes, carried forward so the text is counted once
    let (mut seen, mut offset) = (0usize, 0u32);
    // 1. Words first: white space and punctuation never join anything but the joiners
    for (start, end) in words(text) {
        if out.len() >= MAX_TOKENS {
            break;
        }
        offset = offset.saturating_add(units(text.get(seen..start).unwrap_or_default()));
        seen = start;
        let word = text.get(start..end).unwrap_or_default();
        // 2. Each word is cut into script runs: CJK and Latin need different treatment
        for (cjk, at, run) in script_runs(word) {
            let base = offset.saturating_add(units(word.get(..at).unwrap_or_default()));
            if cjk {
                push_cjk(run, base, &mut out);
            } else {
                push_latin(run, base, &mut out);
            }
        }
    }
    out
}

/// The folded terms of `text`, in order, with repeats.
#[must_use]
pub fn terms_of(text: &str) -> Vec<String> {
    tokenize(text).into_iter().map(|t| t.term).collect()
}
