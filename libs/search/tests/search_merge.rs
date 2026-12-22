//! The cases of `$SRC` `packages/core/test/features/search-merge.test.ts`.

use std::collections::{BTreeMap, HashSet};
use vd_contracts::SearchSignal::{self, Approximate, Exact, Lexical};
use vd_contracts::{
    ChunkLocation, ChunkPart, DocumentCoverage, DocumentKind, IndexState, SearchHit, SearchResponse, Snippet,
};
use vd_search::*;

/// A hit with the given ranks per signal (rank inside its own response).
fn hit(id: &str, doc: &str, ranks: &[(SearchSignal, u32)], score: f64) -> SearchHit {
    // `matched_by` follows from the ranks, as in a real answer
    let ranks: BTreeMap<SearchSignal, u32> = ranks.iter().copied().collect();
    SearchHit {
        // Merging reads ids, ranks and scores; the other fields are fixed placeholders
        id: id.into(),
        doc_id: doc.into(),
        doc_name: doc.into(),
        doc_kind: DocumentKind::Word,
        location: ChunkLocation::Page { index: 0 },
        part: ChunkPart::Body,
        title: None,
        score,
        matched_by: ranks.keys().copied().collect(),
        ranks,
        snippet: Snippet { text: id.into(), marks: Vec::new(), cut_before: false, cut_after: false },
    }
}

/// A response of one document's hits.
fn response(hits: Vec<SearchHit>) -> SearchResponse {
    SearchResponse {
        query: "renewal".into(),
        // The total equals the hits: nothing was cut inside the document
        total: hits.len() as u64,
        hits,
        offset: 0,
        // No coverage, flags or ignored parts unless a test sets them
        coverage: Vec::new(),
        pending: 0,
        truncated_query: false,
        ignored: Vec::new(),
    }
}

/// The ids of the merged page.
fn ids(merged: &SearchResponse) -> Vec<&str> {
    merged.hits.iter().map(|h| h.id.as_str()).collect()
}

/// The documents of the merged page.
fn names(merged: &SearchResponse) -> Vec<&str> {
    merged.hits.iter().map(|h| h.doc_name.as_str()).collect()
}

// Ported: search-merge.test.ts "[F-SEARCH-25] interleaves the best hit of every document first, by the same fusion rule as one index"
#[test]
fn f_search_25_interleaves_the_best_hit_of_every_document_first() {
    // Each document has a hit found by two signals and a weaker one found by one
    let of = |doc: &str| {
        let first = hit(&format!("{doc}#1"), doc, &[(Exact, 1), (Lexical, 1)], 0.03);
        response(vec![first, hit(&format!("{doc}#2"), doc, &[(Lexical, 2)], 0.01)])
    };
    let merged = merge_search_responses(&[of("a"), of("b")], DEFAULT_MERGE_LIMIT);
    assert_eq!(ids(&merged), ["a#1", "b#1", "a#2", "b#2"]);
    // The second document's best hit is second for each signal
    assert_eq!(merged.hits[1].ranks, BTreeMap::from([(Exact, 2), (Lexical, 2)]));
    assert_eq!(merged.hits[1].matched_by, [Exact, Lexical]);
    assert!(merged.hits[0].score > merged.hits[1].score);
}

// Ported: search-merge.test.ts "[F-SEARCH-25] a hit found by more signals beats one found by fewer, whichever document it is in"
#[test]
fn f_search_25_a_hit_found_by_more_signals_beats_one_found_by_fewer() {
    let a = response(vec![hit("a#1", "a", &[(Lexical, 1)], 0.016)]);
    let b = response(vec![hit("b#1", "b", &[(Exact, 1), (Lexical, 1), (Approximate, 1)], 0.05)]);
    assert_eq!(ids(&merge_search_responses(&[a, b], DEFAULT_MERGE_LIMIT)), ["b#1", "a#1"]);
}

// Ported: search-merge.test.ts "[F-SEARCH-25] ids reused by two responses stay two hits, and the order does not depend on the order of the responses"
#[test]
fn f_search_25_ids_reused_by_two_responses_stay_two_hits() {
    let a = response(vec![hit("p#1", "a", &[(Exact, 1)], 0.02)]);
    let b = response(vec![hit("p#1", "b", &[(Exact, 1)], 0.02)]);
    // Both hits are "p#1", so only the response they came from tells them apart
    let both = HashSet::from(["a", "b"]);
    let ab = merge_search_responses(&[a.clone(), b.clone()], DEFAULT_MERGE_LIMIT);
    assert_eq!(ab.hits.len(), 2);
    assert_eq!(HashSet::from_iter(names(&ab)), both);
    // Deterministic, and swapping the inputs keeps the same pair
    assert_eq!(names(&merge_search_responses(&[a.clone(), b.clone()], DEFAULT_MERGE_LIMIT)), names(&ab));
    assert_eq!(HashSet::from_iter(names(&merge_search_responses(&[b, a], DEFAULT_MERGE_LIMIT))), both);
}

// Ported: search-merge.test.ts "[F-SEARCH-25] cuts the page to the limit, sums the totals, joins coverage, and keeps notes and flags"
#[test]
fn f_search_25_cuts_the_page_sums_totals_joins_coverage_and_keeps_flags() {
    let coverage = |name: &str, state| DocumentCoverage {
        doc_id: name.into(),
        name: name.into(),
        state,
        done: 1,
        total: 2,
        chunks: 3,
        truncated: false,
    };
    // Totals of 5, 1 and 0, with coverage on two answers and pending work on one
    let mut a = response(vec![hit("a#1", "a", &[(Exact, 1)], 1.0), hit("a#2", "a", &[(Exact, 2)], 1.0)]);
    (a.total, a.coverage) = (5, vec![coverage("a", IndexState::Ready)]);
    let mut b = response(vec![hit("b#1", "b", &[(Exact, 1)], 1.0)]);
    (b.coverage, b.pending, b.ignored) = (vec![coverage("b", IndexState::Indexing)], 1, vec!["foo:bar".into()]);
    // "c" has no hit, but its cut-query flag and repeated ignored part still count
    let mut c = response(Vec::new());
    (c.truncated_query, c.ignored) = (true, vec!["foo:bar".into()]);
    // The page is cut to 2 while the total still adds up and "foo:bar" is listed once
    let merged = merge_search_responses(&[a, b, c], 2);
    assert_eq!(merged.hits.len(), 2);
    assert_eq!(merged.total, 6);
    assert_eq!(merged.coverage.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(merged.pending, 1);
    assert!(merged.truncated_query);
    assert_eq!(merged.ignored, ["foo:bar"]);
    assert_eq!(merged.query, "renewal");
}

// Ported: search-merge.test.ts "[F-SEARCH-25] no responses, or a limit of zero, give an empty page"
#[test]
fn f_search_25_no_responses_or_a_limit_of_zero_give_an_empty_page() {
    let none = merge_search_responses(&[], DEFAULT_MERGE_LIMIT);
    assert!(none.hits.is_empty());
    assert_eq!((none.total, none.query.as_str(), none.pending), (0, "", 0));
    // With a limit of zero there is a hit to merge, but none is returned
    let one = response(vec![hit("a#1", "a", &[(Exact, 1)], 1.0)]);
    assert!(merge_search_responses(&[one], 0).hits.is_empty());
}
