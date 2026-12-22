//! The card's edges (empty query, unicode query, a document of 0 passages) and the parts of `$SRC` `features/search`
//! that the three ported files do not reach: anchor, session and filters.

// Test helpers unwrap too: a failing unwrap is a failing test
#![allow(clippy::unwrap_used)]

use vd_contracts::{ChunkLocation, DocumentKind, FindHit, RectPt, SearchFilters, SearchScope, TextRange};
use vd_search::*;

/// Indexes one text.
fn index_of(text: &str) -> HybridIndex<()> {
    let mut index = HybridIndex::new();
    index.add("d", IndexedChunk { text: text.into(), title: None, meta: () });
    index
}

#[test]
fn f_search_02_an_empty_query_parses_to_nothing_and_finds_nothing() {
    let q = parse_search_query("");
    assert_eq!((q.raw.as_str(), q.terms.len(), q.has_positive, q.free_phrase), ("", 0, false, None));
    // Even with text indexed, an empty query returns no hit
    let result = index_of("text").search(&parse_search_query(""), &HybridSearchOptions::default()).unwrap();
    assert_eq!((result.total, result.hits.len()), (0, 0));
    assert!(tokenize("").is_empty());
}

#[test]
fn f_search_01_a_unicode_query_matches_across_compatibility_forms() {
    // Half-width katakana with a voiced mark composes to one full-width letter (NFKC)
    assert_eq!(fold_text("ｶﾞｲﾄﾞ"), "ガイド");
    // Conjoining jamo compose to the Hangul syllable
    assert_eq!(fold_text("\u{1112}\u{1161}\u{11AB}"), "한");
    let index = index_of("ガイド 𠮷野家 ﬁnal ΟΔΟΣ");
    let found = |q: &str| index.search(&parse_search_query(q), &HybridSearchOptions::default()).unwrap().total;
    assert_eq!(found("ｶﾞｲﾄﾞ"), 1);
    // A character outside the BMP is one term, two UTF-16 units long
    assert_eq!(found("𠮷"), 1);
    assert_eq!(found("final"), 1);
    assert_eq!(found("οδος"), 1);
    let first = tokenize("𠮷野").remove(0);
    assert_eq!((first.term.as_str(), first.start, first.end), ("𠮷", 0, 2));
}

#[test]
fn f_search_03_a_document_of_0_passages_adds_nothing_and_finds_nothing() {
    let mut index: HybridIndex<()> = HybridIndex::new();
    // A document with no text produces no chunks, so it never reaches the index
    for text in pack_text(&[""], MAX_CHUNK_CHARS) {
        index.add("empty", IndexedChunk { text, title: None, meta: () });
    }
    // Nothing was added, not even an empty segment
    assert_eq!((index.size(), index.segment_size("empty"), index.segment_ids().len()), (0, 0, 0));
    let result = index.search(&parse_search_query("anything"), &HybridSearchOptions::default()).unwrap();
    assert_eq!(result.total, 0);
    assert!(index.suggest("anything", Some("empty"), 3).is_empty());
}

#[test]
fn f_search_04_a_prefix_needs_two_characters() {
    let index = index_of("zebra");
    let total = |q: &str| index.search(&parse_search_query(q), &HybridSearchOptions::default()).unwrap().total;
    assert_eq!((total("z"), total("ze")), (0, 1));
}

#[test]
fn f_search_26_find_starts_at_the_first_hit_not_before_the_anchor() {
    let paged = |index| FindHit::Paged { index, rect: RectPt { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }, text: String::new() };
    let cell = |sheet, row, col| FindHit::Cell { sheet, row, col, text: String::new() };
    let page = ChunkLocation::Slide { index: 2 };
    let anchor = ChunkLocation::Cell { sheet: 1, row: 4, col: 2 };
    // A page before the anchor page is skipped; the anchor page itself counts
    assert!(!is_at_or_after(&paged(1), &page));
    assert!(is_at_or_after(&paged(2), &page));
    assert!(is_at_or_after(&paged(0), &anchor));
    assert!(is_at_or_after(&cell(0, 0, 0), &page));
    // Sheet first, then row, then column
    assert!(!is_at_or_after(&cell(0, 9, 9), &anchor));
    assert!(!is_at_or_after(&cell(1, 3, 9), &anchor));
    assert!(!is_at_or_after(&cell(1, 4, 1), &anchor));
    assert!(is_at_or_after(&cell(1, 4, 2), &anchor));
    assert!(is_at_or_after(&cell(2, 0, 0), &anchor));
}

#[test]
fn f_search_27_a_session_wraps_and_seeks() {
    let mut session = SearchSession::new("q".into(), vec![10, 20, 30]);
    assert_eq!((session.current(), session.position()), (None, None));
    // From no position, previous goes to the last hit and next then wraps to the first
    assert_eq!(session.previous_hit(), Some(&30));
    assert_eq!(session.next_hit(), Some(&10));
    session.seek(|&h| h == 30);
    assert_eq!(session.next_hit(), Some(&30));
    session.seek(|&h| h == 10);
    assert_eq!(session.position(), None);
    // No match leaves the cursor where it was
    session.next_hit();
    session.seek(|&h| h == 99);
    assert_eq!(session.current(), Some(&10));
    let mut empty: SearchSession<u8> = SearchSession::new(String::new(), Vec::new());
    assert_eq!(empty.next_hit(), None);
    assert_eq!(empty.previous_hit(), None);
}

#[test]
fn f_search_02_filters_narrow_by_scope_name_kind_page_and_sheet() {
    let subject = |location| ChunkSubject {
        doc_id: "1".into(),
        doc_name: "Résumé.pdf".into(),
        doc_kind: DocumentKind::Pdf,
        location,
        sheet_name: Some("Totals".into()),
    };
    let page = subject(ChunkLocation::Page { index: 1 });
    let cell = subject(ChunkLocation::Cell { sheet: 0, row: 0, col: 0 });
    let accepts = |query: &str, scope: &SearchScope, s: &ChunkSubject| {
        let filters: SearchFilters = parse_search_query(query).filters;
        make_chunk_filter(scope, &filters)(s)
    };
    let all = SearchScope::All;
    // A document scope keeps only the passages of that document
    assert!(accepts("", &SearchScope::Document { doc_id: "1".into() }, &page));
    assert!(!accepts("", &SearchScope::Document { doc_id: "2".into() }, &page));
    // `in:` ignores case and accents: "resume" matches "Résumé.pdf"
    assert!(accepts("in:resume kind:pdf", &all, &page));
    assert!(!accepts("in:budget", &all, &page));
    assert!(!accepts("kind:word", &all, &page));
    // Page 2 is index 1; a cell has no page
    assert!(accepts("page:2", &all, &page));
    assert!(!accepts("page:3", &all, &page));
    assert!(!accepts("page:2", &all, &cell));
    // A sheet filter matches part of the name and never a passage outside a cell
    assert!(accepts("sheet:tot", &all, &cell));
    assert!(!accepts("sheet:other", &all, &cell));
    assert!(!accepts("sheet:tot", &all, &page));
}

#[test]
fn f_search_07_shows_the_first_of_two_equally_dense_places() {
    // Two matches of one word each, too far apart for one excerpt
    let text = format!("needle first {}needle second {}", "pad ".repeat(100), "pad ".repeat(50));
    let second = u32::try_from(text.rfind("needle").unwrap()).unwrap();
    let marks = [TextRange { start: 0, end: 6 }, TextRange { start: second, end: second + 6 }];
    // Equal counts keep the earlier place, so the excerpt starts at the head of the text
    let snippet = build_snippet(&text, &marks, SNIPPET_CHARS);
    assert!(snippet.text.starts_with("needle first"));
    assert_eq!((snippet.cut_before, snippet.cut_after), (false, true));
}

#[test]
fn f_search_01_keeps_a_hash_of_7_to_64_digits_whole() {
    let terms = |text: &str| tokenize(text).into_iter().map(|t| t.term).collect::<Vec<_>>();
    // A capital after a digit starts a new part, but not inside a hash: seven digits is a short commit id
    assert_eq!(terms("a3F9c21"), ["a3f9c21"]);
    assert_eq!(terms(&"a1B2".repeat(16)).len(), 1);
    // Six digits is no hash and sixty-five is longer than a SHA-256, so both are cut as usual
    assert_eq!(terms("a3F9c2"), ["a3f9c2", "a3", "f9c2"]);
    assert!(terms(&format!("{}a", "a1B2".repeat(16))).len() > 1);
}
