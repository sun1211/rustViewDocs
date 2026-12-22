//! Text folding for search: case, accents and compatibility forms (`$SRC` `features/search/fold.ts`).

use crate::unicode::{CJK, COMPOSITIONS, DECOMPOSITIONS, LETTERS, LOWERCASE, MARKS, NUMBERS, UPPERCASE};

/// Binary search of a sorted range table.
fn in_table(table: &[(u32, u32)], c: char) -> bool {
    let code = u32::from(c);
    // The last range that starts at or before the character is the only one that can hold it
    let at = table.partition_point(|&(first, _)| first <= code);
    at.checked_sub(1).and_then(|i| table.get(i)).is_some_and(|&(_, last)| code <= last)
}

/// `\p{L}`
pub(crate) fn is_letter(c: char) -> bool {
    in_table(LETTERS, c)
}

/// `\p{N}`
pub(crate) fn is_number(c: char) -> bool {
    in_table(NUMBERS, c)
}

/// `\p{M}`
pub(crate) fn is_mark(c: char) -> bool {
    in_table(MARKS, c)
}

/// `\p{Ll}`
pub(crate) fn is_lower(c: char) -> bool {
    in_table(LOWERCASE, c)
}

/// `\p{Lu}`
pub(crate) fn is_upper(c: char) -> bool {
    in_table(UPPERCASE, c)
}

/// `[\p{L}\p{N}\p{M}]`: what continues a word.
pub(crate) fn is_word_mark(c: char) -> bool {
    is_letter(c) || is_number(c) || is_mark(c)
}

/// The character a UTF-16 unit stands for on its own; half a surrogate pair is none (as `charAt` in `$SRC`).
pub(crate) fn unit_char(unit: u16) -> Option<char> {
    char::from_u32(u32::from(unit))
}

/// Cuts `text` into runs that are all CJK (`true`) or all not (`false`), with each run's byte offset.
pub(crate) fn script_runs(text: &str) -> Vec<(bool, usize, &str)> {
    let mut runs = Vec::new();
    let mut start = 0usize;
    let mut current: Option<bool> = None;
    for (at, c) in text.char_indices() {
        let cjk = is_cjk_char(c);
        // A change of class closes the run before this character
        if let Some(was) = current.filter(|&was| was != cjk) {
            runs.push((was, start, text.get(start..at).unwrap_or_default()));
            start = at;
        }
        current = Some(cjk);
    }
    // The last run is still open
    if let Some(was) = current {
        runs.push((was, start, text.get(start..).unwrap_or_default()));
    }
    runs
}

/// Appends the full compatibility decomposition of one character.
fn decompose(c: char, out: &mut Vec<char>) {
    let code = u32::from(c);
    // Hangul syllables decompose by arithmetic (Unicode 3.12): 19 leads, 21 vowels, 28 tails
    if (0xAC00..=0xD7A3).contains(&code) {
        let s = code - 0xAC00;
        let tail = s % 28;
        out.extend(char::from_u32(0x1100 + s / 588));
        out.extend(char::from_u32(0x1161 + (s % 588) / 28));
        out.extend((tail > 0).then(|| char::from_u32(0x11A7 + tail)).flatten());
        return;
    }
    // Every other decomposition is listed; a character without one stands for itself
    match DECOMPOSITIONS.binary_search_by_key(&code, |&(from, _)| from) {
        Ok(at) => out.extend(DECOMPOSITIONS.get(at).map_or("", |&(_, to)| to).chars()),
        Err(_) => out.push(c),
    }
}

/// Canonical combining class of the marks a CJK run can hold (UnicodeData); 0 for everything else.
fn combining_class(c: char) -> u8 {
    match u32::from(c) {
        // Kana voiced marks first, then the Vietnamese reading marks of Han text
        0x3099 | 0x309A => 8,
        0x16FF0 | 0x16FF1 => 6,
        // Ideographic and Hangul tone marks, then dot below and overline
        0x302A => 218,
        0x302B => 228,
        0x302C => 232,
        0x302D => 222,
        0x302E | 0x302F => 224,
        0x0323 => 220,
        0x0305 => 230,
        _ => 0,
    }
}

/// The primary composite of two characters, when there is one.
fn compose(first: char, second: char) -> Option<char> {
    let (a, b) = (u32::from(first), u32::from(second));
    // Hangul: lead + vowel gives a syllable, and a syllable without a tail takes one
    if (0x1100..=0x1112).contains(&a) && (0x1161..=0x1175).contains(&b) {
        return char::from_u32(0xAC00 + ((a - 0x1100) * 21 + (b - 0x1161)) * 28);
    }
    if (0xAC00..=0xD7A3).contains(&a) && (a - 0xAC00) % 28 == 0 && (0x11A8..=0x11C2).contains(&b) {
        return char::from_u32(a + (b - 0x11A7));
    }
    // The other pairs a CJK run can hold are listed (voiced kana and the like)
    let at = COMPOSITIONS.binary_search_by_key(&(a, b), |&(x, y, _)| (x, y)).ok()?;
    COMPOSITIONS.get(at).and_then(|&(_, _, c)| char::from_u32(c))
}

/// NFKD (marks in the order they were written: the caller drops them).
fn decompose_all(text: &str) -> Vec<char> {
    let mut out = Vec::with_capacity(text.len());
    text.chars().for_each(|c| decompose(c, &mut out));
    out
}

/// NFKC of a CJK run: decompose, order the marks, compose.
fn nfkc(text: &str) -> String {
    let mut chars = decompose_all(text);
    // Canonical ordering: each stretch of marks sorts by combining class, keeping equal classes in place
    for marks in chars.split_mut(|&c| combining_class(c) == 0) {
        marks.sort_by_key(|&c| combining_class(c));
    }
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    let mut starter: Option<usize> = None;
    let mut last_class = 0u8;
    for c in chars {
        let class = combining_class(c);
        // A character composes with the last starter unless a mark of the same or a higher class is between
        let open = starter.filter(|&s| out.len() == s + 1 || last_class < class);
        if let Some(slot) = open.and_then(|s| out.get_mut(s))
            && let Some(joined) = compose(*slot, c)
        {
            *slot = joined;
            continue;
        }
        // A starter (class 0) becomes the next one to compose with
        if class == 0 {
            starter = Some(out.len());
        }
        last_class = class;
        out.push(c);
    }
    out.into_iter().collect()
}

/// Folds a non-CJK run: lowercase, decompose, drop marks, spell out the letters that do not decompose.
fn fold_latin_run(run: &str, out: &mut String) {
    // Lowercase first so "İ" and "Σ" fold the same way in a query and in a document
    for c in decompose_all(&run.to_lowercase()).into_iter().filter(|&c| !is_mark(c)) {
        match c {
            // These letters have no decomposition, so dropping marks alone would not reach plain letters
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'ø' => out.push('o'),
            'đ' | 'ð' => out.push('d'),
            'þ' => out.push_str("th"),
            'ł' => out.push('l'),
            'ı' => out.push('i'),
            other => out.push(other),
        }
    }
}

/// True when `c` is Han, Hiragana, Katakana or Hangul (by Script_Extensions).
#[must_use]
pub fn is_cjk_char(c: char) -> bool {
    in_table(CJK, c)
}

/// Folds text for matching: accents stripped and lowercased outside CJK, compatibility-composed inside it.
#[must_use]
pub fn fold_text(text: &str) -> String {
    // Fast path: pure ASCII needs only lowercasing
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    let mut out = String::with_capacity(text.len());
    // Each script run is normalised on its own: stripping marks must never damage Hangul or kana
    for (cjk, _, run) in script_runs(text) {
        if cjk {
            out.push_str(&nfkc(run));
        } else {
            fold_latin_run(run, &mut out);
        }
    }
    out
}

/// A comparison key for phrases: folded, every run of other characters collapsed to one space.
#[must_use]
pub fn phrase_text(text: &str) -> String {
    // Every run of other characters becomes one space, and none stays at either end
    let folded = fold_text(text);
    let words: Vec<&str> = folded.split(|c: char| !is_word_mark(c)).filter(|w| !w.is_empty()).collect();
    words.join(" ")
}

/// Whole-word occurrences of `phrase` in `haystack` (both `phrase_text` keys).
#[must_use]
pub fn count_phrase(haystack: &str, phrase: &str) -> usize {
    let hay: Vec<u16> = haystack.encode_utf16().collect();
    let needle: Vec<u16> = phrase.encode_utf16().collect();
    // An empty phrase matches nothing (it would match everywhere)
    let (Some(&head), Some(&tail)) = (needle.first(), needle.last()) else { return 0 };
    // CJK is written without spaces, so which edges of the phrase are CJK decides the rule
    let is_cjk = |u: u16| unit_char(u).is_some_and(is_cjk_char);
    let is_word = |u: Option<&u16>| u.and_then(|&u| unit_char(u)).is_some_and(is_word_mark);
    let (starts_cjk, ends_cjk) = (is_cjk(head), is_cjk(tail));
    let mut count = 0;
    let mut i = 0usize;
    while let Some(found) = hay.get(i..).and_then(|rest| rest.windows(needle.len()).position(|w| w == needle)) {
        let start = i + found;
        i = start + needle.len();
        // Whole-word rule: the characters around the match must not continue a word (unless the edge is CJK)
        let left_ok = starts_cjk || !is_word(start.checked_sub(1).and_then(|p| hay.get(p)));
        if left_ok && (ends_cjk || !is_word(hay.get(i))) {
            count += 1;
        }
    }
    count
}
