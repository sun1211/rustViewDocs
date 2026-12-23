//! `selection` with the real kernel and `documents`: text by the pointer, cells, and the clipboard.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use vd_contracts::{
    CellRange, DocId, EngineCapabilities, EngineDocument, EngineError, FindHit, KindCapabilities, OpenDocuments,
    OpenLimits, Origin, PageRect, PointPt, Pos, RectPt,
};
use vd_feature_documents::{Close, DocumentsFeature, Open, OpenParams};
use vd_feature_find::{Find, FindFeature, Query, QueryParams, TYPING_PAUSE};
use vd_feature_interaction::InteractionFeature;
use vd_feature_notifications::{Notifications, NotificationsFeature};
use vd_feature_recents::RecentsFeature;
use vd_feature_selection::{
    Cells, CellsParams, Clear, Copy, Place, Selected, Selection, SelectionFeature, Text, TextParams,
};
use vd_feature_settings::SettingsFeature;
use vd_feature_view::ViewFeature;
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
    fn with(open: impl Fn() -> EngineDocument + Send + Sync + 'static) -> Self {
        let platform = FakePlatform::default();
        // A valid package; the engine decides what is in it
        let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
        platform.files.add("/a.docx", "a.docx", &file);
        let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
        let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
        let engine = FakeEngine::default().with_capabilities(capabilities).with_open(move |_, _| Ok(open()));
        let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
        // The features an open needs, those the ported cases use, and the one under test
        let builder = builder.feature(DocumentsFeature::new(limits())).feature(InteractionFeature);
        let builder = builder.feature(SettingsFeature).feature(RecentsFeature).feature(ViewFeature);
        let builder = builder.feature(NotificationsFeature).feature(FindFeature::new(limits()));
        let k = builder.feature(SelectionFeature).build().unwrap();
        let mut app = Self { k, doc: DocId(0) };
        app.run(CommandRequest::of::<Open>(OpenParams { paths: vec!["/a.docx".into()] })).unwrap();
        app.doc = app.k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
        app
    }

    fn new(document: &FakePaged) -> Self {
        let document = document.clone();
        Self::with(move || document.open())
    }

    fn run(&mut self, request: CommandRequest) -> Result<Value, CommandError> {
        let outcomes = self.k.run(request).unwrap();
        // Nothing that it caused may go wrong unseen
        for outcome in &outcomes[1..] {
            assert!(outcome.result.is_ok(), "{}: {:?}", outcome.id, outcome.result);
        }
        outcomes[0].result.clone()
    }

    fn select(&mut self, anchor: Option<Place>, focus: Place) {
        self.run(CommandRequest::of::<Text>(TextParams { doc: self.doc, anchor, focus })).unwrap();
    }

    fn copy(&mut self) {
        self.run(CommandRequest::of::<Copy>(self.doc)).unwrap();
    }

    /// What was put on the clipboard, in order.
    fn copied(&self) -> Vec<String> {
        self.k.platform.clipboard.writes()
    }

    fn selected(&self) -> Selected {
        self.k.kernel.read().document::<Selected>(self.doc).unwrap().clone()
    }

    fn cards(&self) -> Vec<String> {
        let read = self.k.kernel.read();
        read.slice::<Notifications>().unwrap().items.iter().map(|card| card.message.clone()).collect()
    }
}

fn pos(page: u32, run: u32, offset: u32) -> Pos {
    Pos { page, run, offset }
}

fn at(page: u32, run: u32, offset: u32) -> Place {
    Place::At(pos(page, run, offset))
}

fn point(page: u32, x: f64, y: f64) -> Place {
    Place::Point { page, point: PointPt { x, y } }
}

fn text(anchor: Pos, focus: Pos) -> Option<Selection> {
    Some(Selection::Text { anchor, focus })
}

// Ported: $SRC packages/core/test/services/other-services.test.ts "[F-CORE-07] selection copies text and cell ranges to the clipboard"
#[test]
fn selected_text_and_cells_are_copied() {
    let mut app = App::new(&FakePaged::word(1));
    app.select(Some(at(0, 0, 0)), at(0, 0, 4));
    app.copy();
    // The engine says what lies between two characters
    assert_eq!(app.copied(), ["range 0-4"]);
    assert!(app.cards().is_empty());
    // Backwards is the same text with the same highlight
    let forwards = app.selected().rects;
    app.select(Some(at(0, 0, 4)), at(0, 0, 0));
    assert_eq!((forwards[0].rect.w, app.selected().rects), (24.0, forwards));
    // Nothing selected: the clipboard keeps what it has
    app.run(CommandRequest::of::<Clear>(app.doc)).unwrap();
    app.copy();
    assert_eq!((app.selected(), app.copied().len()), (Selected::default(), 1));
    // Cells: one line for each row
    let mut app = App::with(|| FakeSheet::default().open());
    let range = CellRange { first_row: 0, first_col: 0, last_row: 1, last_col: 0 };
    app.run(CommandRequest::of::<Cells>(CellsParams { doc: app.doc, sheet: 0, range })).unwrap();
    assert_eq!(app.selected().selection, Some(Selection::Cells { sheet: 0, range }));
    app.copy();
    assert_eq!((app.copied(), app.cards()), (vec!["Item\nRow 1".to_owned()], vec!["Copied to clipboard".to_owned()]));
}

/// Selects, copies and searches in a document, as the three ported cases do.
fn select_copy_and_find(document: &FakePaged, query: &str) -> Vec<FindHit> {
    let mut app = App::new(document);
    app.select(Some(at(0, 0, 1)), at(0, 0, 4));
    // The highlight is the engine's
    let rect = RectPt { x: 72.0, y: 72.0, w: 18.0, h: 14.0 };
    assert_eq!(*app.selected().rects, [PageRect { page: 0, rect }]);
    app.copy();
    assert_eq!(app.copied(), ["range 1-4"]);
    let query = QueryParams { doc: app.doc, query: query.into(), match_case: false };
    app.run(CommandRequest::of::<Query>(query)).unwrap();
    app.k.advance(TYPING_PAUSE).unwrap();
    // So are the hits
    app.k.kernel.read().document::<Find>(app.doc).unwrap().found.clone().unwrap().hits.clone()
}

fn hit(index: u32, chars: f64, text: &str) -> FindHit {
    FindHit::Paged { index, rect: RectPt { x: 72.0, y: 72.0, w: chars * 6.0, h: 12.0 }, text: text.into() }
}

// Ported: $SRC packages/core/test/services/pdf-kind.test.ts "[F-PDF-17] selects, copies and searches PDF text through the shared page services"
// Outline and links are read by `outline` (P4-13) and `view`
#[test]
fn pdf_text_is_selected_copied_and_found() {
    assert_eq!(select_copy_and_find(&FakePaged::pdf(2), "page 1"), [hit(1, 6.0, "page 1")]);
}

// Ported: $SRC packages/core/test/services/vector-kind.test.ts "[F-VEC-17] selects, copies and searches vector text through the shared page services"
#[test]
fn vector_text_is_selected_copied_and_found() {
    let want = [hit(0, 5.0, "board"), hit(1, 5.0, "board")];
    assert_eq!(select_copy_and_find(&FakePaged::vector(2), "board"), want);
}

// Ported: $SRC packages/core/test/services/design-kind.test.ts "[F-FIG-13] selects, copies and searches design text through the shared page services, and lists the outline"
#[test]
fn design_text_is_selected_copied_and_found() {
    assert_eq!(select_copy_and_find(&FakePaged::design(2), "screen 1"), [hit(1, 8.0, "screen 1")]);
}

#[test]
fn the_pointer_selects_what_is_under_it() {
    // Two lines; a character is 6 pt wide, from 72 pt on
    let mut app = App::new(&FakePaged::scripted_word(vec![vec!["first line".into(), "second".into()]]));
    app.select(Some(point(0, 84.0, 75.0)), point(0, 84.0, 75.0));
    assert_eq!(app.selected().selection, text(pos(0, 0, 2), pos(0, 0, 2)));
    // The drag keeps the place where it began, also when it goes back over it
    app.select(None, point(0, 91.0, 91.0));
    assert_eq!(app.selected().selection, text(pos(0, 0, 2), pos(0, 1, 3)));
    app.select(None, point(0, 72.0, 75.0));
    assert_eq!(app.selected().selection, text(pos(0, 0, 2), pos(0, 0, 0)));
    app.copy();
    // From the first to the last character, in the order of the text
    assert_eq!(app.copied(), ["range 0-2"]);
    // A new one begins elsewhere
    app.select(Some(at(0, 1, 1)), at(0, 1, 2));
    assert_eq!(app.selected().selection, text(pos(0, 1, 1), pos(0, 1, 2)));
}

#[test]
fn a_drag_that_overtakes_the_engine_still_begins_where_the_pointer_went_down() {
    let mut app = App::new(&FakePaged::scripted_word(vec![vec!["first line".into()]]));
    let doc = app.doc;
    // As the UI sends it
    let send = |anchor, focus| CommandRequest::of::<Text>(TextParams { doc, anchor, focus });
    // Three moves within one frame: the later ones replace the question about the first
    let inbox = app.k.kernel.inbox();
    inbox.post(send(Some(point(0, 78.0, 75.0)), point(0, 78.0, 75.0)), Origin::Ui);
    inbox.post(send(None, point(0, 90.0, 75.0)), Origin::Ui);
    inbox.post(send(None, point(0, 102.0, 75.0)), Origin::Ui);
    app.k.settle().unwrap();
    assert_eq!(app.selected().selection, text(pos(0, 0, 1), pos(0, 0, 5)));
}

#[test]
fn a_page_without_text_leaves_the_selection() {
    // The second page is empty
    let mut app = App::new(&FakePaged::scripted_word(vec![vec!["text".into()], Vec::new()]));
    app.select(Some(at(0, 0, 0)), at(0, 0, 3));
    let before = app.selected();
    // Over the empty page nothing changes, and back on the first the drag goes on
    app.select(None, point(1, 100.0, 100.0));
    assert_eq!(app.selected(), before);
    app.select(None, point(0, 78.0, 75.0));
    assert_eq!(app.selected().selection, text(pos(0, 0, 0), pos(0, 0, 1)));
}

#[test]
fn slides_select_by_their_lines() {
    let mut app = App::with(|| {
        let mut slides = FakeSlides::new(2, &[], &[]);
        slides.text = vec![vec!["Title".into(), "Point".into()]];
        slides.open()
    });
    // Backwards from the second line into the first: both lines are highlighted and copied
    app.select(Some(point(0, 84.0, 91.0)), point(0, 90.0, 75.0));
    assert_eq!(app.selected().selection, text(pos(0, 1, 2), pos(0, 0, 3)));
    let rects: Vec<RectPt> = app.selected().rects.iter().map(|page| page.rect).collect();
    let rect = |x, y, w| RectPt { x, y, w, h: 12.0 };
    assert_eq!(rects, [rect(90.0, 72.0, 12.0), rect(72.0, 88.0, 12.0)]);
    app.copy();
    assert_eq!(app.copied(), ["le\nPo"]);
    // Between two characters lies nothing: the clipboard stays
    app.select(Some(at(0, 0, 1)), at(0, 0, 1));
    app.copy();
    assert_eq!(app.copied().len(), 1);
}

#[test]
fn another_layout_drops_selected_text_and_keeps_cells() {
    let mut app = App::new(&FakePaged::word(1));
    app.select(Some(at(0, 0, 0)), at(0, 0, 4));
    app.run(CommandRequest::named("view.change", json!({ "doc": app.doc, "patch": { "markup": false } }))).unwrap();
    assert_eq!(app.selected(), Selected::default());
    // A drag that goes on begins anew: the old place is another character now
    app.select(None, at(0, 0, 2));
    assert_eq!(app.selected().selection, text(pos(0, 0, 2), pos(0, 0, 2)));
    // The cells of a recalculated sheet are where they were
    let mut app = App::with(|| FakeSheet::default().open());
    let range = CellRange { first_row: 0, first_col: 0, last_row: 1, last_col: 1 };
    app.run(CommandRequest::of::<Cells>(CellsParams { doc: app.doc, sheet: 0, range })).unwrap();
    let refresh = json!({ "doc": app.doc, "is_stale": true });
    app.k.kernel.dispatch(CommandRequest::named("documents.refresh", refresh), Origin::Command).unwrap();
    app.k.settle().unwrap();
    assert_eq!(app.selected().selection, Some(Selection::Cells { sheet: 0, range }));
}

#[test]
fn a_selection_too_large_to_copy_is_said() {
    let refuse = |_, _| Err(EngineError::Limit { limit: "maxCellWindow".into(), value: Some(9), max: Some(5) });
    let book = FakeSheet::default().on_window(refuse);
    let mut app = App::with(move || book.clone().open());
    // A whole sheet
    let range = CellRange { first_row: 0, first_col: 0, last_row: 1_048_575, last_col: 16_383 };
    app.run(CommandRequest::of::<Cells>(CellsParams { doc: app.doc, sheet: 0, range })).unwrap();
    app.copy();
    // Nothing is copied, and the message names the limit
    assert!(app.copied().is_empty());
    let cards = app.cards();
    assert!(cards.len() == 1 && cards[0].contains('5'), "{cards:?}");
}

#[test]
fn a_real_workbook_refuses_more_cells_than_a_window_may_have() {
    use vd_contracts::{CancelToken, CivilDateTime, DocumentEngine, EngineOpenRequest};
    let bytes = std::fs::read(vd_test_support::fixtures().join("corpus/sheet/a-0a07c2f1.xlsx")).unwrap();
    // The limit of the real engine, not one of a script
    let mut app = App::with(move || {
        let today = CivilDateTime { year: 2026, month: 1, day: 2, hour: 3, minute: 4, second: 5 };
        let name = "a.xlsx".into();
        let request =
            EngineOpenRequest { name, bytes: bytes.as_slice().into(), password: None, limits: limits(), today };
        vd_engine::RustEngine::new().open(request, &CancelToken::default()).unwrap()
    });
    // A whole sheet
    let range = CellRange { first_row: 0, first_col: 0, last_row: 1_048_575, last_col: 16_383 };
    app.run(CommandRequest::of::<Cells>(CellsParams { doc: app.doc, sheet: 0, range })).unwrap();
    app.copy();
    assert_eq!((app.copied().len(), app.cards().len()), (0, 1));
}

#[test]
fn text_that_is_copied_is_in_no_log_line() {
    // The log takes the parameters of a completion as they are written
    let params = serde_json::to_string(&json!({ "is_cells": true })).unwrap();
    let mut app = App::new(&FakePaged::word(1));
    app.select(Some(at(0, 0, 0)), at(0, 0, 4));
    let outcomes = app.k.run(CommandRequest::of::<Copy>(app.doc)).unwrap();
    // Neither what a command answers nor its name holds the text
    assert!(outcomes.iter().any(|outcome| outcome.id == "selection.copied"));
    assert!(outcomes.iter().all(|outcome| !format!("{outcome:?}").contains("range 0-4")), "{params}");
}

#[test]
fn a_document_that_closes_while_the_engine_looks_selects_nothing() {
    let begun = Arc::new(AtomicBool::new(false));
    let gate = Arc::new(Mutex::new(()));
    let (flag, wait) = (begun.clone(), gate.clone());
    // A search holds the document while the pointer goes down
    let document = FakePaged::word(1).on_find(move |_, _| {
        flag.store(true, Ordering::SeqCst);
        drop(wait.lock().unwrap());
        Ok(())
    });
    let mut app = App::new(&document);
    // Held until everything was asked for
    let held = gate.lock().unwrap();
    let query = QueryParams { doc: app.doc, query: "page".into(), match_case: false };
    app.k.kernel.dispatch(CommandRequest::of::<Query>(query), Origin::Ui).unwrap();
    app.k.platform.clock.advance(TYPING_PAUSE);
    // Reached only when something hangs
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !begun.load(Ordering::SeqCst) {
        assert!(std::time::Instant::now() < end, "the engine was not asked");
        app.k.kernel.pump();
        std::thread::yield_now();
    }
    let params = TextParams { doc: app.doc, anchor: Some(at(0, 0, 0)), focus: at(0, 0, 1) };
    app.k.kernel.dispatch(CommandRequest::of::<Text>(params), Origin::Ui).unwrap();
    app.k.kernel.dispatch(CommandRequest::of::<Close>(app.doc), Origin::Ui).unwrap();
    drop(held);
    // Nothing of it fails
    let outcomes = app.k.settle().unwrap();
    assert!(outcomes.iter().all(|outcome| outcome.result.is_ok()), "{outcomes:?}");
    assert_eq!(app.k.kernel.read().document::<Selected>(app.doc), None);
}

#[test]
fn its_own_steps_are_closed_to_the_ui() {
    let mut app = App::new(&FakePaged::word(1));
    let doc = app.doc;
    // Every command that only jobs and events may send
    let steps = [
        ("selection.found", json!({ "doc": doc })),
        ("selection.copied", json!({ "is_cells": true })),
        ("selection.revised", json!(doc)),
    ];
    // None may succeed
    for (id, params) in steps {
        let result = app.run(CommandRequest::named(id, params));
        assert!(matches!(result, Err(CommandError::Forbidden { .. })), "{id}: {result:?}");
    }
}
