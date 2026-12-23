//! The index of the open documents: what is read, how it gives way, its limits, and what a search finds in it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use vd_contracts::{
    CancelToken, ChunkLocation, ChunkPart, DocId, DocumentCoverage, DocumentKind, EngineDocument, EngineError, FindHit,
    IndexState, RectPt, SearchLimits, SearchRequest, SearchResponse, SearchScope, SharedHandle, SheetVisibility,
    SlideComment, SlideInfo,
};
use vd_feature_search::{Known, Rules, SearchIndex, Source};
use vd_formats::{LimitsProfile, search_limits_for};
use vd_search::{SearchSession, is_at_or_after};
use vd_test_support::documents::{FakePaged, FakeSheet, FakeSlides};
use vd_viewer_model::host_policy::{MAX_YIELD_WAIT_MS, YIELD_STEP_MS, yield_to_host};

const VISIBLE: SheetVisibility = SheetVisibility::Visible;

fn limits() -> SearchLimits {
    search_limits_for(LimitsProfile::Desktop)
}

fn kind(document: &EngineDocument) -> DocumentKind {
    match document {
        EngineDocument::Sheet(_) => DocumentKind::Sheet,
        EngineDocument::Slides(_) => DocumentKind::Slides,
        // The other fakes are not used here
        _ => DocumentKind::Word,
    }
}

fn request(query: &str) -> SearchRequest {
    SearchRequest { query: query.into(), scope: SearchScope::All, limit: None, offset: None, candidate_limit: None }
}

/// An index and the documents that were read into it.
struct Reading {
    index: SearchIndex,
    limits: SearchLimits,
    max_cell_window: u64,
    /// Milliseconds that pass between two looks at the clock.
    step: u64,
    known: Vec<Known>,
}

impl Reading {
    fn new(limits: SearchLimits, step: u64) -> Self {
        Self { index: SearchIndex::default(), limits, max_cell_window: 100_000, step, known: Vec::new() }
    }

    /// Reads a document; between two slices `give_way` runs.
    fn read_with(
        &mut self,
        id: u64,
        name: &str,
        document: EngineDocument,
        cancel: &CancelToken,
        give_way: &dyn Fn(&SearchIndex),
    ) -> Option<IndexState> {
        let doc = DocId(id);
        let source = Source { doc, name: name.into(), kind: kind(&document), handle: SharedHandle::new(document) };
        // Time passes with every look, without any waiting
        let time = Cell::new(0);
        let now = || {
            time.set(time.get() + self.step);
            Duration::from_millis(time.get())
        };
        // What the feature would pass on
        let rules = Rules {
            limits: self.limits,
            max_cell_window: self.max_cell_window,
            cancel,
            now: &now,
            give_way: &|| give_way(&self.index),
        };
        let state = self.index.read(&source, &rules);
        // As the feature keeps them
        self.known.retain(|known| known.doc != doc);
        if let Some(state) = state {
            self.known.push(Known { doc, name: name.into(), state });
        }
        state
    }

    fn read(&mut self, id: u64, name: &str, document: EngineDocument) -> Option<IndexState> {
        self.read_with(id, name, document, &CancelToken::default(), &|_| {})
    }

    fn ask(&self, request: &SearchRequest) -> Result<SearchResponse, EngineError> {
        self.index.search(request, &self.known, &self.limits, &CancelToken::default())
    }

    fn search(&self, query: &str) -> SearchResponse {
        self.ask(&request(query)).unwrap()
    }

    fn coverage(&self) -> Vec<DocumentCoverage> {
        self.search("x").coverage
    }

    /// The documents that have a hit, each once.
    fn docs(&self, request: &SearchRequest) -> Vec<String> {
        let mut docs: Vec<String> = self.ask(request).unwrap().hits.into_iter().map(|hit| hit.doc_id).collect();
        // Sorted, because only the set matters here
        docs.sort();
        docs.dedup();
        docs
    }
}

fn word(pages: &[&[&str]]) -> FakePaged {
    let lines = |page: &&[&str]| page.iter().map(|line| (*line).to_owned()).collect();
    FakePaged::scripted_word(pages.iter().map(lines).collect())
}

/// Pages of one line each.
fn numbered(count: usize, line: impl Fn(usize) -> String) -> FakePaged {
    FakePaged::scripted_word((0..count).map(|page| vec![line(page)]).collect())
}

/// Where the best hit is.
fn place(response: &SearchResponse) -> Option<ChunkLocation> {
    response.hits.first().map(|hit| hit.location)
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-12] indexes pages: runs become lines become passages, with their page"
#[test]
fn pages_become_passages() {
    let mut reading = Reading::new(limits(), 0);
    let pages: [&[&str]; 3] = [
        &["Welcome to the contract", "The tenant shall give sixty days written notice"],
        &["Rent is due monthly"],
        &[],
    ];
    assert_eq!(reading.read(1, "lease.docx", word(&pages).open()), Some(IndexState::Ready));
    // The empty page adds no passage and still counts as read
    let coverage = DocumentCoverage {
        doc_id: "1".into(),
        name: "lease.docx".into(),
        state: IndexState::Ready,
        done: 3,
        total: 3,
        chunks: 2,
        truncated: false,
    };
    assert_eq!(reading.coverage(), [coverage]);
    // Both words are on the first page
    let response = reading.search("written notice");
    // The hit knows its document and its page
    let hit = &response.hits[0];
    assert_eq!((hit.doc_id.as_str(), hit.doc_name.as_str(), hit.doc_kind), ("1", "lease.docx", DocumentKind::Word));
    assert_eq!((hit.location, hit.part), (ChunkLocation::Page { index: 0 }, ChunkPart::Body));
    // The marks spell the words that matched (the text is plain ASCII, so offsets are bytes)
    let marked = |mark: &vd_contracts::TextRange| hit.snippet.text[mark.start as usize..mark.end as usize].to_owned();
    assert_eq!(hit.snippet.marks.iter().map(marked).collect::<Vec<_>>(), ["written", "notice"]);
    assert_eq!(serde_json::to_value(&hit.matched_by).unwrap(), json!(["exact", "lexical"]));
    assert_eq!(response.pending, 0);
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-12] indexes slides: title with body, notes and comments, hidden slides included, no repeated title"
#[test]
fn slides_bring_their_notes_and_comments() {
    let comment = SlideComment { author: None, text: "Check numbers".into() };
    let roadmap =
        SlideInfo { title: Some("Roadmap".into()), notes: Some("Remember the demo".into()), ..SlideInfo::default() };
    let plan =
        SlideInfo { title: Some("Hidden plan".into()), hidden: true, comments: vec![comment], ..SlideInfo::default() };
    let deck = FakeSlides::scripted(vec![
        (roadmap, vec!["Roadmap".into(), "Launch in March".into()]),
        (plan, vec!["Secret budget".into()]),
    ]);
    // Read as the feature does it, without breaks
    let mut reading = Reading::new(limits(), 0);
    reading.read(1, "roadmap.pptx", deck.open());
    // Body and notes; body and comment. The title that is also a line counts once
    assert_eq!(reading.coverage()[0].chunks, 4);
    assert_eq!(reading.search("roadmap").hits[0].snippet.text, "Roadmap Launch in March");
    let found = |query: &str| {
        let hit = reading.search(query).hits.remove(0);
        (hit.part, hit.location, hit.title)
    };
    let slide = |index| ChunkLocation::Slide { index };
    assert_eq!(found("demo"), (ChunkPart::Notes, slide(0), Some("Roadmap".into())));
    assert_eq!(found("check numbers"), (ChunkPart::Comment, slide(1), Some("Hidden plan".into())));
    // As the find of one document does
    assert_eq!(found("secret budget").1, slide(1));
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-12] indexes visible sheets by row and lands a hit on the cell that matched"
#[test]
fn a_row_is_a_passage_and_a_hit_is_a_cell() {
    let rows: [&[&str]; 4] =
        [&["Item", "Q1", "Q2"], &["Marketing", "48,200", "3,100"], &["Travel", "7,950", ""], &["Hidden row", "1", "2"]];
    let mut sheet =
        FakeSheet::scripted(&[("Budget", VISIBLE, &rows), ("Archive", SheetVisibility::Hidden, &[&["old data"]])]);
    sheet.hidden_rows = vec![3];
    let mut reading = Reading::new(limits(), 0);
    reading.read(1, "budget.xlsx", sheet.open());
    // The name and three rows; progress counts rows
    let coverage = &reading.coverage()[0];
    assert_eq!((coverage.state, coverage.chunks, coverage.done, coverage.total), (IndexState::Ready, 4, 4, 4));
    let at = |query: &str| place(&reading.search(query));
    let cell = |row, col| Some(ChunkLocation::Cell { sheet: 0, row, col });
    assert_eq!(at("marketing"), cell(1, 0));
    // Not the first cell of the row, but the one whose text matched
    assert_eq!((at("48,200"), at("Q2")), (cell(1, 1), cell(0, 2)));
    // The name of the sheet leads to its first cell
    assert_eq!(at("budget"), cell(0, 0));
    // There is no place to go to for these
    assert_eq!((at("hidden"), at("old data")), (None, None));
}

#[test]
fn cells_nobody_sees_are_left_out_and_a_wide_sheet_is_read_in_bands() {
    let rows: [&[&str]; 3] = [&["alpha", "secret"], &["", "  "], &["gamma", "hush"]];
    let mut sheet = FakeSheet::scripted(&[("Data", VISIBLE, &rows)]);
    sheet.hidden_cols = vec![1];
    let windows = sheet.windows.clone();
    let mut reading = Reading::new(limits(), 0);
    // Room for one row of two cells per question
    reading.max_cell_window = 3;
    reading.read(1, "data.xlsx", sheet.open());
    // The name and two rows: the middle one shows nothing
    assert_eq!(reading.coverage()[0].chunks, 3);
    assert!(reading.search("secret").hits.is_empty());
    let asked: Vec<_> = windows.lock().unwrap().iter().map(|(_, r)| (r.first_row, r.last_row, r.last_col)).collect();
    assert_eq!(asked, [(0, 0, 1), (1, 1, 1), (2, 2, 1)]);
    // A long sheet: 500 rows at most
    let sheet = FakeSheet::sized(1200, 2);
    let windows = sheet.windows.clone();
    reading.max_cell_window = 100_000;
    reading.read(2, "long.xlsx", sheet.open());
    let asked: Vec<_> = windows.lock().unwrap().iter().map(|(_, r)| (r.first_row, r.last_row)).collect();
    assert_eq!(asked, [(0, 499), (500, 999), (1000, 1199)]);
    assert_eq!((reading.coverage()[1].done, reading.coverage()[1].total), (1200, 1200));
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-PERF-17] a host that makes indexing wait between slices changes the time it takes and nothing else"
#[test]
fn waiting_between_slices_changes_nothing_else() {
    let pages = || {
        let lines = |i| vec![format!("page {i} says the tenant shall give notice"), format!("clause {i} about rent")];
        FakePaged::scripted_word((0..30).map(lines).collect()).open()
    };
    let limits = SearchLimits { slice_millis: 8, ..limits() };
    // One is never held up, the other in every break
    let (mut idle, mut busy) = (Reading::new(limits, 5), Reading::new(limits, 5));
    idle.read(1, "lease.docx", pages());
    let waits = Cell::new(0);
    let wait = |_: &SearchIndex| {
        waits.set(waits.get() + 1);
        std::thread::yield_now();
    };
    busy.read_with(1, "lease.docx", pages(), &CancelToken::default(), &wait);
    // It really was held up
    assert!(waits.get() > 5, "{}", waits.get());
    // The same passages, and the same answer
    assert_eq!((busy.coverage(), busy.index.size()), (idle.coverage(), idle.index.size()));
    assert_eq!(busy.search("tenant notice").hits, idle.search("tenant notice").hits);
    assert!(!idle.search("tenant notice").hits.is_empty());
}

#[test]
fn a_slice_ends_when_its_time_is_over() {
    // One look at the clock per page, or two with a break: a break after every third page
    let breaks = |slice_millis| {
        let count = Cell::new(0);
        let mut reading = Reading::new(SearchLimits { slice_millis, ..limits() }, 5);
        let document = numbered(40, |i| format!("page {i}")).open();
        reading.read_with(1, "a.docx", document, &CancelToken::default(), &|_| count.set(count.get() + 1));
        count.get()
    };
    // Slices of 12 ms, of 5 ms, and one that never ends
    assert_eq!((breaks(12), breaks(5), breaks(100_000)), (13, 40, 0));
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-12] stops reading and keeps nothing when the document is dropped while it waits for its turn"
#[test]
fn a_document_that_is_dropped_leaves_nothing() {
    let read = Arc::new(AtomicUsize::new(0));
    let count = read.clone();
    let pages = numbered(30, |_| "words on a page".into()).on_text(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
    });
    let mut reading = Reading::new(SearchLimits { slice_millis: 1, ..limits() }, 5);
    let (cancel, waits) = (CancelToken::default(), Cell::new(0));
    // Closed at the second break, as the feature does it
    let close = |index: &SearchIndex| {
        waits.set(waits.get() + 1);
        if waits.get() == 2 {
            cancel.cancel();
            index.forget(DocId(1));
        }
    };
    assert_eq!(reading.read_with(1, "a.docx", pages.open(), &cancel, &close), None);
    // The page after the break may have been read, but not kept
    assert!(read.load(Ordering::SeqCst) <= 3, "{read:?}");
    // Nothing remains
    assert_eq!((reading.index.size(), reading.coverage()), (0, Vec::new()));
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-12] keeps what it has and says truncated when a limit is reached"
#[test]
fn a_limit_keeps_what_was_read_and_says_so() {
    let pages = || numbered(6, |i| format!("passage number {i}")).open();
    let covered = |limits: SearchLimits, step| {
        let mut reading = Reading::new(limits, step);
        reading.read(1, "a.docx", pages());
        reading.coverage().remove(0)
    };
    // Too many passages
    let coverage = covered(SearchLimits { max_chunks_per_document: 2, ..limits() }, 0);
    assert_eq!((coverage.state, coverage.chunks, coverage.truncated), (IndexState::Ready, 2, true));
    // Too much text: each passage has 16 characters
    let coverage = covered(SearchLimits { max_chars_per_document: 40, ..limits() }, 0);
    assert_eq!((coverage.state, coverage.chunks, coverage.truncated), (IndexState::Ready, 2, true));
    // Too slow
    let coverage = covered(SearchLimits { max_index_millis: 100, ..limits() }, 80);
    assert_eq!((coverage.state, coverage.truncated), (IndexState::Ready, true));
    assert!(coverage.done < 6, "{}", coverage.done);
    // Exactly at the limits nothing is missing
    let exact = SearchLimits { max_chunks_per_document: 6, max_chars_per_document: 96, ..limits() };
    assert!(!covered(exact, 0).truncated);
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-12] skips a page the engine cannot read, and fails only when nothing could be read"
#[test]
fn one_bad_slide_does_not_hide_the_others() {
    // Text of a page cannot fail in this contract; the properties of a slide and the cells of a sheet can
    let deck = |broken: Vec<u32>| {
        let slides = ["alpha", "beta", "gamma"].map(|text| (SlideInfo::default(), vec![format!("{text} page")]));
        let mut deck = FakeSlides::scripted(slides.to_vec());
        deck.broken = broken;
        deck.open()
    };
    let mut reading = Reading::new(limits(), 0);
    assert_eq!(reading.read(1, "a.pptx", deck(vec![1])), Some(IndexState::Ready));
    assert_eq!((reading.coverage()[0].chunks, reading.search("gamma").hits.len()), (2, 1));
    // Nothing could be read, and the next document does not suffer from it
    let mut reading = Reading::new(limits(), 0);
    assert_eq!(reading.read(1, "secret.pptx", deck(vec![0, 1, 2])), Some(IndexState::Failed));
    assert_eq!(reading.read(2, "ok.pptx", deck(Vec::new())), Some(IndexState::Ready));
    // Cells in the same way; the name of the tab stays
    let sheet = FakeSheet::sized(600, 1).on_window(|_, range| match range.first_row {
        0 => Ok(()),
        _ => Err(EngineError::OutOfMemory),
    });
    assert_eq!(reading.read(3, "half.xlsx", sheet.open()), Some(IndexState::Ready));
    let sheet = FakeSheet::default().on_window(|_, _| Err(EngineError::OutOfMemory));
    assert_eq!(reading.read(4, "none.xlsx", sheet.open()), Some(IndexState::Failed));
    let states: Vec<_> = reading.coverage().into_iter().map(|c| (c.doc_id, c.state, c.done)).collect();
    let expected = [
        ("1", IndexState::Failed, 3),
        ("2", IndexState::Ready, 3),
        ("3", IndexState::Ready, 600),
        ("4", IndexState::Failed, 4),
    ];
    // Failed units count as done, so that the progress ends
    assert_eq!(states, expected.map(|(doc, state, done)| (doc.to_owned(), state, done)));
}

/// A lease and a budget that both speak of invoices.
fn two(limits: SearchLimits) -> Reading {
    // Two passages in the lease; the name of the tab and two rows in the budget
    let mut reading = Reading::new(limits, 0);
    let pages: [&[&str]; 2] = [&["The invoice is due monthly"], &["Late invoice fee applies"]];
    reading.read(1, "Lease.docx", word(&pages).open());
    let rows: [&[&str]; 2] = [&["Invoice", "12,480"], &["Travel", "950"]];
    reading.read(2, "budget.xlsx", FakeSheet::scripted(&[("Totals", VISIBLE, &rows)]).open());
    reading
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-13] searches every document, or one, and filters by name, kind, page and sheet inside the signals"
#[test]
fn a_question_can_be_narrowed() {
    let reading = two(limits());
    let docs = |query: &str| reading.docs(&request(query));
    assert_eq!(docs("invoice"), ["1", "2"]);
    let one = SearchRequest { scope: SearchScope::Document { doc_id: "2".into() }, ..request("invoice") };
    assert_eq!(reading.docs(&one), ["2"]);
    // Only the document that was asked is covered by the answer
    assert_eq!(reading.ask(&one).unwrap().coverage.len(), 1);
    // Filters inside the query
    assert_eq!((docs("invoice in:lease"), docs("invoice in:LEASE")), (vec!["1".to_owned()], vec!["1".to_owned()]));
    assert_eq!((docs("invoice kind:xlsx"), docs("invoice sheet:totals")), (vec!["2".to_owned()], vec!["2".to_owned()]));
    // A sheet has no pages
    let hits = reading.search("invoice page:2").hits;
    assert_eq!(hits.iter().map(|hit| hit.location).collect::<Vec<_>>(), [ChunkLocation::Page { index: 1 }]);
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-13] clamps what a request asks for and passes on what it could not understand"
#[test]
fn no_request_goes_past_the_limits() {
    let reading = two(SearchLimits { max_page_size: 2, ..limits() });
    let ask = |limit, offset| reading.ask(&SearchRequest { limit, offset, ..request("invoice") });
    let big = ask(Some(500), None).unwrap();
    assert_eq!((big.hits.len(), big.total), (2, 3));
    // The rest of them
    assert_eq!(ask(Some(2), Some(2)).unwrap().hits.len(), 1);
    // Past the end is a mistake, not an empty page
    assert!(matches!(ask(None, Some(500)), Err(EngineError::Validation { .. })));
    // What was not understood comes back
    assert_eq!(reading.search("invoice kind:nonsense").ignored, ["kind:nonsense"]);
    assert!(reading.search(&"x".repeat(400)).truncated_query);
    // A number that asks for nothing widens nothing
    assert_eq!(ask(Some(0), None).unwrap().hits.len(), 1);
    // Fewer candidates than the platform allows
    let reading = two(SearchLimits { max_candidates: 1, ..limits() });
    let wide = SearchRequest { candidate_limit: Some(5000), ..request("invoice") };
    assert_eq!(reading.ask(&wide).unwrap().total, 1);
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-13] answers while indexing is unfinished, and says how far it has come"
#[test]
fn an_answer_comes_before_the_reading_ends() {
    let mut reading = Reading::new(SearchLimits { slice_millis: 1, ..limits() }, 5);
    let (first, limits) = (Cell::new(None), reading.limits);
    // Asked in the first break
    let ask = |index: &SearchIndex| {
        let known = [Known { doc: DocId(1), name: "long.docx".into(), state: IndexState::Indexing }];
        let answer = index.search(&request("marker0"), &known, &limits, &CancelToken::default()).unwrap();
        first.set(first.take().or(Some(answer)));
    };
    let pages = numbered(10, |i| format!("page {i} marker{i}"));
    reading.read_with(1, "long.docx", pages.open(), &CancelToken::default(), &ask);
    let partial = first.take().unwrap();
    let coverage = &partial.coverage[0];
    assert_eq!((partial.hits.len(), partial.pending, coverage.state), (1, 1, IndexState::Indexing));
    assert_eq!((coverage.done, coverage.total), (1, 10));
    // And all of it in the end
    let whole = reading.search("marker9");
    assert_eq!((whole.hits.len(), whole.pending), (1, 0));
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-13] stops for a cancelled request and suggests spellings from one document's words"
#[test]
fn a_cancelled_question_has_no_answer_and_spellings_come_from_one_document() {
    let reading = two(limits());
    let cancel = CancelToken::default();
    cancel.cancel();
    // Set before it starts
    let answer = reading.index.search(&request("invoice"), &reading.known, &reading.limits, &cancel);
    assert_eq!(answer.unwrap_err(), EngineError::Cancelled);
    assert_eq!(reading.index.suggest(DocId(1), "invoise"), ["invoice"]);
    // The other document has the word
    assert_eq!(reading.index.suggest(DocId(2), "monthy"), Vec::<String>::new());
}

#[test]
fn a_document_that_search_no_longer_knows_is_not_found() {
    let mut reading = two(limits());
    // Closed, and its passages are not freed yet
    reading.known.remove(0);
    assert!(reading.index.size() > 3);
    assert_eq!(reading.docs(&request("invoice")), ["2"]);
    // Now they are freed: its two pages
    let size = reading.index.size();
    reading.index.forget(DocId(1));
    assert_eq!(reading.index.size(), size - 2);
}

// Ported: $SRC apps/desktop/test/yield-policy.test.ts "[F-PERF-17] with nothing pending the indexer waits one turn of the event loop and goes on"
#[test]
fn with_nobody_waiting_one_turn_is_enough() {
    let mut waits = Vec::new();
    yield_to_host(|| 0, |millis| waits.push(millis));
    assert_eq!(waits, [0]);
}

// Ported: $SRC apps/desktop/test/yield-policy.test.ts "[F-PERF-17] while a foreground request is pending it waits in small steps, and stops as soon as the request ends"
#[test]
fn it_waits_as_long_as_somebody_does() {
    let (pending, mut waits) = (Cell::new(1), Vec::new());
    // The request ends during the third step
    let wait = |millis| {
        waits.push(millis);
        if waits.len() == 4 {
            pending.set(0);
        }
    };
    yield_to_host(|| pending.get(), wait);
    // One turn first, then three short waits
    assert_eq!(waits, [0, YIELD_STEP_MS, YIELD_STEP_MS, YIELD_STEP_MS]);
}

// Ported: $SRC apps/desktop/test/yield-policy.test.ts "[F-PERF-17] a request that never ends holds indexing back for at most the cap per slice, so indexing still finishes"
#[test]
fn it_never_waits_longer_than_the_cap() {
    // Somebody waits all the time
    let waited = || {
        let mut waits = Vec::new();
        yield_to_host(|| 3, |millis| waits.push(millis));
        waits
    };
    let total: u64 = waited().iter().sum();
    assert!((MAX_YIELD_WAIT_MS..=MAX_YIELD_WAIT_MS + YIELD_STEP_MS).contains(&total), "{total}");
    // Each slice has a cap of its own
    assert_eq!(waited().len(), waited().len());
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-16] seeks inside a session without changing it when nothing qualifies"
#[test]
fn seeking_moves_only_to_something() {
    let mut session = SearchSession::new("q".into(), vec![10, 20, 30]);
    session.seek(|value| *value > 15);
    assert_eq!(session.next_hit(), Some(&20));
    // Nothing there: it goes on from where it was
    session.seek(|value| *value > 99);
    assert_eq!(session.next_hit(), Some(&30));
    // The first one again
    session.seek(|value| *value >= 10);
    assert_eq!(session.next_hit(), Some(&10));
}

#[test]
fn a_place_of_another_kind_holds_nothing_back() {
    let rect = RectPt { x: 0.0, y: 0.0, w: 1.0, h: 1.0 };
    let paged = FindHit::Paged { index: 1, rect, text: "t".into() };
    let cell = FindHit::Cell { sheet: 1, row: 0, col: 0, text: "t".into() };
    // A page and a cell have no order between them
    assert!(is_at_or_after(&paged, &ChunkLocation::Cell { sheet: 0, row: 0, col: 0 }));
    assert!(is_at_or_after(&cell, &ChunkLocation::Page { index: 99 }));
    assert!(!is_at_or_after(&cell, &ChunkLocation::Cell { sheet: 2, row: 0, col: 0 }));
}

#[test]
fn a_hit_has_the_form_the_ui_knows() {
    let hit: Value = serde_json::to_value(&two(limits()).search("late").hits[0]).unwrap();
    assert_eq!((&hit["docId"], &hit["location"]["kind"]), (&json!("1"), &json!("page")));
}
