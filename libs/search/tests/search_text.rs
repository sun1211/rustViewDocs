//! The text cases of `$SRC` `packages/core/test/features/search-text.test.ts`: tokenizer, parser, fuzzy, fusion,
//! chunking, snippets and metrics.

// Test helpers unwrap too: a failing unwrap is a failing test
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, HashSet};
use vd_contracts::SearchSignal::{Approximate, Exact, Lexical};
use vd_contracts::{ChunkPart, DocumentKind, PageRange, RectPt, Snippet, TextRange, TextRun, TextTurn};
use vd_search::*;

/// A text run on a baseline; characters are not measured here, so the edges are empty.
fn run(text: &str, x: f64, y: f64, w: f64) -> TextRun {
    TextRun { rect: RectPt { x, y, w, h: 10.0 }, text: text.into(), edges_pt: Vec::new(), turn: None }
}

/// The text of a UTF-16 range.
fn slice(text: &str, start: u32, end: u32) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16_lossy(&units[start as usize..end as usize])
}

/// The words the ranges mark.
fn marked(text: &str, ranges: &[TextRange]) -> Vec<String> {
    ranges.iter().map(|r| slice(text, r.start, r.end)).collect()
}

/// The UTF-16 offset of `needle` in an ASCII text.
fn at(text: &str, needle: &str) -> u32 {
    text.find(needle).unwrap() as u32
}

/// A UTF-16 range.
fn range(start: u32, end: u32) -> TextRange {
    TextRange { start, end }
}

/// A set of words.
fn set(words: &[&str]) -> HashSet<String> {
    words.iter().map(|w| (*w).to_owned()).collect()
}

/// The keys of the phrases.
fn keys(phrases: &[PhraseQuery]) -> Vec<&str> {
    phrases.iter().map(|p| p.key.as_str()).collect()
}

/// A signal with its ids.
fn signal(name: vd_contracts::SearchSignal, weight: f64, ids: &[&str]) -> RankedSignal {
    RankedSignal { name, weight, ranked: ids.iter().map(|i| (*i).to_owned()).collect() }
}

/// The ids of a fused list.
fn ids(fused: &[FusedEntry]) -> Vec<&str> {
    fused.iter().map(|f| f.id.as_str()).collect()
}

/// Equal to twelve decimals.
fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 5e-13, "{actual} != {expected}");
}

// ---- tokenizer and folding

// Ported: search-text.test.ts "[F-SEARCH-01] folds case, accents and compatibility forms into one spelling"
#[test]
fn f_search_01_folds_case_accents_and_compatibility_forms_into_one_spelling() {
    assert_eq!(fold_text("Café"), "cafe");
    assert_eq!(fold_text("STRASSE"), fold_text("Straße"));
    assert_eq!(fold_text("İstanbul"), "istanbul");
    // Full-width Latin letters are the ASCII letters
    assert_eq!(fold_text("ＡＢＣ１２３"), "abc123");
    // CJK keeps its characters
    assert_eq!(fold_text("한국어"), "한국어");
    assert_eq!(fold_text("ガ"), "ガ");
}

// Ported: search-text.test.ts "[F-SEARCH-01] keeps compounds and adds their parts: camelCase, snake_case, file names, issue keys"
#[test]
fn f_search_01_keeps_compounds_and_adds_their_parts() {
    assert_eq!(terms_of("retryPolicy"), ["retrypolicy", "retry", "policy"]);
    assert_eq!(terms_of("HTTPServer"), ["httpserver", "http", "server"]);
    assert_eq!(terms_of("max_retry_count"), ["max_retry_count", "max", "retry", "count"]);
    assert_eq!(terms_of("GX-1234"), ["gx-1234", "gx", "1234"]);
    assert_eq!(terms_of("src/app/main.ts"), ["src/app/main.ts", "src", "app", "main", "ts"]);
    // A lone letter between joiners is noise, a lone digit stays
    assert_eq!(terms_of("e.g"), ["e.g"]);
    assert_eq!(terms_of("don't"), ["don't", "don"]);
    // No stemming and no stop words
    assert_eq!(terms_of("the Renewals"), ["the", "renewals"]);
}

// Ported: search-text.test.ts "[F-SEARCH-01] keeps hash-like runs whole so abbreviated SHAs match"
#[test]
fn f_search_01_keeps_hash_like_runs_whole() {
    assert_eq!(terms_of("fixed in a3f9c21d today"), ["fixed", "in", "a3f9c21d", "today"]);
    assert_eq!(terms_of("face"), ["face"]);
}

// Ported: search-text.test.ts "[F-SEARCH-01] indexes CJK as unigrams and bigrams and splits mixed scripts"
#[test]
fn f_search_01_indexes_cjk_as_unigrams_and_bigrams_and_splits_mixed_scripts() {
    assert_eq!(terms_of("東京"), ["東", "東京", "京"]);
    assert!(terms_of("東京タワー").contains(&"京タ".to_owned()));
    assert_eq!(terms_of("abc東京"), ["abc", "東", "東京", "京"]);
}

// Ported: search-text.test.ts "[F-SEARCH-01] reports offsets in the original text so highlights land on what the user sees"
#[test]
fn f_search_01_reports_offsets_in_the_original_text() {
    let text = "Fix retryPolicy now";
    let retry = tokenize(text).into_iter().find(|t| t.term == "retry").unwrap();
    assert_eq!(slice(text, retry.start, retry.end), "retry");
    // Accents are folded in the term but the range covers the original letters
    let cafe = tokenize("un Café ici").into_iter().find(|t| t.term == "cafe").unwrap();
    assert_eq!(slice("un Café ici", cafe.start, cafe.end), "Café");
}

// Ported: search-text.test.ts "[F-SEARCH-01] stops at the token cap on hostile input"
#[test]
fn f_search_01_stops_at_the_token_cap_on_hostile_input() {
    // One token per word, so the cap is reached exactly
    assert_eq!(tokenize(&"a1 ".repeat(150_000)).len(), 100_000);
}

// Ported: search-text.test.ts "[F-SEARCH-01] phrase keys ignore punctuation and respect word boundaries"
#[test]
fn f_search_01_phrase_keys_ignore_punctuation_and_respect_word_boundaries() {
    assert_eq!(phrase_text("Renewal,  Notice!"), "renewal notice");
    assert_eq!(phrase_text("GX-1234"), "gx 1234");
    // Whole words only: the phrase occurs twice and a part of a word never counts
    let text = phrase_text("The renewal notice and a renewal notice period; renewals notice");
    assert_eq!(count_phrase(&text, "renewal notice"), 2);
    assert_eq!(count_phrase(&text, "renew"), 0);
    assert_eq!(count_phrase(&text, ""), 0);
    // Next to CJK there are no spaces
    assert_eq!(count_phrase(&phrase_text("東京タワーは高い"), "タワー"), 1);
}

// ---- query parser

// Ported: search-text.test.ts "[F-SEARCH-02] ORs free words and keeps the whole text as one exact phrase"
#[test]
fn f_search_02_ors_free_words_and_keeps_the_whole_text_as_one_exact_phrase() {
    // The double space collapses; the words are terms and the whole text is one phrase
    let q = parse_search_query("renewal  notice");
    assert_eq!(q.terms, ["renewal", "notice"]);
    assert_eq!(q.free_phrase.unwrap().key, "renewal notice");
    assert!(q.has_positive);
    assert_eq!(q.raw, "renewal notice");
}

// Ported: search-text.test.ts "[F-SEARCH-02] requires quoted phrases and excludes -words and -\"phrases\""
#[test]
fn f_search_02_requires_quoted_phrases_and_excludes_words_and_phrases() {
    // Excluded words are not terms, and a quoted phrase is not part of the free text
    let q = parse_search_query("\"written notice\" period -draft -\"dry run\"");
    assert_eq!(keys(&q.phrases), ["written notice"]);
    assert_eq!(q.terms, ["written", "notice", "period"]);
    assert_eq!(q.free_phrase.as_ref().unwrap().key, "period");
    assert_eq!(keys(&q.excludes), ["draft", "dry run"]);
}

// Ported: search-text.test.ts "[F-SEARCH-02] treats an exclusion-only query as nothing to match, never as 'everything else'"
#[test]
fn f_search_02_treats_an_exclusion_only_query_as_nothing_to_match() {
    // The exclusions are kept, yet alone they give the search nothing to match
    let q = parse_search_query("-draft -wip");
    assert!(!q.has_positive);
    assert_eq!(q.excludes.len(), 2);
    assert!(!parse_search_query("").has_positive);
    assert!(!parse_search_query("   ").has_positive);
}

// Ported: search-text.test.ts "[F-SEARCH-02] reads in:, kind:, page: and sheet: filters, with aliases and quoted values"
#[test]
fn f_search_02_reads_filters_with_aliases_and_quoted_values() {
    // "xlsx" and "deck" are aliases; the quoted value keeps its space, lower-cased
    let q = parse_search_query("budget in:\"Q3 plan\" kind:xlsx kind:deck page:2-5 sheet:Totals");
    assert_eq!(q.filters.docs, ["q3 plan"]);
    assert_eq!(q.filters.kinds, [DocumentKind::Sheet, DocumentKind::Slides]);
    assert_eq!(q.filters.pages, Some(PageRange { from: 2, to: 5 }));
    assert_eq!(q.filters.sheets, ["totals"]);
    assert_eq!(q.terms, ["budget"]);
    // A single page number is a range of one page
    assert_eq!(parse_search_query("page:7").filters.pages, Some(PageRange { from: 7, to: 7 }));
}

// Ported: search-text.test.ts "[F-SEARCH-02] reports what it could not understand instead of silently matching everything"
#[test]
fn f_search_02_reports_what_it_could_not_understand() {
    // Unknown kind, page 0, a backward range and a negated filter are listed, not applied
    let q = parse_search_query("budget kind:spreadsheetish page:0 page:5-2 -kind:word");
    assert_eq!(q.ignored, ["kind:spreadsheetish", "page:0", "page:5-2", "-kind:word"]);
    assert!(q.filters.kinds.is_empty());
    assert_eq!(q.filters.pages, None);
}

// Ported: search-text.test.ts "[F-SEARCH-02] leaves URLs and other colon words as ordinary text"
#[test]
fn f_search_02_leaves_urls_and_other_colon_words_as_ordinary_text() {
    let q = parse_search_query("see https://example.com/a");
    assert!(q.terms.contains(&"example.com/a".to_owned()));
    assert!(q.ignored.is_empty());
}

// Ported: search-text.test.ts "[F-SEARCH-02] caps terms, phrases, exclusions and length, and says so"
#[test]
fn f_search_02_caps_terms_phrases_exclusions_and_length_and_says_so() {
    // 60 short words fit the length cap but exceed the term cap
    let words: Vec<String> = (0..60).map(|i| format!("w{i:02}")).collect();
    let many = parse_search_query(&words.join(" "));
    assert_eq!(many.terms.len(), MAX_QUERY_TERMS);
    assert!(many.truncated);
    let long = parse_search_query(&"x".repeat(1000));
    assert_eq!(long.raw.len(), 256);
    assert!(long.truncated);
    // Too many exclusions
    let exclusions: Vec<String> = (0..40).map(|i| format!("-x{i}")).collect();
    let excluded = parse_search_query(&format!("a {}", exclusions.join(" ")));
    assert_eq!(excluded.excludes.len(), 16);
    assert!(excluded.truncated);
    // Too many quoted phrases
    let phrases: Vec<String> = (0..9).map(|i| format!("\"p{i}\"")).collect();
    let quoted = parse_search_query(&phrases.join(" "));
    assert_eq!(quoted.phrases.len(), 8);
    assert!(quoted.truncated);
}

// Ported: search-text.test.ts "[F-SEARCH-02] marks the last word as being typed only while the user is still typing it"
#[test]
fn f_search_02_marks_the_last_word_as_being_typed_only_while_typing() {
    // A trailing space, an exclusion or a closed quote leaves no word being typed
    assert_eq!(parse_search_query("retry pol").prefix_terms, ["pol"]);
    assert!(parse_search_query("retry pol ").prefix_terms.is_empty());
    assert!(parse_search_query("retry -dra").prefix_terms.is_empty());
    assert!(parse_search_query("\"exact phrase\"").prefix_terms.is_empty());
}

// Ported: search-text.test.ts "[F-SEARCH-02] never throws on garbage"
#[test]
fn f_search_02_never_throws_on_garbage() {
    let garbage = ["\"\"\"", "--", "::", "-", "\"unterminated words", "kind:", ":::kind:word", "\u{0}\u{1}", "💥💥"];
    for input in garbage {
        // Returning at all is the point: a panic fails the test; none of these asks for a known filter value
        assert!(parse_search_query(input).filters.kinds.is_empty(), "{input:?}");
    }
    assert_eq!(parse_search_query("\"unterminated words").terms, ["unterminated", "words"]);
}

// ---- fuzzy primitives

// Ported: search-text.test.ts "[F-SEARCH-04] allows more edits for longer words and none for identifiers or CJK"
#[test]
fn f_search_04_allows_more_edits_for_longer_words_and_none_for_identifiers_or_cjk() {
    // Up to 3 letters no edit, up to 6 one, beyond that two
    assert_eq!(max_edits_for("cat"), 0);
    assert_eq!(max_edits_for("bank"), 1);
    assert_eq!(max_edits_for("renewal"), 2);
    for exact in ["1234", "gx-1234", "report_v2", "東京"] {
        assert_eq!(max_edits_for(exact), 0, "{exact}");
    }
}

// Ported: search-text.test.ts "[F-SEARCH-04] measures edit distance with swaps and stops early past the bound"
#[test]
fn f_search_04_measures_edit_distance_with_swaps_and_stops_past_the_bound() {
    assert_eq!(edit_distance("renewl", "renewal", 2), 1);
    assert_eq!(edit_distance("teh", "the", 1), 1);
    assert_eq!(edit_distance("kitten", "sitting", 3), 3);
    assert_eq!(edit_distance("same", "same", 0), 0);
    // Past the bound the answer is bound + 1
    assert_eq!(edit_distance("abcdef", "uvwxyz", 2), 3);
    assert_eq!(edit_distance("a", "abcdefgh", 2), 3);
}

// ---- fusion

// Ported: search-text.test.ts "[F-SEARCH-05] sums weight / (k + rank) and lets a passage found by one signal still rank"
#[test]
fn f_search_05_sums_weight_over_k_plus_rank_and_keeps_one_signal_passages() {
    // "b" is in both lists, so its two votes beat the single first place of "a"
    let fused = fuse_ranks(&[signal(Lexical, 1.0, &["a", "b"]), signal(Exact, 1.0, &["b"])], RRF_K);
    assert_eq!(ids(&fused), ["b", "a"]);
    close(fused[0].score, 1.0 / 61.0 + 1.0 / 62.0);
    assert_eq!(fused[0].ranks, BTreeMap::from([(Lexical, 2), (Exact, 1)]));
    close(fused[1].score, 1.0 / 61.0);
    // An empty list casts no vote and does not hide the other signal
    let one = fuse_ranks(&[signal(Lexical, 1.0, &[]), signal(Approximate, 1.0, &["z"])], RRF_K);
    assert_eq!(ids(&one), ["z"]);
}

// Ported: search-text.test.ts "[F-SEARCH-05] breaks ties by id whatever the order of the signals"
#[test]
fn f_search_05_breaks_ties_by_id_whatever_the_order_of_the_signals() {
    // Each id is first in one signal of equal weight, so the scores tie exactly
    let one = fuse_ranks(&[signal(Lexical, 1.0, &["y"]), signal(Exact, 1.0, &["x"])], RRF_K);
    let two = fuse_ranks(&[signal(Exact, 1.0, &["x"]), signal(Lexical, 1.0, &["y"])], RRF_K);
    assert_eq!(ids(&one), ["x", "y"]);
    assert_eq!(ids(&two), ["x", "y"]);
}

// Ported: search-text.test.ts "[F-SEARCH-05] applies weights, ignores zero weights and keeps the best rank of a repeated id"
#[test]
fn f_search_05_applies_weights_and_keeps_the_best_rank_of_a_repeated_id() {
    // Both rank first in their list, so the triple weight alone puts "b" ahead
    let weighted = fuse_ranks(&[signal(Lexical, 1.0, &["a"]), signal(Exact, 3.0, &["b"])], RRF_K);
    assert_eq!(ids(&weighted), ["b", "a"]);
    assert!(fuse_ranks(&[signal(Lexical, 0.0, &["a"])], RRF_K).is_empty());
    let repeated = fuse_ranks(&[signal(Lexical, 1.0, &["a", "b", "a"])], RRF_K);
    let a = repeated.iter().find(|f| f.id == "a").unwrap();
    assert_eq!(a.ranks.get(&Lexical), Some(&1));
    close(a.score, 1.0 / 61.0 + 1.0 / 63.0);
    // The badge order is fixed
    assert_eq!(matched_signals(&BTreeMap::from([(Approximate, 4), (Exact, 1)])), [Exact, Approximate]);
    assert_eq!(SEARCH_SIGNALS, [Exact, Lexical, Approximate]);
}

// ---- chunking

// Ported: search-text.test.ts "[F-SEARCH-06] joins runs on one baseline into lines and starts a new line on a new baseline"
#[test]
fn f_search_06_joins_runs_on_one_baseline_into_lines() {
    let lines = assemble_page_lines(&[
        run("Hello", 0.0, 0.0, 30.0),
        // A 5 pt gap is a word break
        run("world", 35.0, 0.0, 30.0),
        run("Next", 0.0, 14.0, 30.0),
        // No gap: one word split across two runs
        run("Hel", 0.0, 28.0, 20.0),
        run("lo", 20.0, 28.0, 10.0),
    ]);
    assert_eq!(lines, ["Hello world", "Next", "Hello"]);
}

// Ported: search-text.test.ts "[F-SEARCH-06] starts a new line when text jumps back to the left, and keeps turned text apart"
#[test]
fn f_search_06_starts_a_new_line_on_a_jump_left_and_keeps_turned_text_apart() {
    // The second run lies to the right and joins the line; the third jumps back
    let columns = assemble_page_lines(&[
        run("left column", 0.0, 0.0, 100.0),
        run("right column", 200.0, 0.0, 100.0),
        run("again left", 0.0, 0.0, 100.0),
    ]);
    assert_eq!(columns, ["left column right column", "again left"]);
    // Turned text never joins a line; no runs or only spaces give no line at all
    let sideways = TextRun { turn: Some(TextTurn { deg: 90.0, cx: 0.0, cy: 0.0 }), ..run("sideways", 40.0, 0.0, 30.0) };
    assert_eq!(assemble_page_lines(&[run("normal", 0.0, 0.0, 30.0), sideways]), ["normal", "sideways"]);
    assert!(assemble_page_lines(&[]).is_empty());
    assert!(assemble_page_lines(&[run("   ", 0.0, 0.0, 30.0)]).is_empty());
}

// Ported: search-text.test.ts "[F-SEARCH-06] cleans control characters and packs lines up to the passage size"
#[test]
fn f_search_06_cleans_control_characters_and_packs_lines_to_the_passage_size() {
    assert_eq!(clean_text("a\u{0}b\t c   d"), "a b c d");
    let lines: Vec<String> = (0..30).map(|i| format!("line number {i} with some words in it")).collect();
    let packed = pack_text(&lines, MAX_CHUNK_CHARS);
    assert!(packed.len() > 1);
    assert!(packed.iter().all(|p| p.len() <= MAX_CHUNK_CHARS));
    // Nothing is lost
    assert_eq!(packed.join(" "), lines.join(" "));
}

// Ported: search-text.test.ts "[F-SEARCH-06] splits a very long line at spaces and never inside a surrogate pair"
#[test]
fn f_search_06_splits_a_long_line_at_spaces_and_never_inside_a_surrogate_pair() {
    let words: Vec<String> = (0..400).map(|i| format!("word{i}")).collect();
    let words = words.join(" ");
    // Cuts fall on spaces, so joining the pieces gives back the whole text
    let pieces = pack_text(&[&words], 100);
    assert!(pieces.iter().all(|p| p.len() <= 100));
    assert_eq!(pieces.join(" "), words);
    // A cut inside a pair would leave a replacement character
    let emoji = "😀".repeat(200);
    let cut = pack_text(&[&emoji], 51);
    assert!(cut.iter().all(|p| p.chars().all(|c| c == '😀') && p.encode_utf16().count() <= 51));
    assert_eq!(cut.concat(), emoji);
}

// Ported: search-text.test.ts "[F-SEARCH-06] makes slide passages: title with body, notes and comments apart"
#[test]
fn f_search_06_makes_slide_passages_with_notes_and_comments_apart() {
    // Two lines of notes and one comment must not mix with the slide body
    let chunks = slide_chunks(&SlideContent {
        title: Some("Roadmap".into()),
        lines: vec!["Launch in March".into(), "Hire five engineers".into()],
        notes: Some("Say thanks\nAsk for questions".into()),
        comments: vec!["Check the date".into()],
    });
    // Expected order is body, notes, comment; an empty slide makes no passage
    let chunk = |text: &str, part| SlideChunk { text: text.into(), part };
    let expected = [
        chunk("Roadmap Launch in March Hire five engineers", ChunkPart::Body),
        chunk("Say thanks Ask for questions", ChunkPart::Notes),
        chunk("Check the date", ChunkPart::Comment),
    ];
    assert_eq!(chunks, expected);
    assert!(slide_chunks(&SlideContent::default()).is_empty());
}

// Ported: search-text.test.ts "[F-SEARCH-06] makes row passages that remember where each cell starts"
#[test]
fn f_search_06_makes_row_passages_that_remember_where_each_cell_starts() {
    let cell = |col, text: &str| RowCell { col, text: text.into() };
    // Cells arrive out of order, and the blank one must not appear
    let cells = [cell(3, "third"), cell(0, "first"), cell(1, "  "), cell(2, "second")];
    let chunk = row_chunks(&cells, MAX_CHUNK_CHARS).remove(0);
    assert_eq!(chunk.text, ["first", "second", "third"].join(CELL_SEPARATOR));
    assert_eq!(chunk.col, 0);
    // Each start counts the earlier cells and separators, in column order
    let sep = CELL_SEPARATOR.len() as u32;
    let start = |col, start| CellStart { col, start };
    assert_eq!(chunk.cells, [start(0, 0), start(2, 5 + sep), start(3, 5 + sep + 6 + sep)]);
    assert_eq!(cell_at_offset(&chunk, at(&chunk.text, "second") + 2), 2);
}

// Ported: search-text.test.ts "[F-SEARCH-06] splits a very wide row and a very long cell into several passages"
#[test]
fn f_search_06_splits_a_wide_row_and_a_long_cell_into_several_passages() {
    // 40 cells of 30 characters cannot fit in 200, so the row splits between cells
    let cells: Vec<RowCell> = (0..40).map(|c| RowCell { col: c, text: format!("{}{c:04}", "x".repeat(26)) }).collect();
    let wide = row_chunks(&cells, 200);
    assert!(wide.len() > 5);
    assert!(wide.iter().all(|w| w.text.len() <= 200));
    assert_eq!(wide[1].col, wide[1].cells[0].col);
    // One cell of 5000 characters splits too, and every piece keeps its column
    let long = row_chunks(&[RowCell { col: 4, text: "word ".repeat(1000) }], 300);
    assert!(long.len() > 10);
    assert!(long.iter().all(|l| l.col == 4 && l.text.len() <= 300));
    assert!(row_chunks(&[], MAX_CHUNK_CHARS).is_empty());
}

// ---- snippets

// Ported: search-text.test.ts "[F-SEARCH-07] shows short text whole and long text around the densest matches, with clipped marks"
#[test]
fn f_search_07_shows_short_text_whole_and_long_text_around_the_densest_matches() {
    // Text within the limit is returned whole, with neither cut flag set
    let whole = Snippet { text: "short text".into(), marks: vec![range(0, 5)], cut_before: false, cut_after: false };
    assert_eq!(build_snippet("short text", &[range(0, 5)], SNIPPET_CHARS), whole);
    let text = format!("{}the renewal notice is here {}", "filler ".repeat(40), "tail ".repeat(20));
    let from = at(&text, "renewal");
    let snip = build_snippet(&text, &[range(from, from + 7), range(from + 8, from + 14)], 100);
    assert!(snip.cut_before);
    assert!(snip.cut_after);
    assert!(snip.text.len() <= 100);
    // The marks are in the excerpt's own coordinates
    assert_eq!(marked(&snip.text, &snip.marks), ["renewal", "notice"]);
}

// Ported: search-text.test.ts "[F-SEARCH-07] starts at the head when nothing matched and prefers the window with the most marks"
#[test]
fn f_search_07_starts_at_the_head_without_matches_and_prefers_the_densest_window() {
    let text = "alpha ".repeat(60);
    // Without marks the excerpt is the start of the text
    let head = build_snippet(&text, &[], 80);
    assert!(head.text.starts_with("alpha"));
    assert!(!head.cut_before);
    // One match at the head and three far down: the window must move to the three
    let body = format!("needle {}needle needle needle {}", "pad ".repeat(80), "pad ".repeat(10));
    let second = at(&body, "needle needle");
    let marks =
        [range(0, 6), range(second, second + 6), range(second + 7, second + 13), range(second + 14, second + 20)];
    let snip = build_snippet(&body, &marks, 120);
    assert_eq!(marked(&snip.text, &snip.marks), ["needle", "needle", "needle"]);
}

// Ported: search-text.test.ts "[F-SEARCH-07] carries ranges, never HTML: markup in the document stays inert text"
#[test]
fn f_search_07_carries_ranges_never_html() {
    // The excerpt is the source text unchanged; only ranges say what to emphasise
    let hostile = "<img src=x onerror=alert(1)> renewal <script>boom()</script>";
    let words = set(&["renewal"]);
    let snip = build_snippet(hostile, &highlight_ranges(hostile, &words, &words), 200);
    assert_eq!(snip.text, hostile);
    let from = at(hostile, "renewal");
    assert_eq!(snip.marks, [range(from, from + 7)]);
}

// Ported: search-text.test.ts "[F-SEARCH-07] marks the specific word for an expanded term, and the whole compound for a typed one"
#[test]
fn f_search_07_marks_the_specific_word_for_an_expanded_term() {
    let text = "Open Lease.docx now";
    // "leas" was typed: the expanded "lease" is marked, not the whole file name
    let near = set(&["leas", "lease", "lease.docx"]);
    assert_eq!(marked(text, &highlight_ranges(text, &near, &set(&["leas"]))), ["Lease"]);
    let whole = set(&["lease.docx", "lease", "docx"]);
    assert_eq!(marked(text, &highlight_ranges(text, &whole, &whole)), ["Lease.docx"]);
}

// Ported: search-text.test.ts "[F-SEARCH-07] highlights by term, including parts of compounds, and merges touching ranges"
#[test]
fn f_search_07_highlights_by_term_and_merges_touching_ranges() {
    // A part of a compound is highlighted too: "retryPolicy" yields "retry"
    let text = "The retryPolicy sets retry limits";
    let words = set(&["retry"]);
    assert_eq!(marked(text, &highlight_ranges(text, &words, &words)), ["retry", "retry"]);
    // Overlapping character pairs join into one mark; empty ranges are dropped
    let cjk = "今日は東京タワーへ";
    let bigrams = set(&["東京", "京タ"]);
    assert_eq!(marked(cjk, &highlight_ranges(cjk, &bigrams, &bigrams)), ["東京タ"]);
    let ranges = [range(5, 8), range(0, 3), range(3, 4), range(7, 10), range(12, 12)];
    assert_eq!(merge_ranges(&ranges), [range(0, 4), range(5, 10)]);
}

// ---- metrics

// Ported: search-text.test.ts "[F-SEARCH-09] computes Recall@k, reciprocal rank and nDCG@k with binary relevance"
#[test]
fn f_search_09_computes_recall_reciprocal_rank_and_ndcg() {
    let relevant = set(&["a", "c"]);
    // One of the two relevant ids is in the first 2, both are in the first 3
    assert_eq!(recall_at_k(&["a", "b", "c"], &relevant, 2), 0.5);
    assert_eq!(recall_at_k(&["a", "b", "c"], &relevant, 3), 1.0);
    assert_eq!(reciprocal_rank(&["b", "a"], &relevant), 0.5);
    assert_eq!(reciprocal_rank(&["x", "y"], &relevant), 0.0);
    // Gains at positions 1 and 3; the ideal has both first
    let dcg = 1.0 + 1.0 / 4f64.log2();
    let ideal = 1.0 + 1.0 / 3f64.log2();
    close(ndcg_at_k(&["a", "b", "c"], &relevant, 10), dcg / ideal);
    assert_eq!(ndcg_at_k(&["a", "c"], &relevant, 10), 1.0);
    let nothing = HashSet::new();
    assert_eq!(recall_at_k(&["a"], &nothing, 5), 1.0);
    assert_eq!(ndcg_at_k(&["a"], &nothing, 5), 1.0);
}

// Ported: search-text.test.ts "[F-SEARCH-09] averages the metrics over a labelled set"
#[test]
fn f_search_09_averages_the_metrics_over_a_labelled_set() {
    let labelled = |query: &str, id: &str| LabelledQuery { query: query.into(), relevant: set(&[id]) };
    // "one" is answered at rank 1 and "two" at rank 2: mean reciprocal rank 0.75
    let summary = evaluate(&[labelled("one", "a"), labelled("two", "b")], |q| {
        let ranked: &[&str] = if q == "one" { &["a"] } else { &["x", "b"] };
        ranked.iter().map(|s| (*s).to_owned()).collect()
    });
    close(summary.mrr, 0.75);
    assert_eq!(summary.recall_at_10, 1.0);
    // No queries gives zeros rather than a division by zero
    let empty = MetricSummary { recall_at_10: 0.0, mrr: 0.0, ndcg_at_10: 0.0 };
    assert_eq!(evaluate(&[], |_| Vec::new()), empty);
}
