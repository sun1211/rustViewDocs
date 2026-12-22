//! The cases of `$SRC` `packages/core/test/features/search-index.test.ts`: the hybrid index and list ranking.

// Test helpers unwrap too: a failing unwrap is a failing test
#![allow(clippy::unwrap_used)]

#[path = "fixtures/search_labelled.rs"]
mod search_labelled;

use search_labelled::{PASSAGES, QUERIES};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use vd_contracts::SearchSignal::{Approximate, Exact, Lexical};
use vd_contracts::{CancelToken, EngineError, OutlineItem, OutlineKind, OutlineTarget, TextRange};
use vd_search::*;

/// Metadata the tests attach to passages.
#[derive(Clone, Debug, PartialEq)]
struct Meta {
    doc: String,
    label: String,
}

/// Adds one passage.
fn add(index: &mut HybridIndex<Meta>, doc: &str, label: &str, text: &str, title: Option<&str>) {
    let meta = Meta { doc: doc.into(), label: label.into() };
    index.add(doc, IndexedChunk { text: text.into(), title: title.map(Into::into), meta });
}

/// An index with one passage per text, all in one segment, labelled by position.
fn index_of<S: AsRef<str>>(texts: &[S]) -> HybridIndex<Meta> {
    let mut index = HybridIndex::new();
    // Positions become labels p0, p1, so a test can name the passages it expects
    for (i, text) in texts.iter().enumerate() {
        add(&mut index, "a", &format!("p{i}"), text.as_ref(), None);
    }
    index
}

/// Runs a query.
fn search(index: &HybridIndex<Meta>, query: &str, options: &HybridSearchOptions<'_, Meta>) -> HybridResult<Meta> {
    index.search(&parse_search_query(query), options).unwrap()
}

/// Runs a query with the default options.
fn find(index: &HybridIndex<Meta>, query: &str) -> HybridResult<Meta> {
    search(index, query, &HybridSearchOptions::default())
}

/// The labels of the hits, best first.
fn of(result: &HybridResult<Meta>) -> Vec<&str> {
    result.hits.iter().map(|h| h.meta.label.as_str()).collect()
}

/// The labels of the page of a default search.
fn labels(index: &HybridIndex<Meta>, query: &str) -> Vec<String> {
    of(&find(index, query)).into_iter().map(Into::into).collect()
}

/// The labels, sorted.
fn sorted_labels(index: &HybridIndex<Meta>, query: &str) -> Vec<String> {
    let mut out = labels(index, query);
    out.sort();
    out
}

/// The hit with a label.
fn hit_of<'a>(result: &'a HybridResult<Meta>, label: &str) -> &'a HybridHit<Meta> {
    result.hits.iter().find(|h| h.meta.label == label).unwrap()
}

/// Nothing found.
const NONE: [&str; 0] = [];

// ---- lexical signal

// Ported: search-index.test.ts "[F-SEARCH-03] ORs the terms and ranks the passage with more of them first"
#[test]
fn f_search_03_ors_the_terms_and_ranks_the_passage_with_more_of_them_first() {
    let index = index_of(&[
        "the renewal notice period is sixty days",
        "notice of termination",
        "payment terms net thirty",
        "renewal options and rates",
    ]);
    // "p2" shares no word with the query, so it must not be found
    let result = find(&index, "renewal notice");
    let mut found = of(&result);
    found.sort_unstable();
    assert_eq!(found, ["p0", "p1", "p3"]);
    assert_eq!(of(&result)[0], "p0");
    // p1 was found by BM25 alone, p0 by both
    assert_eq!(hit_of(&result, "p1").ranks.get(&Exact), None);
    assert!(hit_of(&result, "p1").ranks.contains_key(&Lexical));
    assert_eq!(result.hits[0].ranks.get(&Exact), Some(&1));
}

// Ported: search-index.test.ts "[F-SEARCH-03] prefers the rarer word and the shorter passage"
#[test]
fn f_search_03_prefers_the_rarer_word_and_the_shorter_passage() {
    let index =
        index_of(&["the cat and the dog", "the zebra", "the cat sat on the long mat near the door of the house"]);
    assert_eq!(labels(&index, "the zebra")[0], "p1");
    // Scores are normalised by length: the one-word passage beats the long one
    let lengths = index_of(&["cat", "cat and many other unrelated words filling the passage up"]);
    assert_eq!(labels(&lengths, "cat"), ["p0", "p1"]);
}

// Ported: search-index.test.ts "[F-SEARCH-03] shares document statistics across segments and orders equal scores by id"
#[test]
fn f_search_03_shares_statistics_across_segments_and_orders_equal_scores_by_id() {
    let mut index = HybridIndex::new();
    add(&mut index, "b", "b0", "quarterly budget review", None);
    add(&mut index, "a", "a0", "quarterly budget review", None);
    // Equal texts tie on score, so the id decides the order, not the insertion order
    let hits = find(&index, "budget").hits;
    assert_eq!(hits.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), ["a#0", "b#0"]);
    assert_eq!(hits.iter().map(|h| h.ranks[&Lexical]).collect::<Vec<_>>(), [1, 2]);
}

// Ported: search-index.test.ts "[F-SEARCH-03] forgets a removed segment: passages, vocabulary and statistics"
#[test]
fn f_search_03_forgets_a_removed_segment() {
    let mut index = HybridIndex::new();
    add(&mut index, "a", "a0", "renewal notice", None);
    add(&mut index, "b", "b0", "renewal terms", None);
    // "renewal" is in both documents until one of them is removed
    let df =
        |index: &HybridIndex<Meta>| index.vocabulary_of(None).into_iter().find(|(t, _)| t == "renewal").map(|v| v.1);
    assert_eq!(df(&index), Some(2));
    index.remove_segment("b");
    assert_eq!(labels(&index, "renewal"), ["a0"]);
    assert_eq!(df(&index), Some(1));
    assert_eq!(index.size(), 1);
    index.remove_segment("a");
    assert_eq!(index.size(), 0);
    assert_eq!(index.vocabulary_size(), 0);
    // Removing something that is not there is harmless
    index.remove_segment("zzz");
    assert_eq!(labels(&index, "renewal"), NONE);
}

// Ported: search-index.test.ts "[F-SEARCH-03] matches without regard to case or accents, and CJK by character pairs"
#[test]
fn f_search_03_matches_without_case_or_accents_and_cjk_by_character_pairs() {
    let index = index_of(&["Un café très agréable", "今日は東京タワーへ行った", "GX-1234 fixed in a3f9c21d"]);
    // Case and accents are folded in both the query and the text
    assert_eq!(labels(&index, "CAFE"), ["p0"]);
    assert_eq!(labels(&index, "agreable"), ["p0"]);
    // CJK has no spaces: a word and a pair straddling two words both match
    assert_eq!(labels(&index, "東京"), ["p1"]);
    assert_eq!(labels(&index, "京タ"), ["p1"]);
    assert_eq!(labels(&index, "GX-1234"), ["p2"]);
    assert_eq!(labels(&index, "1234"), ["p2"]);
    assert_eq!(labels(&index, "a3f9c21d"), ["p2"]);
}

// Ported: search-index.test.ts "[F-SEARCH-03] counts a title three times as much as the same words in the body"
#[test]
fn f_search_03_counts_a_title_three_times_as_much_as_the_body() {
    let mut index = HybridIndex::new();
    add(&mut index, "a", "body", "zoom controls explained here", None);
    add(&mut index, "a", "title", "controls explained here", Some("zoom"));
    // Each passage holds "zoom" once, so only the title weight can put "title" first
    assert_eq!(labels(&index, "zoom")[0], "title");
}

// ---- approximate signal

/// The corpus of the typo and prefix cases.
fn corpus() -> HybridIndex<Meta> {
    index_of(&["the renewal notice period", "annual license invoice", "ticket 1234 closed", "banks and bunks"])
}

// Ported: search-index.test.ts "[F-SEARCH-04] finds a passage through a typo although no exact word matches (a one-signal hit still ranks)"
#[test]
fn f_search_04_finds_a_passage_through_a_typo() {
    let index = corpus();
    // A missing, wrong or swapped letter is something only the approximate signal can bridge
    let result = find(&index, "renewl");
    assert_eq!(result.hits[0].meta.label, "p0");
    assert_eq!(result.hits[0].ranks, BTreeMap::from([(Approximate, 1)]));
    assert_eq!(labels(&index, "invoise"), ["p1"]);
    assert_eq!(labels(&index, "licesne"), ["p1"]);
}

// Ported: search-index.test.ts "[F-SEARCH-04] expands the word being typed to longer words, and stops when the word is finished"
#[test]
fn f_search_04_expands_the_word_being_typed_and_stops_when_finished() {
    let index = corpus();
    // Without a trailing space the last word is a prefix; with one it is finished
    assert_eq!(labels(&index, "renew"), ["p0"]);
    assert_eq!(find(&index, "renew").hits[0].ranks.get(&Approximate), Some(&1));
    assert_eq!(labels(&index, "renew "), NONE);
}

// Ported: search-index.test.ts "[F-SEARCH-04] never fuzzes identifiers or numbers"
#[test]
fn f_search_04_never_fuzzes_identifiers_or_numbers() {
    let index = corpus();
    // "1235" is one digit from "1234", and three letters are too few for a typo
    assert_eq!(labels(&index, "1235"), NONE);
    assert_eq!(labels(&index, "1234"), ["p2"]);
    assert_eq!(labels(&index, "ban "), NONE);
}

// Ported: search-index.test.ts "[F-SEARCH-04] reports the near words that matched, for highlighting"
#[test]
fn f_search_04_reports_the_near_words_that_matched() {
    let result = find(&corpus(), "renewl");
    // Highlighting needs the word found in the text as well as the word typed
    assert!(result.highlight.contains("renewl"));
    assert!(result.highlight.contains("renewal"));
    assert!(!result.highlight.contains("license"));
}

// Ported: search-index.test.ts "[F-SEARCH-04] does not repeat the exact terms, so it adds recall instead of duplicating lexical"
#[test]
fn f_search_04_does_not_repeat_the_exact_terms() {
    let ranks = find(&corpus(), "notice ").hits.remove(0).ranks;
    assert_eq!(ranks.get(&Approximate), None);
    assert_eq!(ranks.get(&Lexical), Some(&1));
}

// ---- exact signal, filters, exclusions and paging

// Ported: search-index.test.ts "[F-SEARCH-08] gives the exact signal to passages that contain the words together, as whole words"
#[test]
fn f_search_08_gives_the_exact_signal_to_whole_adjacent_words() {
    let index =
        index_of(&["retry logic with exponential backoff", "logic for the retry path, with logic", "retrying logic"]);
    // Exact needs the words side by side: "p1" has them apart, "p2" another word form
    let result = find(&index, "retry logic");
    assert_eq!(hit_of(&result, "p0").ranks.get(&Exact), Some(&1));
    assert_eq!(hit_of(&result, "p1").ranks.get(&Exact), None);
    assert_eq!(of(&result)[0], "p0");
    // Punctuation and capitals between the words do not break the phrase
    assert_eq!(find(&index_of(&["Retry, logic!"]), "retry logic").hits[0].ranks.get(&Exact), Some(&1));
}

// Ported: search-index.test.ts "[F-SEARCH-08] applies the filter inside every signal, so a page is full instead of short"
#[test]
fn f_search_08_applies_the_filter_inside_every_signal() {
    let mut index = HybridIndex::new();
    for i in 0..40 {
        add(&mut index, "A", &format!("a{i}"), &format!("invoice total invoice total number {i}"), None);
    }
    for i in 0..12 {
        add(&mut index, "B", &format!("b{i}"), &format!("invoice summary {i}"), None);
    }
    // A has more and stronger matches, so unfiltered it crowds B out of the pool
    let only_b = |m: &Meta| m.doc == "B";
    let options =
        HybridSearchOptions { accept: Some(&only_b), candidate_limit: Some(20), limit: Some(10), ..Default::default() };
    let inside = search(&index, "invoice total ", &options);
    assert_eq!(inside.hits.len(), 10);
    assert!(inside.hits.iter().all(|h| h.meta.doc == "B"));
    // Filtered after fusion (the pitfall): the pool of 20 is mostly A
    // No `accept` here: the B passages are picked out of the hits afterwards instead
    let options = HybridSearchOptions { candidate_limit: Some(20), limit: Some(100), ..Default::default() };
    let after = search(&index, "invoice total ", &options).hits.into_iter().filter(|h| h.meta.doc == "B").count();
    assert!(after < 10, "{after}");
}

// Ported: search-index.test.ts "[F-SEARCH-08] applies an exclusion to every signal, including the typo one"
#[test]
fn f_search_08_applies_an_exclusion_to_every_signal() {
    let index = index_of(&["invoice draft copy", "invoice final copy", "invoice drafts archive"]);
    // "drafts" is another word and stays; the typo query must still drop "draft"
    assert_eq!(sorted_labels(&index, "invoice -draft "), ["p1", "p2"]);
    assert_eq!(sorted_labels(&index, "invoise -draft "), ["p1", "p2"]);
    let phrase = index_of(&["dry run of the plan", "dry paint, run later"]);
    assert_eq!(labels(&phrase, "plan dry -\"dry run\""), ["p1"]);
}

// Ported: search-index.test.ts "[F-SEARCH-08] requires quoted phrases in every signal"
#[test]
fn f_search_08_requires_quoted_phrases_in_every_signal() {
    let index = index_of(&["the notice period is long", "notice of the long period", "period then notice"]);
    // All three hold both words, but only "p0" has them adjacent and in order
    assert_eq!(labels(&index, "\"notice period\""), ["p0"]);
    assert_eq!(labels(&index, "\"notice period\" long"), ["p0"]);
    let two = index_of(&["red apple and green pear", "red apple only"]);
    assert_eq!(labels(&two, "\"red apple\" \"green pear\""), ["p0"]);
}

// Ported: search-index.test.ts "[F-SEARCH-08] returns nothing for an exclusion-only or empty query instead of everything"
#[test]
fn f_search_08_returns_nothing_for_an_exclusion_only_or_empty_query() {
    let index = index_of(&["draft one", "final one"]);
    // The expected answer is wholly empty: no hits, no total, nothing to highlight
    let nothing =
        HybridResult { hits: Vec::new(), total: 0, offset: 0, highlight: HashSet::new(), typed: HashSet::new() };
    assert_eq!(find(&index, "-draft"), nothing);
    assert_eq!(labels(&index, ""), NONE);
    assert_eq!(labels(&index, "   "), NONE);
}

// Ported: search-index.test.ts "[F-SEARCH-08] keeps one fixed candidate pool: pages never reorder, never grow, and a page past the pool is an error"
#[test]
fn f_search_08_keeps_one_fixed_candidate_pool() {
    // 30 passages match, so a pool of 10 is a real cut
    let texts: Vec<String> = (0..30).map(|i| format!("alpha beta number {i}")).collect();
    let index = index_of(&texts);
    let page = |candidates, limit, offset| {
        let options = HybridSearchOptions {
            candidate_limit: Some(candidates),
            limit: Some(limit),
            offset: Some(offset),
            ..Default::default()
        };
        index.search(&parse_search_query("alpha "), &options)
    };
    let whole = page(10, 10, 0).unwrap();
    assert_eq!(whole.total, 10);
    // Pages of 4 must read back as the single page of 10, in the same order
    let pages: Vec<_> = [0, 4, 8].into_iter().map(|offset| page(10, 4, offset).unwrap()).collect();
    let joined: Vec<&str> = pages.iter().flat_map(|p| p.hits.iter().map(|h| h.id.as_str())).collect();
    assert_eq!(joined, whole.hits.iter().map(|h| h.id.as_str()).collect::<Vec<_>>());
    assert_eq!(pages.iter().map(|p| p.total).collect::<Vec<_>>(), [10, 10, 10]);
    // An offset past the pool is an error; a bigger pool sees all 30, a huge one is clamped
    assert_eq!(page(10, 20, 10), Err(EngineError::Validation { field: "offset".into() }));
    assert_eq!(page(50, 5, 0).unwrap().total, 30);
    assert_eq!(page(1_000_000_000, 1, 0).unwrap().total, 30);
}

// Ported: search-index.test.ts "[F-SEARCH-08] orders equal scores by id and gives the same answer every time"
#[test]
fn f_search_08_orders_equal_scores_by_id_and_repeats_the_answer() {
    let index = index_of(&["same words here"; 12]);
    assert_eq!(find(&index, "same words"), find(&index, "same words"));
    let options = HybridSearchOptions { limit: Some(12), ..Default::default() };
    let ids: Vec<String> = search(&index, "same words", &options).hits.into_iter().map(|h| h.id).collect();
    // a#2 before a#10
    assert_eq!(ids, (0..12).map(|i| format!("a#{i}")).collect::<Vec<_>>());
}

// Ported: search-index.test.ts "[F-SEARCH-08] stops when the caller cancels"
#[test]
fn f_search_08_stops_when_the_caller_cancels() {
    let index = index_of(&["alpha", "beta"]);
    let cancel = CancelToken::default();
    // Cancelled before the search starts, so no partial result may come back
    cancel.cancel();
    let options = HybridSearchOptions { cancel: Some(&cancel), ..Default::default() };
    assert_eq!(index.search(&parse_search_query("alpha"), &options), Err(EngineError::Cancelled));
}

// Ported: search-index.test.ts "[F-SEARCH-08] selects the best items with a bounded heap, ties by id"
#[test]
fn f_search_08_selects_the_best_items_ties_by_id() {
    // Scores cycle from 0 to 6, so many items tie at the top and the ids must decide
    let names: Vec<String> = (0..1000).map(|i| format!("id{i:04}")).collect();
    let items = names.iter().enumerate().map(|(i, n)| (n.as_str(), (i % 7) as f64));
    let top = select_top(items, 5, |s| *s);
    assert_eq!(top, ["id0006", "id0013", "id0020", "id0027", "id0034"]);
    assert!(select_top(Vec::<(&str, f64)>::new(), 5, |s| *s).is_empty());
    assert_eq!(select_top([("a", 1.0)], 5, |s| *s), ["a"]);
}

// ---- suggestions

// Ported: search-index.test.ts "[F-SEARCH-10] suggests the vocabulary word nearest to an unknown query word"
#[test]
fn f_search_10_suggests_the_nearest_vocabulary_word() {
    let index = index_of(&["the renewal notice period", "the notice board"]);
    // Only unknown words are replaced; a known one such as "notice" is left alone
    assert_eq!(index.suggest("renewl", None, 3), ["renewal"]);
    assert_eq!(index.suggest("notice", None, 3), NONE);
    assert_eq!(index.suggest("renewl period", None, 3), ["renewal period"]);
    assert_eq!(index.suggest("renewl nottice", None, 3), ["renewal notice"]);
}

// Ported: search-index.test.ts "[F-SEARCH-10] offers several alternatives, the more common word first, and none for what is not correctable"
#[test]
fn f_search_10_offers_alternatives_the_more_common_word_first() {
    let index = index_of(&["banks open", "banks close", "bunks beds"]);
    // "banks" is in more passages than "bunks"; operators and quotes are not corrected
    assert_eq!(index.suggest("bonks", None, 3), ["banks", "bunks"]);
    for left_alone in ["-draft", "\"bonks\"", "xyzzyqq", ""] {
        assert_eq!(index.suggest(left_alone, None, 3), NONE, "{left_alone:?}");
    }
}

// Ported: search-index.test.ts "[F-SEARCH-10] uses only one document's vocabulary when asked"
#[test]
fn f_search_10_uses_only_one_documents_vocabulary_when_asked() {
    let mut index = HybridIndex::new();
    add(&mut index, "a", "a0", "renewal notice", None);
    add(&mut index, "b", "b0", "payment terms", None);
    // Document b has no word near "renewl"; only a and the whole index can correct it
    assert_eq!(index.suggest("renewl", Some("b"), 3), NONE);
    assert_eq!(index.suggest("renewl", Some("a"), 3), ["renewal"]);
    assert_eq!(index.suggest("renewl", None, 3), ["renewal"]);
    // A document that is not indexed has no vocabulary rather than the whole one
    assert!(index.vocabulary_of(Some("missing")).is_empty());
}

// ---- ranking the app's own lists

/// The command list.
fn commands() -> Vec<RankableEntry<&'static str>> {
    [
        // Each row is (id, title, keywords); the id is also the value of the entry
        ("open", "Open file…", "load document browse"),
        ("close-tab", "Close tab", "quit"),
        ("zoom-in", "Zoom in", "magnify bigger"),
        ("zoom-out", "Zoom out", "smaller"),
        ("goto", "Go to page", "jump navigate"),
        // "zoom" is only a keyword here, so title matches must rank above this one
        ("page-setup", "Page setup", "zoom"),
    ]
    .into_iter()
    // The rows become the entries the ranking takes, in this order
    .map(|(id, title, keywords)| RankableEntry {
        id: id.into(),
        title: title.into(),
        keywords: Some(keywords.into()),
        value: id,
    })
    .collect()
}

/// The ids the query ranks.
fn ranked_with(query: &str, options: RankEntriesOptions) -> Vec<String> {
    rank_entries(query, &commands(), options).into_iter().map(|r| r.id).collect()
}

/// The ids with the default options.
fn ranked(query: &str) -> Vec<String> {
    ranked_with(query, RankEntriesOptions::default())
}

/// The first two ids, sorted.
fn first_two(query: &str) -> Vec<String> {
    let mut out: Vec<String> = ranked(query).into_iter().take(2).collect();
    out.sort();
    out
}

// Ported: search-index.test.ts "[F-SEARCH-11] keeps the given order for a blank query and honours the limit"
#[test]
fn f_search_11_keeps_the_given_order_for_a_blank_query() {
    let all: Vec<String> = commands().into_iter().map(|c| c.id).collect();
    // Blank and exclusion-only queries rank nothing away: the list stays as given
    assert_eq!(ranked(""), all);
    let two = RankEntriesOptions { limit: Some(2), ..Default::default() };
    assert_eq!(ranked_with("  ", two), ["open", "close-tab"]);
    assert_eq!(ranked("-zoom"), all);
}

// Ported: search-index.test.ts "[F-SEARCH-11] matches titles, keywords, typos and the word being typed"
#[test]
fn f_search_11_matches_titles_keywords_typos_and_the_word_being_typed() {
    // A title word, a typo, a keyword and a half-typed word, then prefix turned off
    assert_eq!(first_two("zoom"), ["zoom-in", "zoom-out"]);
    assert_eq!(first_two("zoon"), ["zoom-in", "zoom-out"]);
    assert_eq!(ranked("jump"), ["goto"]);
    assert_eq!(ranked("clo"), ["close-tab"]);
    assert_eq!(ranked_with("clo", RankEntriesOptions { prefix: false, ..Default::default() }), NONE);
    assert_eq!(ranked("qqqqq"), NONE);
}

// Ported: search-index.test.ts "[F-SEARCH-11] ranks a title match above a keyword match and supports exclusions"
#[test]
fn f_search_11_ranks_a_title_match_above_a_keyword_match() {
    assert_eq!(ranked("zoom")[2], "page-setup");
    assert_eq!(ranked("zoom -out "), ["zoom-in", "page-setup"]);
}

// Ported: search-index.test.ts "[F-SEARCH-11] reports which signals found an entry and which title letters to emphasise"
#[test]
fn f_search_11_reports_signals_and_title_marks() {
    // Both queries should mark the first four letters, the word "Zoom" of the title
    let marks = [TextRange { start: 0, end: 4 }];
    let first = rank_entries("zoom", &commands(), RankEntriesOptions::default()).remove(0);
    assert_eq!(first.title_marks, marks);
    assert_eq!(first.matched_by, [Exact, Lexical]);
    // A typo still marks the letters of the title word it was matched to
    let typo = rank_entries("zoon", &commands(), RankEntriesOptions::default()).remove(0);
    assert_eq!(typo.matched_by, [Approximate]);
    assert_eq!(typo.title_marks, marks);
}

/// An outline entry.
fn item(title: &str, level: u32, index: u32, children: Vec<OutlineItem>) -> OutlineItem {
    OutlineItem { title: title.into(), level, target: OutlineTarget { kind: OutlineKind::Page, index }, children }
}

/// The titles of the entries.
fn titles(items: &[OutlineItem]) -> Vec<&str> {
    items.iter().map(|i| i.title.as_str()).collect()
}

// Ported: search-index.test.ts "[F-SEARCH-11] filters an outline to the matching entries and their ancestors, in document order"
#[test]
fn f_search_11_filters_an_outline_to_matches_and_their_ancestors() {
    let outline = [
        item("Introduction", 1, 0, vec![item("Background", 2, 0, vec![]), item("Scope", 2, 1, vec![])]),
        item("Methods", 1, 2, vec![item("Interviews", 2, 2, vec![]), item("Survey design", 2, 3, vec![])]),
        item("Results", 1, 4, vec![]),
    ];
    let survey = filter_outline(&outline, "survey");
    assert_eq!(titles(&survey), ["Methods"]);
    assert_eq!(titles(&survey[0].children), ["Survey design"]);
    // A matching parent does not bring its non-matching children along
    let intro = filter_outline(&outline, "intro");
    assert_eq!(titles(&intro), ["Introduction"]);
    assert!(intro[0].children.is_empty());
    // A typo, a half-typed word and two words matching different entries
    assert_eq!(titles(&filter_outline(&outline, "resuts")), ["Results"]);
    assert_eq!(titles(&filter_outline(&outline, "me")), ["Methods"]);
    assert_eq!(titles(&filter_outline(&outline, "design results")), ["Methods", "Results"]);
    // Blank returns the outline itself
    assert!(matches!(filter_outline(&outline, "  "), Cow::Borrowed(b) if std::ptr::eq(b, &outline[..])));
    assert!(filter_outline(&outline, "zzzzzz").is_empty());
}

// ---- quality on the labelled set

/// The passages in three documents, indexed once.
fn labelled_index() -> HybridIndex<&'static str> {
    let mut index = HybridIndex::new();
    // Each label is the metadata, which is what the relevance lists name
    for &(label, doc, text) in PASSAGES {
        index.add(doc, IndexedChunk { text: text.into(), title: None, meta: label });
    }
    index
}

/// The labels a query returns with the given weights.
fn answers(index: &HybridIndex<&'static str>, weights: SignalWeights, query: &str) -> Vec<String> {
    let options = HybridSearchOptions { weights, limit: Some(10), candidate_limit: Some(100), ..Default::default() };
    let result = index.search(&parse_search_query(query), &options).unwrap();
    result.hits.into_iter().map(|h| h.meta.to_owned()).collect()
}

// Ported: search-index.test.ts "[F-SEARCH-09] hybrid wins or ties every single signal on Recall@10, MRR and nDCG@10"
#[test]
fn f_search_09_hybrid_wins_or_ties_every_single_signal() {
    let index = labelled_index();
    // The labelled queries, each with the passages that answer it
    let set: Vec<LabelledQuery> = QUERIES
        .iter()
        .map(|(q, relevant)| LabelledQuery {
            query: (*q).into(),
            relevant: relevant.iter().map(|r| (*r).to_owned()).collect(),
        })
        .collect();
    let score = |weights| evaluate(&set, |q| answers(&index, weights, q));
    // A weight of zero switches a signal off, leaving the others to be measured alone
    let off = Some(0.0);
    let hybrid = score(SignalWeights::default());
    let alone = [
        score(SignalWeights { lexical: off, approximate: off, ..Default::default() }),
        score(SignalWeights { exact: off, approximate: off, ..Default::default() }),
        score(SignalWeights { exact: off, lexical: off, ..Default::default() }),
    ];
    // The margin absorbs float noise; the floors below stop all from being equally poor
    for one in alone {
        assert!(hybrid.recall_at_10 >= one.recall_at_10 - 1e-9, "{hybrid:?} {one:?}");
        assert!(hybrid.mrr >= one.mrr - 1e-9, "{hybrid:?} {one:?}");
        assert!(hybrid.ndcg_at_10 >= one.ndcg_at_10 - 1e-9, "{hybrid:?} {one:?}");
    }
    assert!(hybrid.recall_at_10 >= 0.95, "{hybrid:?}");
    assert!(hybrid.mrr >= 0.85, "{hybrid:?}");
}

// Ported: search-index.test.ts "[F-SEARCH-09] the signals complement each other: typos and word forms need the approximate one"
#[test]
fn f_search_09_the_signals_complement_each_other() {
    let index = labelled_index();
    let lexical = SignalWeights { exact: Some(0.0), approximate: Some(0.0), ..Default::default() };
    let hybrid = |q| answers(&index, SignalWeights::default(), q);
    // Lexical alone misses a misspelt word that the hybrid finds
    assert_eq!(answers(&index, lexical, "utilties"), NONE);
    assert_eq!(hybrid("utilties")[0], "c7");
    assert_eq!(hybrid("maintanence request")[0], "c6");
    // Word forms, spelling variants, identifiers and quotes each reach their passage
    assert_eq!(hybrid("sublet")[0], "c8");
    assert_eq!(hybrid("licence renewal december")[0], "b8");
    assert_eq!(hybrid("INV-20944")[0], "b6");
    assert_eq!(hybrid("\"written notice\""), ["c1"]);
}
