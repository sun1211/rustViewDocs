//! `outline` with the real kernel, `documents` and, for a new layout, the real engine.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use serde_json::{Value, json};
use vd_contracts::{
    CancelToken, CivilDateTime, DocId, DocumentEngine, EngineCapabilities, EngineDocument, EngineOpenRequest,
    KindCapabilities, OpenDocuments, OpenLimits, Origin, OutlineItem, OutlineKind,
};
use vd_feature_documents::{Close, DocumentsFeature, Open, OpenParams};
use vd_feature_interaction::InteractionFeature;
use vd_feature_notifications::NotificationsFeature;
use vd_feature_outline::{Load, Outline, OutlineFeature};
use vd_feature_recents::RecentsFeature;
use vd_feature_settings::SettingsFeature;
use vd_feature_view::{Change, ChangeParams, ViewFeature, ViewPatch};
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
        // The features an open needs and the one under test
        let builder = builder.feature(DocumentsFeature::new(limits())).feature(InteractionFeature);
        let builder = builder.feature(SettingsFeature).feature(RecentsFeature).feature(ViewFeature);
        let builder = builder.feature(NotificationsFeature).feature(OutlineFeature);
        let mut app = Self { k: builder.build().unwrap(), doc: DocId(0) };
        app.open();
        app
    }

    /// Opens the file, a second time in a second tab after a close.
    fn open(&mut self) {
        self.run(CommandRequest::of::<Open>(OpenParams { paths: vec!["/a.docx".into()] })).unwrap();
        self.doc = self.k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
    }

    fn run(&mut self, request: CommandRequest) -> Result<Value, CommandError> {
        let outcomes = self.k.run(request).unwrap();
        // Nothing that it caused may go wrong unseen
        for outcome in &outcomes[1..] {
            assert!(outcome.result.is_ok(), "{}: {:?}", outcome.id, outcome.result);
        }
        outcomes[0].result.clone()
    }

    /// Titles and where they lead, without the levels below.
    fn entries(&self) -> Vec<(String, OutlineKind, u32)> {
        let items = self.k.kernel.read().document::<Outline>(self.doc).unwrap().items.clone().unwrap();
        items.iter().map(|item| (item.title.clone(), item.target.kind, item.target.index)).collect()
    }
}

/// A file of the corpus, read by the real engine.
fn real(path: &str) -> impl Fn() -> EngineDocument + Send + Sync + 'static {
    let bytes = std::fs::read(vd_test_support::fixtures().join("corpus").join(path)).unwrap();
    let name = path.rsplit('/').next().unwrap().to_owned();
    move || {
        // Any day will do
        let today = CivilDateTime { year: 2026, month: 1, day: 2, hour: 3, minute: 4, second: 5 };
        let (name, bytes) = (name.clone(), bytes.as_slice().into());
        // A desktop app with its usual limits
        let request = EngineOpenRequest { name, bytes, password: None, limits: limits(), today };
        vd_engine::RustEngine::new().open(request, &CancelToken::default()).unwrap()
    }
}

fn deepest(items: &[OutlineItem]) -> u32 {
    items.iter().map(|item| item.target.index.max(deepest(&item.children))).max().unwrap_or(0)
}

#[test]
fn every_kind_has_its_outline_once_it_is_open() {
    let entry = |title: &str, kind, index| (title.to_owned(), kind, index);
    let one = |title: &str, kind| vec![entry(title, kind, 0)];
    let word = App::with(|| FakePaged::word(2).open());
    assert_eq!(word.entries(), one("Intro", OutlineKind::Page));
    // The other kinds with pages answer through traits of their own
    assert_eq!(App::with(|| FakePaged::pdf(2).open()).entries(), [entry("Bookmark", OutlineKind::Page, 1)]);
    let boards = App::with(|| FakePaged::vector(2).open()).entries();
    assert_eq!(boards.iter().map(|(_, _, index)| *index).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(App::with(|| FakePaged::design(1).open()).entries(), one("Page 1", OutlineKind::Page));
    // Titles and tabs
    let slides = App::with(|| FakeSlides::new(2, &[], &[]).open());
    assert_eq!(slides.entries(), [entry("Slide 1", OutlineKind::Slide, 0), entry("Slide 2", OutlineKind::Slide, 1)]);
    let sheet = App::with(|| FakeSheet::default().open());
    assert_eq!(sheet.entries(), one("Summary", OutlineKind::Sheet));
}

#[test]
fn another_layout_has_another_outline() {
    let mut app = App::with(real("word/Style guide-826717db.docx"));
    let last = |app: &App| {
        let read = app.k.kernel.read();
        let items = read.document::<Outline>(app.doc).unwrap().items.clone().unwrap();
        (items.len(), deepest(&items), read.slice::<OpenDocuments>().unwrap().get(app.doc).unwrap().count)
    };
    // The last heading is on the last of nine pages
    assert_eq!(last(&app), (5, 8, 9));
    // Read like a web page: the same headings, on fewer and longer pages
    let patch = ViewPatch { mode: Some(vd_contracts::WordMode::Web), ..ViewPatch::default() };
    app.run(CommandRequest::of::<Change>(ChangeParams { doc: app.doc, patch })).unwrap();
    let (count, page, pages) = last(&app);
    assert!(count == 5 && page + 1 == pages && pages < 9, "{count} {page} {pages}");
}

#[test]
fn an_outline_of_a_closed_document_is_not_kept() {
    let mut app = App::with(|| FakePaged::word(1).open());
    let old = app.doc;
    // Read again, and closed before the answer is taken
    app.k.kernel.dispatch(CommandRequest::of::<Load>(old), Origin::Ui).unwrap();
    app.k.kernel.dispatch(CommandRequest::of::<Close>(old), Origin::Ui).unwrap();
    assert!(app.k.settle().unwrap().iter().all(|outcome| outcome.result.is_ok()));
    // Asked for by a list that is still on screen
    let refused = app.run(CommandRequest::of::<Load>(old)).unwrap_err();
    assert!(format!("{refused:?}").contains("not-found"), "{refused:?}");
    // The answer of the engine is not for the UI to give
    app.open();
    let forged = CommandRequest::named("outline.loaded", json!({ "doc": app.doc }));
    assert!(app.run(forged).is_err());
    assert_eq!(app.entries().len(), 1);
}
