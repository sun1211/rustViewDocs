//! `find` with the real kernel, `documents`, `view` and `sheet`: typing, stepping, limits and hits nobody can see.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use vd_contracts::{
    ChunkLocation, DocId, EngineCapabilities, EngineDocument, EngineError, FindHit, KindCapabilities, OpenDocuments,
    OpenLimits, Origin, RectPt,
};
use vd_feature_documents::{Close as CloseDocument, DocumentsFeature, Open as OpenFile, OpenParams};
use vd_feature_find::{
    Close, Direction, Find, FindFeature, Found, Open, Query, QueryParams, Start, StartParams, Step, StepParams,
    TYPING_PAUSE,
};
use vd_feature_interaction::InteractionFeature;
use vd_feature_notifications::NotificationsFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_selection::SelectionFeature;
use vd_feature_settings::SettingsFeature;
use vd_feature_sheet::{Look, LookParams, SheetFeature, SheetView};
use vd_feature_view::{View, ViewFeature, Viewport, ViewportParams};
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::{CommandError, CommandRequest};
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::{FakePaged, FakeSheet, FakeSlides};
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};

fn limits() -> OpenLimits {
    limits_for(LimitsProfile::Desktop)
}

struct App {
    k: TestKernel,
    doc: DocId,
}

impl App {
    /// The app with one open file that the engine reads as `open` says.
    fn with(limits: OpenLimits, open: impl Fn() -> EngineDocument + Send + Sync + 'static) -> Self {
        let platform = FakePlatform::default();
        // A valid package; the engine decides what is in it
        let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
        platform.files.add("/a.docx", "a.docx", &file);
        let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
        let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
        let engine = FakeEngine::default().with_capabilities(capabilities).with_open(move |_, _| Ok(open()));
        let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
        // The features an open needs, those that show a hit, and the one under test
        let builder = builder.feature(DocumentsFeature::new(limits)).feature(InteractionFeature);
        let builder = builder.feature(SettingsFeature).feature(RecentsFeature).feature(ViewFeature);
        let builder = builder.feature(NotificationsFeature).feature(SelectionFeature);
        let k = builder.feature(SheetFeature::new(limits)).feature(FindFeature::new(limits)).build().unwrap();
        let mut app = Self { k, doc: DocId(0) };
        app.run(CommandRequest::of::<OpenFile>(OpenParams { paths: vec!["/a.docx".into()] })).unwrap();
        app.doc = app.k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
        app
    }

    fn new(document: &FakePaged) -> Self {
        let document = document.clone();
        Self::with(limits(), move || document.open())
    }

    fn run(&mut self, request: CommandRequest) -> Result<Value, CommandError> {
        let outcomes = self.k.run(request).unwrap();
        // Nothing that it caused may go wrong unseen
        for outcome in &outcomes[1..] {
            let is_picture = outcome.id == "render.plan";
            assert!(is_picture || outcome.result.is_ok(), "{}: {:?}", outcome.id, outcome.result);
        }
        outcomes[0].result.clone()
    }

    fn typed(&mut self, query: &str, match_case: bool) {
        let params = QueryParams { doc: self.doc, query: query.into(), match_case };
        self.run(CommandRequest::of::<Query>(params)).unwrap();
    }

    /// Types and waits for the answer.
    fn search(&mut self, query: &str) {
        self.typed(query, false);
        self.k.advance(TYPING_PAUSE).unwrap();
    }

    fn start(&mut self, query: &str, anchor: ChunkLocation) {
        self.run(CommandRequest::of::<Start>(StartParams { doc: self.doc, query: query.into(), anchor })).unwrap();
    }

    fn step(&mut self, direction: Direction) {
        self.run(CommandRequest::of::<Step>(StepParams { doc: self.doc, direction })).unwrap();
    }

    fn find(&self) -> Find {
        self.k.kernel.read().document::<Find>(self.doc).unwrap().clone()
    }

    /// The number of hits and the one the reader is at.
    fn at(&self) -> (usize, Option<usize>) {
        let find = self.find();
        (find.found.as_ref().map_or(0, |found| found.hits.len()), find.position())
    }

    fn view(&self) -> View {
        self.k.kernel.read().document::<View>(self.doc).unwrap().clone()
    }

    fn sheet(&self) -> SheetView {
        self.k.kernel.read().document::<SheetView>(self.doc).unwrap().clone()
    }

    /// The UI shows the document in a window of 800 × 600.
    fn look(&mut self) {
        let (width, height) = (800.0, 600.0);
        // Nothing was scrolled yet
        let viewport =
            ViewportParams { doc: self.doc, width, height, left: 0.0, top: 0.0, pixel_ratio: 1.0, scroll: 0 };
        self.run(CommandRequest::of::<Viewport>(viewport)).unwrap();
    }
}

/// Pages that say `word` on the second line, except the first page.
fn pages(count: usize) -> FakePaged {
    let page = |index: usize| vec!["Top".into(), if index == 0 { "none".into() } else { "a word".into() }];
    FakePaged::scripted_word((0..count).map(page).collect())
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-05] searches with stepping, wrap-around and clearing"
#[test]
fn stepping_goes_round_and_nothing_found_is_nothing_to_step_to() {
    let mut app = App::new(&pages(3));
    app.look();
    app.search("word");
    // The reader lands on the first hit at once
    assert_eq!((app.at(), app.view().current), ((2, Some(0)), 1));
    app.step(Direction::Next);
    assert_eq!(app.at(), (2, Some(1)));
    app.step(Direction::Next);
    assert_eq!(app.at(), (2, Some(0)));
    app.step(Direction::Previous);
    assert_eq!(app.at(), (2, Some(1)));
    // No hit, no step
    app.search("zzz");
    app.step(Direction::Previous);
    assert_eq!((app.at(), app.find().current().cloned(), app.find().is_without_hits()), ((0, None), None, true));
    // Without a query there is no search, and so no "nothing found"
    app.search("  ");
    assert_eq!((app.at(), app.find().found.is_none(), app.find().is_searching), ((0, None), true, false));
    app.step(Direction::Next);
    assert_eq!(app.find().position(), None);
}

// Ported: $SRC packages/core/test/services/other-services.test.ts "[F-CORE-08] search drops stale results and caps hit counts"
#[test]
fn a_newer_search_replaces_the_older_and_hits_are_capped() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    // The first search ends only when it is cancelled, and then answers all the same
    let document = pages(4).on_find(move |query, cancel| {
        log.lock().unwrap().push(query.to_owned());
        while query == "Top" && !cancel.is_cancelled() {
            std::thread::yield_now();
        }
        Ok(())
    });
    let mut app = App::with(OpenLimits { max_search_results: 2, ..limits() }, move || document.open());
    let query = |query: &str| QueryParams { doc: DocId(1), query: query.into(), match_case: false };
    app.k
        .kernel
        .dispatch(CommandRequest::of::<Query>(QueryParams { doc: app.doc, ..query("Top") }), Origin::Ui)
        .unwrap();
    app.k.platform.clock.advance(TYPING_PAUSE);
    // Reached only when something hangs
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while asked.lock().unwrap().is_empty() {
        assert!(std::time::Instant::now() < end, "the engine was not asked");
        app.k.kernel.pump();
        std::thread::yield_now();
    }
    // Now a newer one
    app.search("word");
    // The hits of the second one, no more than the limit
    let find = app.find();
    let texts: Vec<_> = find.found.as_ref().unwrap().hits.iter().map(text_of).collect();
    assert_eq!((texts, find.is_searching), (vec!["word", "word"], false));
    assert_eq!(*asked.lock().unwrap(), ["Top", "word"]);
}

fn text_of(hit: &FindHit) -> &str {
    match hit {
        FindHit::Paged { text, .. } | FindHit::Cell { text, .. } => text,
    }
}

#[test]
fn the_engine_is_asked_when_the_typing_pauses() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let mut app = App::new(&pages(2).on_find(move |query, _| {
        log.lock().unwrap().push(query.to_owned());
        Ok(())
    }));
    // Each key starts the 150 ms again
    for query in ["w", "wo", "wor"] {
        app.typed(query, false);
        app.k.advance(Duration::from_millis(149)).unwrap();
        assert!(app.find().is_searching);
    }
    assert!(asked.lock().unwrap().is_empty());
    app.k.advance(Duration::from_millis(1)).unwrap();
    assert_eq!((asked.lock().unwrap().clone(), app.at()), (vec!["wor".to_owned()], (1, Some(0))));
    // The option asks again, with the same word
    // No capital in the text
    app.typed("Wor", true);
    app.k.advance(TYPING_PAUSE).unwrap();
    assert_eq!(app.at(), (0, None));
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-14] search does not offer cells in hidden rows, which cannot be shown or selected"
#[test]
fn hidden_cells_are_not_offered() {
    let mut book = FakeSheet::default();
    book.hidden_rows = vec![2];
    // The third row is hidden
    let mut app = App::with(limits(), move || book.clone().open());
    let look = LookParams { doc: app.doc, sheet: 0, ranges: Vec::new(), scale: 1.0 };
    app.run(CommandRequest::of::<Look>(look)).unwrap();
    app.search("Row");
    let find = app.find();
    let rows: Vec<u32> = find.found.as_ref().unwrap().hits.iter().map(row_of).collect();
    // Stepping visits the visible ones, and selects them
    assert_eq!((rows, app.at()), (vec![1, 3], (2, Some(0))));
    assert_eq!((app.sheet().selection.active.row, app.sheet().reveal.number), (1, 1));
    app.step(Direction::Next);
    assert_eq!((app.sheet().selection.active.row, app.sheet().reveal.number), (3, 2));
    // A column without a width hides its cells as well
    let mut book = FakeSheet::default();
    book.col_widths = vec![0.0, 64.0, 64.0];
    let mut app = App::with(limits(), move || book.clone().open());
    app.search("Row");
    assert_eq!(app.at(), (0, None));
}

fn row_of(hit: &FindHit) -> u32 {
    let FindHit::Cell { row, .. } = hit else { panic!("a page in a sheet") };
    *row
}

// Ported: $SRC packages/react/test/react.test.ts "[F-REACT-05] groups paged hits by page and leaves out cell hits"
#[test]
fn hits_are_grouped_by_page() {
    let rect = RectPt { x: 0.0, y: 0.0, w: 1.0, h: 1.0 };
    let paged = |index, text: &str| FindHit::Paged { index, rect, text: text.into() };
    let cell = FindHit::Cell { sheet: 0, row: 0, col: 0, text: "b".into() };
    // Places in the list, so that the current hit can be told from the others
    let found = Found::new(vec![paged(2, "a"), cell, paged(2, "c"), paged(0, "d")]);
    assert_eq!(found.by_page, BTreeMap::from([(0, vec![3]), (2, vec![0, 2])]));
    // Cells are grouped by their sheet
    assert_eq!(found.cells, BTreeMap::from([(0, BTreeSet::from([(0, 0)]))]));
}

#[test]
fn a_hit_is_scrolled_to_in_the_middle_of_its_page() {
    let mut app = App::new(&pages(9));
    app.look();
    // Where the document starts
    let before = app.view().scroll;
    app.search("word");
    // The second line of the second page, at 88 pt: a third of the window above it
    let view = app.view();
    let line = view.layout.pages[1].rect.y + 88.0 * view.zoom * 96.0 / 72.0;
    assert_eq!((view.current, view.scroll.number), (1, before.number + 1));
    assert!((line - view.scroll.top_css - 200.0).abs() < 1.0, "{:?} for {line}", view.scroll);
}

#[test]
fn a_place_found_elsewhere_is_where_stepping_starts() {
    let mut app = App::new(&pages(6));
    app.look();
    app.start("word", ChunkLocation::Page { index: 3 });
    // The page at once, the hits when they come
    assert_eq!((app.view().current, app.find().is_open, app.at()), (3, true, (0, None)));
    app.k.advance(TYPING_PAUSE).unwrap();
    assert_eq!((app.at(), app.view().current), ((5, Some(2)), 3));
    // Used once: the same word typed again starts from the top
    app.search("wor");
    assert_eq!(app.at(), (5, Some(0)));
    // Typing before the search has begun drops the place
    app.start("word", ChunkLocation::Page { index: 3 });
    app.search("wor");
    assert_eq!(app.at(), (5, Some(0)));
    // The option changes nothing about the place
    app.start("word", ChunkLocation::Page { index: 3 });
    app.typed("word", true);
    app.k.advance(TYPING_PAUSE).unwrap();
    assert_eq!(app.at(), (5, Some(2)));
}

#[test]
fn a_place_without_a_word_is_only_shown() {
    let mut app = App::new(&pages(6));
    app.look();
    app.start("", ChunkLocation::Page { index: 4 });
    assert_eq!((app.view().current, app.find().is_open, app.find().is_searching), (4, false, false));
    // A cell on a sheet that is not on screen waits for its tab
    let mut app = App::with(limits(), || FakeSheet::default().open());
    app.start("Row", ChunkLocation::Cell { sheet: 1, row: 2, col: 1 });
    assert_eq!(app.view().sheet, 1);
    let look = LookParams { doc: app.doc, sheet: 1, ranges: Vec::new(), scale: 1.0 };
    app.run(CommandRequest::of::<Look>(look)).unwrap();
    // Selected there
    let active = app.sheet().selection.active;
    assert_eq!((active.row, active.col), (2, 1));
}

#[test]
fn slides_are_searched_too() {
    let slides = || {
        // Slides answer with a trait of their own
        let mut slides = FakeSlides::new(3, &[], &[]);
        slides.text = vec![vec!["one".into()], vec!["two".into()], vec!["two".into()]];
        slides.open()
    };
    let mut app = App::with(limits(), slides);
    app.look();
    app.search("two");
    // The first slide with a hit is shown
    assert_eq!((app.at(), app.view().current), ((2, Some(0)), 1));
}

#[test]
fn closing_the_bar_forgets_the_query_and_keeps_the_option() {
    let mut app = App::new(&pages(3));
    app.run(CommandRequest::of::<Open>(app.doc)).unwrap();
    // With the option on
    app.typed("word", true);
    app.k.advance(TYPING_PAUSE).unwrap();
    assert_eq!((app.find().is_open, app.at()), (true, (2, Some(0))));
    app.run(CommandRequest::of::<Close>(app.doc)).unwrap();
    let find = app.find();
    assert_eq!((find.is_open, find.query.as_str(), find.match_case, find.found), (false, "", true, None));
    // A search that waited for its turn does not come back
    app.typed("word", false);
    app.run(CommandRequest::of::<Close>(app.doc)).unwrap();
    app.k.advance(TYPING_PAUSE).unwrap();
    assert_eq!((app.find().found, app.find().is_searching), (None, false));
}

#[test]
fn another_layout_is_searched_again() {
    let asked = Arc::new(Mutex::new(0));
    let count = asked.clone();
    let mut app = App::new(&pages(3).on_find(move |_, _| {
        *count.lock().unwrap() += 1;
        Ok(())
    }));
    app.search("word");
    // The reader is at the second hit
    app.step(Direction::Next);
    app.run(CommandRequest::named("view.change", json!({ "doc": app.doc, "patch": { "markup": false } }))).unwrap();
    // The old places are gone at once
    assert_eq!((app.at(), app.find().is_searching), ((0, None), true));
    app.k.advance(TYPING_PAUSE).unwrap();
    assert_eq!((app.at(), *asked.lock().unwrap()), ((2, Some(0)), 2));
    // The place it was started from is not used a second time either
    app.start("word", ChunkLocation::Page { index: 2 });
    app.k.advance(TYPING_PAUSE).unwrap();
    assert_eq!(app.at(), (2, Some(1)));
    app.run(CommandRequest::named("view.change", json!({ "doc": app.doc, "patch": { "markup": true } }))).unwrap();
    app.k.advance(TYPING_PAUSE).unwrap();
    assert_eq!((app.at(), *asked.lock().unwrap()), ((2, Some(0)), 4));
    // Without a query there is nothing to search again
    app.run(CommandRequest::of::<Close>(app.doc)).unwrap();
    app.run(CommandRequest::named("view.change", json!({ "doc": app.doc, "patch": { "markup": true } }))).unwrap();
    app.k.advance(TYPING_PAUSE).unwrap();
    assert_eq!(*asked.lock().unwrap(), 4);
}

#[test]
fn a_search_that_fails_or_takes_too_long_is_said() {
    let mut app = App::new(&pages(2).on_find(|query, cancel| {
        // "word" never ends by itself
        while query == "word" && !cancel.is_cancelled() {
            std::thread::yield_now();
        }
        Err(EngineError::CorruptDocument { reason: "text".into() })
    }));
    // This one fails at once
    app.search("Top");
    let find = app.find();
    assert_eq!((find.is_searching, find.failure.unwrap().key.as_str()), (false, "error.corrupt"));
    app.typed("word", false);
    app.k.platform.clock.advance(TYPING_PAUSE);
    app.k.kernel.pump();
    // Not before the limit
    app.k.platform.clock.advance(Duration::from_millis(limits().max_open_millis - 1));
    app.k.kernel.pump();
    assert!(app.find().is_searching);
    app.k.advance(Duration::from_millis(1)).unwrap();
    let find = app.find();
    assert_eq!((find.is_searching, find.failure.unwrap().key.as_str()), (false, "error.timeout"));
}

#[test]
fn a_search_that_ended_is_not_called_late_afterwards() {
    let mut app = App::new(&pages(3));
    app.search("word");
    // The time it could have taken
    app.k.advance(Duration::from_millis(limits().max_open_millis)).unwrap();
    assert_eq!((app.at(), app.find().failure), ((2, Some(0)), None));
}

#[test]
fn a_document_that_closes_leaves_nothing_behind() {
    let asked = Arc::new(Mutex::new(0));
    let count = asked.clone();
    let mut app = App::new(&pages(2).on_find(move |_, _| {
        *count.lock().unwrap() += 1;
        Ok(())
    }));
    // Closed while the typing pauses
    app.typed("word", false);
    app.run(CommandRequest::of::<CloseDocument>(app.doc)).unwrap();
    // The pause passes without it
    let outcomes = app.k.advance(TYPING_PAUSE).unwrap();
    assert!(outcomes.iter().all(|outcome| outcome.result.is_ok()), "{outcomes:?}");
    assert_eq!(*asked.lock().unwrap(), 0);
}

#[test]
fn its_own_steps_are_closed_to_the_ui() {
    let mut app = App::new(&pages(1));
    let doc = app.doc;
    // Every command that only jobs, timers and events may send
    let steps = [
        ("find.run", json!(doc)),
        ("find.done", json!({ "doc": doc })),
        ("find.timedOut", json!(doc)),
        ("find.again", json!(doc)),
        ("find.stop", json!(doc)),
    ];
    // None may succeed
    for (id, params) in steps {
        let result = app.run(CommandRequest::named(id, params));
        assert!(matches!(result, Err(CommandError::Forbidden { .. })), "{id}: {result:?}");
    }
}
