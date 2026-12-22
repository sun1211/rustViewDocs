//! Automatic hyphenation (`$SRC` `word/hyphenate.ts`): Liang's algorithm over TeX patterns. German, Italian and Polish
//! have their own patterns, every other language uses the English ones.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Word's hyphenation settings: on or off, the zone in points, capitals, and the most hyphens in a row (0 = any).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HyphenSettings {
    pub auto: bool,
    pub zone: f64,
    pub caps: bool,
    pub limit: u32,
}

/// Inter-letter values by letter string, the longest pattern, and exception words with their break points.
struct Patterns {
    values: HashMap<String, Vec<u8>>,
    max_len: usize,
    exceptions: HashMap<String, Vec<usize>>,
}

/// Longest word hyphenated (longer "words" are URLs, hashes and the like).
const MAX_WORD: usize = 64;

/// The body of `\command{…}`; pattern files have no nested braces.
fn block<'a>(text: &'a str, command: &str) -> Option<&'a str> {
    let open = format!("\\{command}{{");
    let rest = text.split_once(&open)?.1;
    Some(rest.split_once('}').map_or(rest, |(body, _)| body))
}

/// Parses `\patterns{…}` and `\hyphenation{…}` blocks, or bare patterns; % starts a comment.
fn parse(source: &str) -> Patterns {
    // Comments run to the end of the line
    let lines = source.lines().map(|l| l.split_once('%').map_or(l, |(kept, _)| kept));
    let text = lines.collect::<Vec<_>>().join("\n");
    let body = block(&text, "patterns").unwrap_or(if text.contains('\\') { "" } else { &text });
    let mut values = HashMap::new();
    let mut max_len = 0;
    for token in body.split_whitespace() {
        // "a1b2c" → letters "abc" with the digit before each letter and after the last
        let (mut letters, mut found) = (String::new(), vec![0u8]);
        let mut count = 0usize;
        for c in token.chars() {
            match c.to_digit(10) {
                Some(digit) => found.iter_mut().last().into_iter().for_each(|v| *v = digit as u8),
                None => {
                    letters.push(c);
                    found.push(0);
                    count = count.saturating_add(1);
                }
            }
        }
        max_len = max_len.max(count);
        // Keyed by the letters alone; the digits are its values
        values.insert(letters, found);
    }
    // Exceptions: words written with their hyphens; the break points are where the hyphens were
    let mut exceptions = HashMap::new();
    for word in block(&text, "hyphenation").unwrap_or("").split_whitespace() {
        let (mut points, mut n) = (Vec::new(), 0usize);
        for c in word.chars() {
            if c == '-' { points.push(n) } else { n = n.saturating_add(1) }
        }
        exceptions.insert(word.replace('-', ""), points);
    }
    Patterns { values, max_len, exceptions }
}

/// The pattern set of a language tag and the shortest fragments before and after a hyphen.
fn patterns_for(language: Option<&str>) -> (&'static str, &'static str, usize, usize) {
    // The tag is compared by its first letters, any region
    let l = language.unwrap_or("en").to_lowercase();
    // TeX's left and right minimums per language; everything without its own set uses English
    if l.starts_with("de") {
        ("de", include_str!("../../patterns/de.pat"), 2, 2)
    } else if l.starts_with("it") {
        ("it", include_str!("../../patterns/it.pat"), 2, 2)
    } else if l.starts_with("pl") {
        ("pl", include_str!("../../patterns/pl.pat"), 2, 2)
    } else {
        ("en", include_str!("../../patterns/en-us.pat"), 2, 3)
    }
}

/// Finds the break points of words; pattern sets are parsed on first use and kept.
#[derive(Default)]
pub struct Hyphenator {
    sets: Mutex<HashMap<&'static str, Arc<Patterns>>>,
}

/// What may be part of the word proper, inside surrounding punctuation.
fn is_word_letter(c: char) -> bool {
    c.is_alphabetic() || c == '\'' || c == '’'
}

impl Hyphenator {
    /// Byte offsets in `word` where a hyphen may go (a break before that character). Surrounding punctuation is kept
    /// out of the analysis; words of fewer than five letters are never broken.
    #[must_use]
    pub fn points(&self, word: &str, language: Option<&str>) -> Vec<usize> {
        // "(information)," → "information"; a letter outside the core means this is not one word
        let core = word.trim_start_matches(|c| !is_word_letter(c));
        let lead = word.len().saturating_sub(core.len());
        let core = core.trim_end_matches(|c| !is_word_letter(c));
        let plain = core.chars().all(is_word_letter);
        if !plain || core.chars().count() < 5 || word.encode_utf16().count() > MAX_WORD {
            return Vec::new();
        }
        let chars: Vec<char> = core.chars().collect();
        let (key, source, left, right) = patterns_for(language);
        let set = {
            let mut sets = self.sets.lock().unwrap_or_else(PoisonError::into_inner);
            sets.entry(key).or_insert_with(|| Arc::new(parse(source))).clone()
        };
        let lower = core.to_lowercase();
        // Exception words give their points directly
        let found = set.exceptions.get(&lower).cloned().unwrap_or_else(|| liang(&set, &lower));
        // The language's shortest fragments, then offsets into the original word
        let offset = |n: usize| lead.saturating_add(chars.iter().take(n).map(|c| c.len_utf8()).sum::<usize>());
        let kept = found.into_iter().filter(|&i| i >= left && chars.len().saturating_sub(i) >= right);
        kept.map(offset).collect()
    }
}

/// Every substring of ".word." that is a pattern raises the values between its letters; odd values break.
fn liang(set: &Patterns, core: &str) -> Vec<usize> {
    let dotted: Vec<char> = std::iter::once('.').chain(core.chars()).chain(std::iter::once('.')).collect();
    let mut values = vec![0u8; dotted.len().saturating_add(1)];
    for i in 0..dotted.len() {
        let mut key = String::new();
        // Substrings no longer than the longest pattern
        for &c in dotted.iter().skip(i).take(set.max_len) {
            key.push(c);
            let Some(found) = set.values.get(&key) else { continue };
            for (slot, &v) in values.iter_mut().skip(i).zip(found) {
                *slot = (*slot).max(v);
            }
        }
    }
    // values[i + 1] is the value before the i-th letter (the leading dot shifts everything by one)
    let letters = dotted.len().saturating_sub(2);
    (1..letters).filter(|&i| values.get(i.saturating_add(1)).is_some_and(|v| v % 2 == 1)).collect()
}
