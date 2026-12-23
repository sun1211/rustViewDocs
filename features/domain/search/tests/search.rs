//! `search` with the real kernel, `documents`, `view` and `find`: when documents are read, questions, more, spellings.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use vd_contracts::{
    ChunkLocation, DocId, DocumentRevised, EngineCapabilities, EngineDocument, FindHit, IndexState, KindCapabilities,
    OpenDocuments, OpenLimits, Origin, SharedHandle, SheetVisibility, SlideInfo, WordMode,
};
use vd_feature_documents::{Close as CloseDocument, DocumentsFeature, Open as OpenFile, OpenParams};
use vd_feature_find::{
    Close as CloseFind, Direction, Find, FindFeature, Query, QueryParams, Start, StartParams, Step, StepParams,
};
use vd_feature_interaction::InteractionFeature;
use vd_feature_notifications::NotificationsFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_search::{
    Ask, AskParams, Close, More, PAGE_SIZE, Prepare, Search, SearchFeature, Suggest, SuggestParams, Suggestions,
    TYPING_PAUSE,
};
use vd_feature_selection::SelectionFeature;
use vd_feature_settings::SettingsFeature;
use vd_feature_sheet::SheetFeature;
use vd_feature_view::{Change, ChangeParams, ViewFeature, ViewPatch};
use vd_formats::{LimitsProfile, limits_for, search_limits_for};
use vd_kernel::{Command, CommandError, CommandRequest, Ctx, Feature, InstallError, Installer, JobKey};
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::{FakePaged, FakeSheet, FakeSlides};
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};

fn limits() -> OpenLimits {
    limits_for(LimitsProfile::Desktop)
}

struct App {
    k: TestKernel,
    platform: FakePlatform,
}

/// What the engine makes of a file, by its name.
type Make = Arc<dyn Fn(&str) -> EngineDocument + Send + Sync>;

impl App {
    fn new(make: Make) -> Self {
        let platform = FakePlatform::default();
        // A valid package; the engine decides what is in it
        let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
        for name in ["lease.docx", "budget.docx", "deck.docx"] {
            platform.files.add(&format!("/{name}"), name, &file);
        }
        let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
        let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
        let engine = FakeEngine::default();
        let engine = engine.with_capabilities(capabilities).with_open(move |request, _| Ok(make(&request.name)));
        let builder = TestKernelBuilder::default().platform(platform.clone()).engine(Arc::new(engine));
        // The features an open needs, `find` beside search, and the one under test
        let builder = builder.feature(DocumentsFeature::new(limits())).feature(InteractionFeature);
        let builder = builder.feature(SettingsFeature).feature(RecentsFeature).feature(ViewFeature);
        let builder = builder.feature(NotificationsFeature).feature(SelectionFeature);
        let builder = builder.feature(SheetFeature::new(limits())).feature(FindFeature::new(limits()));
        // With the limits of the desktop
        let search = SearchFeature::new(search_limits_for(LimitsProfile::Desktop), &limits());
        Self { k: builder.feature(search).feature(Layouts).build().unwrap(), platform }
    }

    fn run<C: Command>(&mut self, params: C::Params) -> Result<(), CommandError> {
        let outcomes = self.k.run(CommandRequest::of::<C>(params)).unwrap();
        // Nothing that it caused may go wrong unseen
        for outcome in &outcomes[1..] {
            let is_picture = outcome.id == "render.plan";
            assert!(is_picture || outcome.result.is_ok(), "{}: {:?}", outcome.id, outcome.result);
        }
        outcomes[0].result.clone().map(drop)
    }

    /// Sent without waiting for what it causes.
    fn send<C: Command>(&mut self, params: C::Params) {
        self.k.kernel.dispatch(CommandRequest::of::<C>(params), Origin::Ui).unwrap();
    }

    fn open(&mut self, name: &str) -> DocId {
        self.run::<OpenFile>(OpenParams { paths: vec![format!("/{name}")] }).unwrap();
        self.k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap()
    }

    fn state(&self) -> Search {
        self.k.kernel.read().slice::<Search>().unwrap().clone()
    }

    fn states(&self) -> Vec<IndexState> {
        self.state().documents.iter().map(|known| known.state).collect()
    }

    /// Asks and waits for the answer.
    fn ask(&mut self, query: &str, doc: Option<DocId>) {
        self.run::<Ask>(AskParams { query: query.into(), doc }).unwrap();
        self.k.advance(TYPING_PAUSE).unwrap();
    }

    /// The names of the documents with a hit, each once.
    fn names(&self) -> Vec<String> {
        let answer = self.state().answer.unwrap();
        let mut names: Vec<String> = answer.hits.iter().map(|hit| hit.doc_name.clone()).collect();
        // Sorted, because only the set matters here
        names.sort();
        names.dedup();
        names
    }

    fn suggestions(&self, doc: DocId) -> Vec<String> {
        self.k.kernel.read().document::<Suggestions>(doc).unwrap().words.to_vec()
    }

    fn find(&self, doc: DocId) -> Find {
        self.k.kernel.read().document::<Find>(doc).unwrap().clone()
    }
}

/// Says that a document was laid out again, at a moment that the test chooses.
struct Layouts;

struct LaidOut;

impl Command for LaidOut {
    const ID: &'static str = "test.laidOut";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        ctx.emit(DocumentRevised(doc));
        Ok(())
    }
}

impl Feature for Layouts {
    fn id(&self) -> &'static str {
        "test"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        installer.command::<LaidOut>()
    }
}

/// Waits for something that another thread does; a defect ends the test and does not hang it.
fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    // As long as the kernel has to settle
    let end = Instant::now() + Duration::from_secs(20);
    while !is_so() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::yield_now();
    }
}

fn lease() -> FakePaged {
    FakePaged::scripted_word(vec![vec!["The invoice is due monthly".into()], vec!["Late fee".into()]])
}

/// A lease of two pages, a workbook and a deck, all with an invoice; the texts that were read are counted.
fn office(read: Arc<AtomicUsize>) -> Make {
    Arc::new(move |name| {
        let read = read.clone();
        // One row, so that the hit is in its first cell
        let rows: [&[&str]; 1] = [&["Invoice", "12,480"]];
        let slide = SlideInfo { title: Some("Plan".into()), ..SlideInfo::default() };
        match name {
            "budget.docx" => FakeSheet::scripted(&[("Totals", SheetVisibility::Visible, &rows)]).open(),
            "deck.docx" => FakeSlides::scripted(vec![(slide, vec!["Invoice review".into()])]).open(),
            // The lease
            _ => {
                let count = move |_| {
                    read.fetch_add(1, Ordering::SeqCst);
                };
                lease().on_text(count).open()
            }
        }
    })
}

/// Pages that wait until the gate opens.
fn gated(pages: usize, gate: Arc<AtomicBool>) -> Make {
    // A page for each number
    let lines: Vec<Vec<String>> = (0..pages).map(|page| vec![format!("invoice {page}")]).collect();
    Arc::new(move |_| {
        let gate = gate.clone();
        // Reading stops at the first page until the test lets it go on
        let wait = move |_| {
            while !gate.load(Ordering::SeqCst) {
                std::thread::yield_now();
            }
        };
        FakePaged::scripted_word(lines.clone()).on_text(wait).open()
    })
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-14] starts quiet, indexes on first use and reports progress through the snapshot"
#[test]
fn nothing_is_read_before_search_is_used() {
    let read = Arc::new(AtomicUsize::new(0));
    let mut app = App::new(office(read.clone()));
    app.open("lease.docx");
    app.open("budget.docx");
    // Quiet
    assert_eq!((app.state().pending(), app.state().revision, read.load(Ordering::SeqCst)), (0, 0, 0));
    app.send::<Prepare>(());
    let during = app.state();
    assert_eq!(during.pending(), 2);
    app.k.settle().unwrap();
    // The number moved, so whoever watches it knows
    assert_eq!(app.state().pending(), 0);
    assert!(app.state().revision > during.revision);
    app.ask("invoice", None);
    assert_eq!(app.names(), ["budget.docx", "lease.docx"]);
    let answer = app.state().answer.unwrap();
    assert!(answer.coverage.iter().all(|covered| covered.state == IndexState::Ready));
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-12] works in slices, reports its states in order, and yields between slices"
#[test]
fn documents_are_read_one_after_the_other() {
    let gate = Arc::new(AtomicBool::new(false));
    let mut app = App::new(gated(40, gate.clone()));
    app.open("lease.docx");
    app.open("budget.docx");
    app.send::<Prepare>(());
    // One at a time; breaks between slices are counted in `a_slice_ends_when_its_time_is_over`
    assert_eq!(app.states(), [IndexState::Indexing, IndexState::Pending]);
    // Also when search is used again meanwhile
    app.send::<Prepare>(());
    assert_eq!(app.states(), [IndexState::Indexing, IndexState::Pending]);
    // Now both can be read
    gate.store(true, Ordering::SeqCst);
    app.k.settle().unwrap();
    assert_eq!(app.states(), [IndexState::Ready, IndexState::Ready]);
    app.ask("invoice", None);
    let answer = app.state().answer.unwrap();
    assert_eq!(answer.coverage.iter().map(|covered| covered.done).collect::<Vec<_>>(), [40, 40]);
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-14] drops a closed document's passages and indexes documents opened later by itself"
#[test]
fn documents_come_and_go() {
    let mut app = App::new(office(Arc::default()));
    let lease = app.open("lease.docx");
    app.open("budget.docx");
    app.run::<Prepare>(()).unwrap();
    let before = app.state().passages();
    app.run::<CloseDocument>(lease).unwrap();
    // Two pages less
    assert_eq!(app.state().passages(), before - 2);
    app.ask("invoice", None);
    assert_eq!(app.names(), ["budget.docx"]);
    // Search is in use: a new document is read without being asked for, and the answer grows
    app.open("deck.docx");
    app.k.advance(TYPING_PAUSE).unwrap();
    assert_eq!(app.names(), ["budget.docx", "deck.docx"]);
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-14] reads a Word document again when its layout changes, and not before"
#[test]
fn another_layout_is_read_again() {
    let read = Arc::new(AtomicUsize::new(0));
    let mut app = App::new(office(read.clone()));
    let doc = app.open("lease.docx");
    app.run::<Prepare>(()).unwrap();
    assert_eq!(read.load(Ordering::SeqCst), 2);
    // Nothing new
    app.run::<Prepare>(()).unwrap();
    assert_eq!(read.load(Ordering::SeqCst), 2);
    let patch = ViewPatch { mode: Some(WordMode::Web), ..ViewPatch::default() };
    app.run::<Change>(ChangeParams { doc, patch }).unwrap();
    assert_eq!((read.load(Ordering::SeqCst), app.states()), (4, vec![IndexState::Ready]));
    // Once each, not beside the old ones
    assert_eq!(app.state().passages(), 2);
    app.ask("late fee", None);
    assert_eq!(app.state().answer.unwrap().hits[0].location, ChunkLocation::Page { index: 1 });
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-12] shares one run per revision and replaces the old text when the revision changes"
#[test]
fn a_document_is_read_once_until_its_text_changes() {
    let read = Arc::new(AtomicUsize::new(0));
    let (count, gate) = (read.clone(), Arc::new(AtomicBool::new(false)));
    let wait = gate.clone();
    let make = move |_: &str| {
        let (count, wait) = (count.clone(), wait.clone());
        let page = FakePaged::scripted_word(vec![vec!["old wording".into()]]);
        // Counts, then waits for the test
        let run = move |_| {
            count.fetch_add(1, Ordering::SeqCst);
            while !wait.load(Ordering::SeqCst) {
                std::thread::yield_now();
            }
        };
        page.on_text(run).open()
    };
    let mut app = App::new(Arc::new(make));
    let doc = app.open("lease.docx");
    // Asked for twice while the first reading is under way
    app.send::<Prepare>(());
    app.send::<Prepare>(());
    gate.store(true, Ordering::SeqCst);
    app.k.settle().unwrap();
    assert_eq!(read.load(Ordering::SeqCst), 1);
    // A new layout: read again, and the old passages are replaced
    let patch = ViewPatch { mode: Some(WordMode::Web), ..ViewPatch::default() };
    app.run::<Change>(ChangeParams { doc, patch }).unwrap();
    assert_eq!((read.load(Ordering::SeqCst), app.state().passages()), (2, 1));
    // Found once
    app.ask("old wording", None);
    assert_eq!(app.state().answer.unwrap().hits.len(), 1);
}

#[test]
fn a_document_that_closes_while_it_is_read_leaves_nothing() {
    let gate = Arc::new(AtomicBool::new(false));
    let mut app = App::new(gated(30, gate.clone()));
    let first = app.open("lease.docx");
    app.open("budget.docx");
    app.send::<Prepare>(());
    app.send::<CloseDocument>(first);
    // The close has reached search, while the engine still reads
    // The memory is given back while the engine is still busy with the page
    until("freed", || app.k.kernel.pump().outcomes.iter().any(|outcome| outcome.id == "search.freed"));
    gate.store(true, Ordering::SeqCst);
    app.k.settle().unwrap();
    // The next in line had its turn, and only it is kept
    assert_eq!((app.states(), app.state().passages()), (vec![IndexState::Ready], 30));
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-14] validates the scope, honours cancellation, suggests spellings and keeps queries out of the log"
#[test]
fn a_question_is_checked_and_never_logged() {
    let mut app = App::new(office(Arc::default()));
    let doc = app.open("lease.docx");
    // Not open
    let ask = AskParams { query: "invoice".into(), doc: Some(DocId(99)) };
    let refused = app.run::<Ask>(ask).unwrap_err();
    assert!(format!("{refused:?}").contains("not-found"), "{refused:?}");
    app.ask("invoice", Some(doc));
    assert_eq!(app.names(), ["lease.docx"]);
    // A newer question gives up the one before
    app.run::<Ask>(AskParams { query: "nothing".into(), doc: None }).unwrap();
    app.ask("zzsecretquery invoice", None);
    assert_eq!(app.state().answer.unwrap().query, "zzsecretquery invoice");
    // Spellings
    app.run::<Suggest>(SuggestParams { doc, query: "invoise".into() }).unwrap();
    assert_eq!(app.suggestions(doc), ["invoice"]);
    let refused = app.run::<Suggest>(SuggestParams { doc: DocId(99), query: "x".into() }).unwrap_err();
    assert!(format!("{refused:?}").contains("not-found"), "{refused:?}");
    // Neither the words of the reader nor those of the document
    let log = format!("{:?}", app.platform.log.lines());
    assert!(["zzsecret", "monthly", "invoi"].iter().all(|word| !log.contains(word)), "{log}");
}

#[test]
fn spellings_come_when_the_document_has_been_read() {
    let gate = Arc::new(AtomicBool::new(false));
    let mut app = App::new(gated(3, gate.clone()));
    let doc = app.open("lease.docx");
    // The first use of search: no word is known yet
    app.send::<Suggest>(SuggestParams { doc, query: "invoise".into() });
    let key = JobKey(format!("search.suggest/{}", doc.0));
    until("an answer without words", || {
        app.k.kernel.pump();
        app.k.kernel.progress(&key).is_none()
    });
    assert!(app.suggestions(doc).is_empty());
    gate.store(true, Ordering::SeqCst);
    app.k.settle().unwrap();
    assert_eq!(app.suggestions(doc), ["invoice"]);
    // Something was found after all
    app.run::<Suggest>(SuggestParams { doc, query: String::new() }).unwrap();
    assert!(app.suggestions(doc).is_empty());
}

#[test]
fn typing_waits_for_a_pause_and_an_empty_question_is_none() {
    let mut app = App::new(office(Arc::default()));
    app.open("lease.docx");
    app.run::<Prepare>(()).unwrap();
    app.run::<Ask>(AskParams { query: "invoice".into(), doc: None }).unwrap();
    app.k.advance(TYPING_PAUSE - Duration::from_millis(1)).unwrap();
    assert_eq!((app.state().is_searching, app.state().answer.is_none()), (true, true));
    app.k.advance(Duration::from_millis(1)).unwrap();
    assert_eq!((app.state().is_searching, app.names()), (false, vec!["lease.docx".to_owned()]));
    // The old answer stays while the next is on its way
    app.run::<Ask>(AskParams { query: "late".into(), doc: None }).unwrap();
    assert!(app.state().is_searching && app.state().answer.is_some());
    // Emptied before the pause was over
    app.ask("  ", None);
    let state = app.state();
    assert!(state.asked.is_none() && state.answer.is_none() && !state.is_searching);
    // Closed the same way; the index stays
    app.run::<Ask>(AskParams { query: "late".into(), doc: None }).unwrap();
    app.run::<Close>(()).unwrap();
    app.k.advance(TYPING_PAUSE).unwrap();
    assert!(app.state().answer.is_none() && !app.state().is_searching);
    assert_eq!(app.state().passages(), 2);
}

#[test]
fn an_answer_grows_with_the_index_and_on_request() {
    let gate = Arc::new(AtomicBool::new(true));
    let mut app = App::new(gated(130, gate));
    let first = app.open("lease.docx");
    app.open("budget.docx");
    app.ask("invoice", None);
    let shown = |app: &App| app.state().answer.unwrap().hits.len();
    assert_eq!((shown(&app), app.state().can_show_more()), (PAGE_SIZE as usize, true));
    // Twenty more
    app.run::<More>(()).unwrap();
    app.k.advance(TYPING_PAUSE).unwrap();
    assert_eq!(shown(&app), 40);
    // The same question again keeps them, another starts from the top
    app.ask("invoice", None);
    assert_eq!(shown(&app), 40);
    app.ask("invoice", Some(first));
    assert_eq!(shown(&app), 20);
    // No further than 200
    app.ask("invoice", None);
    for _ in 0..12 {
        app.run::<More>(()).unwrap();
    }
    app.k.advance(TYPING_PAUSE).unwrap();
    assert_eq!(app.state().asked.clone().unwrap().limit, 200);
    assert!(!app.state().can_show_more());
}

#[test]
fn no_more_than_200_are_offered_even_when_there_are() {
    // Each of the three ways of searching finds other pages first: the words side by side, both words, near words
    let page = |index: usize| match index % 3 {
        0 => format!("late fee {}", "and many other words of no interest ".repeat(8)),
        1 => "fee late".to_owned(),
        _ => "latte feee".to_owned(),
    };
    let lines: Vec<Vec<String>> = (0..360).map(|index| vec![page(index)]).collect();
    let mut app = App::new(Arc::new(move |_| FakePaged::scripted_word(lines.clone()).open()));
    app.open("lease.docx");
    app.ask("late fee", None);
    (0..12).for_each(|_| app.run::<More>(()).unwrap());
    app.k.advance(TYPING_PAUSE).unwrap();
    // There are more, but they are not offered
    let answer = app.state().answer.unwrap();
    assert!(answer.total > 200, "{}", answer.total);
    assert_eq!((answer.hits.len(), app.state().can_show_more()), (200, false));
}

#[test]
fn a_reading_that_is_out_of_date_does_not_count() {
    // Each document has a gate of its own, and the readings are counted
    let gates = [Arc::new(AtomicBool::new(true)), Arc::new(AtomicBool::new(false))];
    let reads = [Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0))];
    let (waits, counts) = (gates.clone(), reads.clone());
    let make = move |name: &str| {
        let which = usize::from(name == "budget.docx");
        let (wait, count) = (waits[which].clone(), counts[which].clone());
        let run = move |_| {
            count.fetch_add(1, Ordering::SeqCst);
            while !wait.load(Ordering::SeqCst) {
                std::thread::yield_now();
            }
        };
        FakePaged::word(1).on_text(run).open()
    };
    let mut app = App::new(Arc::new(make));
    let first = app.open("lease.docx");
    app.run::<Prepare>(()).unwrap();
    // The first one is read; the second is held at its page
    app.send::<OpenFile>(OpenParams { paths: vec!["/budget.docx".into()] });
    until("the second is read", || {
        app.k.kernel.pump();
        reads[1].load(Ordering::SeqCst) == 1
    });
    let second = app.k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
    // Both are laid out again. The first is next in line, and held this time
    gates[0].store(false, Ordering::SeqCst);
    for doc in [first, second] {
        app.send::<LaidOut>(doc);
        app.k.kernel.pump();
    }
    // The old reading of the second ends, or was given up
    gates[1].store(true, Ordering::SeqCst);
    let key = JobKey(format!("search.read/{}", second.0));
    until("the old reading is over", || {
        app.k.kernel.pump();
        app.k.kernel.progress(&key).is_none()
    });
    assert_eq!(app.states(), [IndexState::Indexing, IndexState::Pending]);
    gates[0].store(true, Ordering::SeqCst);
    app.k.settle().unwrap();
    // Twice each: the old text did not pass for the new one
    assert_eq!(reads.map(|count| count.load(Ordering::SeqCst)), [2, 2]);
}

#[test]
fn a_question_about_a_document_that_closes_has_failed() {
    let mut app = App::new(office(Arc::default()));
    let lease = app.open("lease.docx");
    app.open("budget.docx");
    app.ask("invoice", Some(lease));
    // The other one has the word too
    assert_eq!(app.names(), ["lease.docx"]);
    app.run::<CloseDocument>(lease).unwrap();
    app.k.advance(TYPING_PAUSE).unwrap();
    // Its old hits lead nowhere
    let state = app.state();
    assert!(state.has_failed && state.answer.is_none() && !state.is_searching);
    // The next question starts afresh
    app.ask("invoice", None);
    assert!(!app.state().has_failed);
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-14] leaves the existing in-document find untouched"
#[test]
fn the_find_of_one_document_is_as_before() {
    let mut app = App::new(Arc::new(|_| FakePaged::scripted_word(vec![vec!["hello".into()]]).open()));
    let doc = app.open("lease.docx");
    app.run::<Query>(QueryParams { doc, query: "hello".into(), match_case: false }).unwrap();
    app.k.advance(vd_feature_find::TYPING_PAUSE).unwrap();
    let hits = |app: &App| app.find(doc).found.as_ref().map_or(0, |found| found.hits.len());
    assert_eq!((hits(&app), app.find(doc).position()), (1, Some(0)));
    // The only hit follows itself
    app.run::<Step>(StepParams { doc, direction: Direction::Next }).unwrap();
    assert_eq!(app.find(doc).position(), Some(0));
    app.run::<CloseFind>(doc).unwrap();
    assert_eq!(hits(&app), 0);
    // It does not start the index
    assert!(app.state().documents.is_empty());
}

/// Starts a find at a place and returns the hit it is at.
fn start(app: &mut App, doc: DocId, anchor: Option<ChunkLocation>) -> FindHit {
    // Always a new search
    app.run::<CloseFind>(doc).unwrap();
    // With a place as from the palette, without one as typed
    match anchor {
        Some(anchor) => app.run::<Start>(StartParams { doc, query: "term".into(), anchor }).unwrap(),
        None => app.run::<Query>(QueryParams { doc, query: "term".into(), match_case: false }).unwrap(),
    }
    app.k.advance(vd_feature_find::TYPING_PAUSE).unwrap();
    current(app, doc)
}

fn current(app: &App, doc: DocId) -> FindHit {
    let find = app.find(doc);
    find.found.as_ref().unwrap().hits[find.position().unwrap()].clone()
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-16] starts stepping at the first hit on or after the anchor, and wraps like any find"
#[test]
fn a_find_starts_at_its_place_and_goes_round() {
    // Hits on the pages 0, 2 and 4
    let page = |index| vec![if index % 2 == 0 { "term".to_owned() } else { "other".to_owned() }];
    let mut app = App::new(Arc::new(move |_| FakePaged::scripted_word((0..5).map(page).collect()).open()));
    let doc = app.open("lease.docx");
    let index = |hit: FindHit| match hit {
        FindHit::Paged { index, .. } => index,
        FindHit::Cell { .. } => panic!("a cell"),
    };
    assert_eq!(index(start(&mut app, doc, Some(ChunkLocation::Page { index: 3 }))), 4);
    app.run::<Step>(StepParams { doc, direction: Direction::Next }).unwrap();
    assert_eq!(index(current(&app, doc)), 0);
    // A page with a hit is its own start; slides count like pages
    assert_eq!(index(start(&mut app, doc, Some(ChunkLocation::Slide { index: 2 }))), 2);
    // After the last one, and without a place
    assert_eq!(index(start(&mut app, doc, Some(ChunkLocation::Page { index: 9 }))), 0);
    assert_eq!(index(start(&mut app, doc, None)), 0);
}

// Ported: $SRC packages/core/test/services/search-services.test.ts "[F-SEARCH-16] orders cell hits by sheet, row and column, and lets a cell anchor ignore paged hits"
#[test]
fn cells_come_by_sheet_row_and_column() {
    // Hits in (0,1,2), (0,3,0) and (1,0,0)
    let first: [&[&str]; 4] = [&["a"], &["b", "c", "term"], &["d"], &["term"]];
    let make = move |_: &str| {
        FakeSheet::scripted(&[
            ("One", SheetVisibility::Visible, &first),
            ("Two", SheetVisibility::Visible, &[&["term"]]),
        ])
        .open()
    };
    let mut app = App::new(Arc::new(make));
    let doc = app.open("budget.docx");
    let mut at = |sheet, row, col| match start(&mut app, doc, Some(ChunkLocation::Cell { sheet, row, col })) {
        FindHit::Cell { sheet, row, col, .. } => (sheet, row, col),
        FindHit::Paged { .. } => panic!("a page"),
    };
    assert_eq!(at(0, 2, 0), (0, 3, 0));
    // The same row: a column at or after the place counts, one before it does not
    assert_eq!((at(0, 1, 2), at(0, 1, 3)), ((0, 1, 2), (0, 3, 0)));
    // The next sheet; other kinds of places are in `a_place_of_another_kind_holds_nothing_back`
    assert_eq!(at(0, 4, 0), (1, 0, 0));
}

#[test]
fn reading_gives_way_to_a_page_that_is_waited_for() {
    // The first page is read only when somebody else waits for the document
    let order = Arc::new(Mutex::new(Vec::new()));
    let (log, gate) = (order.clone(), Arc::new(AtomicBool::new(false)));
    let wait = gate.clone();
    let make = move |_: &str| {
        let (log, wait) = (log.clone(), wait.clone());
        let run = move |page| {
            log.lock().unwrap().push(format!("page {page}"));
            while !wait.load(Ordering::SeqCst) {
                std::thread::yield_now();
            }
        };
        FakePaged::word(3).on_text(run).open()
    };
    let mut app = App::new(Arc::new(make));
    let doc = app.open("lease.docx");
    let handle = app.k.kernel.read().slice::<OpenDocuments>().unwrap().get(doc).unwrap().handle.clone();
    // The indexer takes the document and stops in the first page
    app.send::<Prepare>(());
    until("the first page", || !order.lock().unwrap().is_empty());
    // The clock says that the slice is over
    app.platform.clock.advance(Duration::from_secs(1));
    // Four in line, and each comes back at once: one that only queues up would get in between
    let read = |log: Arc<Mutex<Vec<String>>>, handle: SharedHandle| {
        std::thread::spawn(move || {
            for _ in 0..2 {
                let document = handle.lock();
                // A page takes its time; the others are in line meanwhile
                std::thread::sleep(Duration::from_millis(3));
                log.lock().unwrap().push("reader".into());
                drop(document);
            }
        })
    };
    let readers: Vec<_> = (0..4).map(|_| read(order.clone(), handle.clone())).collect();
    until("all of them wait", || handle.waiting() == 4);
    gate.store(true, Ordering::SeqCst);
    readers.into_iter().for_each(|reader| reader.join().unwrap());
    app.k.settle().unwrap();
    // Not after the whole document, and not between two of its pages
    let order = order.lock().unwrap();
    assert!(order[1..9].iter().all(|entry| entry == "reader"), "{order:?}");
    assert_eq!((order[0].as_str(), order[9].as_str(), order[10].as_str()), ("page 0", "page 1", "page 2"));
    assert_eq!(handle.waiting(), 0);
}
