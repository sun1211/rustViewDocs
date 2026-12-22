//! Query syntax: free words, quoted phrases, `-exclusions`, `key:value` filters
//! (`$SRC` `features/search/query-parser.ts`).

use crate::fold::{fold_text, phrase_text};
use crate::tokenizer::{terms_of, tokenize};
use vd_contracts::{DocumentKind, PageRange, SearchFilters};
use vd_doc_rules::find::{MAX_QUERY_LENGTH, is_js_space};

/// One lexical item: optional minus, optional `key:`, then a quoted string or a run of other characters.
struct Item<'a> {
    negative: bool,
    key: Option<&'a str>,
    quoted: bool,
    value: &'a str,
    whole: &'a str,
}

/// The value at the start of `text`: quoted (when the quote closes) or everything up to the next space.
/// Returns (quoted, value, bytes used).
fn value_at(text: &str) -> Option<(bool, &str, usize)> {
    // A closed quote wins; an unterminated one is part of an ordinary run
    if let Some((inside, _)) = text.strip_prefix('"').and_then(|rest| rest.split_once('"')) {
        return Some((true, inside, inside.len() + 2));
    }
    let end = text.find(is_js_space).unwrap_or(text.len());
    text.get(..end).filter(|run| !run.is_empty()).map(|run| (false, run, end))
}

/// The item that starts `text` (which does not start with a space), and its length in bytes.
fn item_at(text: &str) -> Option<(Item<'_>, usize)> {
    // Each choice is tried greedily and given up when nothing can follow it, as the `$SRC` pattern backtracks
    for negative in [true, false] {
        let skip = usize::from(negative);
        if negative && !text.starts_with('-') {
            continue;
        }
        // A key is a run of ASCII letters followed at once by a colon
        let rest = text.get(skip..).unwrap_or_default();
        let letters = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_alphabetic()).len();
        let key =
            rest.get(..letters).filter(|k| !k.is_empty() && rest.get(letters..).is_some_and(|r| r.starts_with(':')));
        // Read `key:value` first; without a usable value the whole run is a plain value
        let keyed = key.and_then(|k| value_at(rest.get(k.len() + 1..)?).map(|v| (Some(k), v, k.len() + 1)));
        let found = keyed.or_else(|| value_at(rest).map(|v| (None, v, 0)));
        if let Some((key, (quoted, value, used), prefix)) = found {
            let length = skip + prefix + used;
            return Some((Item { negative, key, quoted, value, whole: text.get(..length)? }, length));
        }
    }
    None
}

/// Every item of the normalised query, left to right.
fn items(raw: &str) -> Vec<Item<'_>> {
    let mut out = Vec::new();
    // `item_at` expects no leading space, so spaces are stripped before every item
    let mut rest = raw.trim_start_matches(is_js_space);
    // Each item uses at least one byte, so the walk ends
    while let Some((item, length)) = item_at(rest) {
        out.push(item);
        rest = rest.get(length..).unwrap_or_default().trim_start_matches(is_js_space);
    }
    out
}

/// Mutable parse state, local to one call.
#[derive(Default)]
struct ParseState {
    terms: Vec<String>,
    phrases: Vec<PhraseQuery>,
    excludes: Vec<PhraseQuery>,
    free_words: Vec<String>,
    docs: Vec<String>,
    kinds: Vec<DocumentKind>,
    sheets: Vec<String>,
    pages: Option<PageRange>,
    ignored: Vec<String>,
    truncated: bool,
}

/// Appends `value` unless it is already there.
fn push_unique(list: &mut Vec<String>, value: String) {
    if !list.contains(&value) {
        list.push(value);
    }
}

/// True for the filter keys the syntax knows (anything else with a colon is ordinary text).
fn is_filter_key(key: &str) -> bool {
    ["in", "kind", "type", "page", "slide", "sheet"].iter().any(|k| key.eq_ignore_ascii_case(k))
}

/// A phrase key with its terms, so a phrase and the text it is compared with are tokenised alike.
fn to_phrase(key: String) -> PhraseQuery {
    let mut terms = Vec::new();
    tokenize(&key).into_iter().for_each(|t| push_unique(&mut terms, t.term));
    PhraseQuery { key, terms }
}

/// The kind a `kind:` value names, aliases included.
fn kind_of(name: &str) -> Option<DocumentKind> {
    // Names arrive folded, so lower-case spellings are enough
    Some(match name {
        "word" | "doc" | "docx" | "document" | "text" => DocumentKind::Word,
        "sheet" | "xlsx" | "excel" | "spreadsheet" | "xls" | "csv" => DocumentKind::Sheet,
        "slides" | "slide" | "pptx" | "deck" | "powerpoint" | "ppt" => DocumentKind::Slides,
        "pdf" => DocumentKind::Pdf,
        "vector" => DocumentKind::Vector,
        "design" | "figma" | "fig" => DocumentKind::Design,
        // An unknown name is not guessed; the caller reports the filter as ignored
        _ => return None,
    })
}

/// "3" or "3-5" as an inclusive 1-based range, or `None` when it is not one.
fn parse_page_range(value: &str) -> Option<PageRange> {
    // One to seven digits, so the numbers stay sane
    let number = |s: &str| {
        let is_number = (1..=7).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
        is_number.then(|| s.parse::<u32>().ok()).flatten()
    };
    let (from, to) = match value.split_once('-') {
        Some((a, b)) => (number(a)?, number(b)?),
        None => (number(value)?, number(value)?),
    };
    // Pages start at 1 and a range runs forward
    (from >= 1 && to >= from).then_some(PageRange { from, to })
}

impl ParseState {
    /// Adds the terms of a text to the BM25 term list, deduplicated and capped.
    fn add_terms(&mut self, text: &str) {
        for token in tokenize(text) {
            // A repeated word adds nothing to the term list
            if self.terms.contains(&token.term) {
                continue;
            }
            // Past the cap the rest of the query is dropped and the caller is told
            if self.terms.len() >= MAX_QUERY_TERMS {
                self.truncated = true;
                return;
            }
            self.terms.push(token.term);
        }
    }

    /// Adds an exclusion unless the list is full.
    fn add_exclude(&mut self, key: String) {
        // A hostile query cannot grow the list; the caller is told the query was cut
        if self.excludes.len() >= MAX_EXCLUSIONS {
            self.truncated = true;
        } else {
            self.excludes.push(to_phrase(key));
        }
    }

    /// A free word or an excluded word. Returns the word when it was kept as a positive free word.
    fn add_word(&mut self, word: &str, negative: bool) -> Option<String> {
        // A word with no letters or digits says nothing
        let key = phrase_text(word);
        if key.is_empty() {
            return None;
        }
        // An excluded word is a one-word phrase, so it is checked like an excluded phrase
        if negative {
            self.add_exclude(key);
            return None;
        }
        self.free_words.push(word.to_owned());
        self.add_terms(word);
        Some(word.to_owned())
    }

    /// A quoted phrase: required when positive, excluded when negated.
    fn add_phrase(&mut self, text: &str, negative: bool) {
        let key = phrase_text(text);
        if key.is_empty() {
            return;
        }
        if negative {
            self.add_exclude(key);
        } else if self.phrases.len() >= MAX_PHRASES {
            // Past the cap the phrase is dropped and the caller is told the query was cut
            self.truncated = true;
        } else {
            self.phrases.push(to_phrase(key));
            // The phrase's words are also scored, so the best passages rise among those that contain it
            self.add_terms(text);
        }
    }

    /// Applies one `key:value` filter, or reports it as ignored when the value is unusable.
    fn add_filter(&mut self, key: &str, value: &str, original: &str) {
        // A quote left at either end is not part of the name
        let clean = value.strip_prefix('"').unwrap_or(value);
        let folded = fold_text(clean.strip_suffix('"').unwrap_or(clean));
        let folded = folded.trim_matches(is_js_space);
        if folded.is_empty() {
            self.ignored.push(original.to_owned());
            return;
        }
        match key {
            "in" => Self::push_limited(&mut self.truncated, &mut self.docs, folded),
            "sheet" => Self::push_limited(&mut self.truncated, &mut self.sheets, folded),
            "kind" | "type" => match kind_of(folded) {
                Some(kind) if !self.kinds.contains(&kind) && self.kinds.len() < MAX_FILTER_VALUES => {
                    self.kinds.push(kind);
                }
                Some(_) => {}
                // Unknown kinds are reported: silently matching everything would hide the typo
                None => self.ignored.push(original.to_owned()),
            },
            // `page:` and `slide:` take a number or a range "3-5"
            _ => match parse_page_range(folded) {
                Some(pages) => self.pages = Some(pages),
                None => self.ignored.push(original.to_owned()),
            },
        }
    }

    /// Adds a filter value unless the list is full.
    fn push_limited(truncated: &mut bool, list: &mut Vec<String>, value: &str) {
        // A repeated value changes nothing, so it does not count against the cap
        if list.iter().any(|v| v == value) {
            return;
        }
        // Past the cap the value is dropped and the query is marked as cut
        if list.len() >= MAX_FILTER_VALUES {
            *truncated = true;
            return;
        }
        list.push(value.to_owned());
    }
}

/// Most distinct terms a query contributes.
pub const MAX_QUERY_TERMS: usize = 48;
/// Most quoted phrases kept.
pub const MAX_PHRASES: usize = 8;
/// Most exclusions kept.
pub const MAX_EXCLUSIONS: usize = 16;
/// Most values kept per filter key.
pub const MAX_FILTER_VALUES: usize = 8;

/// A phrase compared as folded words, with the terms a chunk must contain to possibly hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhraseQuery {
    pub key: String,
    pub terms: Vec<String>,
}

/// A query split into what each signal needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedQuery {
    pub raw: String,
    pub terms: Vec<String>,
    pub phrases: Vec<PhraseQuery>,
    pub free_phrase: Option<PhraseQuery>,
    pub prefix_terms: Vec<String>,
    pub excludes: Vec<PhraseQuery>,
    pub filters: SearchFilters,
    pub has_positive: bool,
    pub ignored: Vec<String>,
    pub truncated: bool,
}

/// Parses a query; what cannot be understood is listed in `ignored`.
#[must_use]
pub fn parse_search_query(input: &str) -> ParsedQuery {
    // 1. Normalise and cap the length; remember whether the user may still be typing the last word
    let collapsed: Vec<u16> =
        input.split(is_js_space).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").encode_utf16().collect();
    // A cut through a surrogate pair leaves U+FFFD, which a Rust string can hold
    let raw = String::from_utf16_lossy(collapsed.get(..MAX_QUERY_LENGTH).unwrap_or(&collapsed));
    let typing = input.chars().last().is_some_and(|c| !is_js_space(c));
    let mut state = ParseState { truncated: collapsed.len() > MAX_QUERY_LENGTH, ..ParseState::default() };
    // 2. Walk the items left to right; each is a filter, an exclusion, a quoted phrase or a free word
    let mut last_free: Option<String> = None;
    for item in items(&raw) {
        // Only a free word can be "still being typed", so every other kind of item resets it
        last_free = None;
        if let Some(key) = item.key.filter(|k| is_filter_key(k)) {
            // A negated filter has no meaning here; it is reported instead of silently inverted
            if item.negative {
                state.ignored.push(item.whole.to_owned());
            } else {
                state.add_filter(&key.to_ascii_lowercase(), item.value, item.whole);
            }
        } else if item.quoted {
            state.add_phrase(item.value, item.negative);
        } else {
            // Not a filter: "https://x" is one word, so the `key:` part goes back into the text
            let word = item.key.map_or_else(|| item.value.to_owned(), |k| format!("{k}:{}", item.value));
            last_free = state.add_word(&word, item.negative);
        }
    }
    // 3. Assemble: the free words as one phrase, the last word's terms for prefix matching
    let free_key = phrase_text(&state.free_words.join(" "));
    let mut prefix_terms: Vec<String> = Vec::new();
    for term in last_free.filter(|_| typing).iter().flat_map(|w| terms_of(w)) {
        push_unique(&mut prefix_terms, term);
    }
    ParsedQuery {
        has_positive: !state.terms.is_empty() || !state.phrases.is_empty(),
        free_phrase: (!free_key.is_empty()).then(|| to_phrase(free_key)),
        filters: SearchFilters { docs: state.docs, kinds: state.kinds, pages: state.pages, sheets: state.sheets },
        raw,
        terms: state.terms,
        phrases: state.phrases,
        prefix_terms,
        excludes: state.excludes,
        ignored: state.ignored,
        truncated: state.truncated,
    }
}
