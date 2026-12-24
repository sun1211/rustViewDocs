//! `links` with the real kernel, `documents`, the dialogs and the features a link leads to.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use serde_json::{Value, json};
use vd_contracts::{
    DocId, EngineCapabilities, EngineDocument, KindCapabilities, LinkTarget, OpenDocuments, OpenLimits, Origin,
    ShowAction,
};
use vd_feature_documents::{Close, DocumentsFeature, Open, OpenParams};
use vd_feature_interaction::{Answer, AnswerParams, Dialog, DialogAnswer, Dialogs, InteractionFeature};
use vd_feature_links::{Activate, ActivateParams, LinksFeature, Trust};
use vd_feature_notifications::{Notifications, NotificationsFeature};
use vd_feature_recents::RecentsFeature;
use vd_feature_render::RenderFeature;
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
        let builder = builder.feature(NotificationsFeature).feature(SheetFeature::new(limits())).feature(LinksFeature);
        let builder = builder.feature(RenderFeature::new(limits())).feature(SelectionFeature);
        let mut app = Self { k: builder.build().unwrap(), doc: DocId(0) };
        app.open();
        app
    }

    /// Opens the file, a second time in a second tab after a close.
    fn open(&mut self) {
        self.run(CommandRequest::of::<Open>(OpenParams { paths: vec!["/a.docx".into()] })).unwrap();
        self.doc = self.k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
    }

    fn close(&mut self) {
        self.run(CommandRequest::of::<Close>(self.doc)).unwrap();
    }

    fn run(&mut self, request: CommandRequest) -> Result<Value, CommandError> {
        let outcomes = self.k.run(request).unwrap();
        // Nothing that it caused may go wrong unseen
        for outcome in &outcomes[1..] {
            assert!(outcome.result.is_ok(), "{}: {:?}", outcome.id, outcome.result);
        }
        outcomes[0].result.clone()
    }

    fn activate(&mut self, target: LinkTarget) {
        self.run(CommandRequest::of::<Activate>(ActivateParams { doc: self.doc, target })).unwrap();
    }

    fn url(&mut self, url: &str) {
        self.activate(LinkTarget::Url { url: url.into() });
    }

    /// The address the user is asked about.
    fn asked(&self) -> Option<String> {
        let read = self.k.kernel.read();
        // The oldest question is the one on screen
        match read.slice::<Dialogs>().unwrap().current() {
            Some((_, Dialog::ExternalLink { url })) => Some(url.clone()),
            other => {
                // No other question comes up here
                assert!(other.is_none(), "{other:?}");
                None
            }
        }
    }

    fn answer(&mut self, answer: Option<bool>) {
        let id = self.k.kernel.read().slice::<Dialogs>().unwrap().current().unwrap().0.to_owned();
        let answer = answer.map(DialogAnswer::Yes);
        self.run(CommandRequest::of::<Answer>(AnswerParams { id, answer })).unwrap();
    }

    fn opened(&self) -> Vec<String> {
        self.k.platform.links.opened()
    }

    /// The page the reader ends up at, once the UI has scrolled where it was told to.
    fn page(&mut self) -> u32 {
        let top = self.k.kernel.read().document::<View>(self.doc).unwrap().scroll.top_css;
        self.scroll(top);
        self.k.kernel.read().document::<View>(self.doc).unwrap().current
    }

    /// The first frame: the page view knows the size of its window.
    fn look(&mut self) {
        self.scroll(0.0);
    }

    fn scroll(&mut self, top: f64) {
        let params =
            ViewportParams { doc: self.doc, width: 800.0, height: 600.0, left: 0.0, top, pixel_ratio: 1.0, scroll: 0 };
        self.run(CommandRequest::of::<Viewport>(params)).unwrap();
    }

    /// The last notice.
    fn said(&self) -> Option<String> {
        let read = self.k.kernel.read();
        read.slice::<Notifications>().unwrap().items.last().map(|card| card.message.clone())
    }
}

const BLOCKED: &str = "This kind of link is blocked.";
const DEAD: &str = "That link doesn't lead anywhere in this document.";

fn bookmark(name: &str) -> LinkTarget {
    LinkTarget::Bookmark { name: name.into() }
}

// Ported: $SRC packages/core/test/services/other-services.test.ts "[F-CORE-04] links: confirm external, block bad schemes, navigate internal, trust per document"
#[test]
fn links_ask_block_navigate_and_can_be_trusted() {
    let mut app = App::with(|| FakeSlides::new(4, &[], &[]).open());
    app.look();
    // The user declines, by a button and by Esc
    app.url("https://a.b");
    assert_eq!((app.asked().as_deref(), app.opened().len()), (Some("https://a.b"), 0));
    app.answer(Some(false));
    app.url("https://a.b");
    app.answer(None);
    assert_eq!((app.asked(), app.opened().len(), app.said()), (None, 0, None));
    // Blocked without a question
    app.url("javascript:1");
    assert_eq!((app.asked(), app.said().as_deref()), (None, Some(BLOCKED)));
    // Trusted: no more questions, and still no other schemes
    app.run(CommandRequest::of::<Trust>(app.doc)).unwrap();
    app.url("https://a.b");
    app.url("file:///c:/windows");
    assert_eq!((app.asked(), app.opened()), (None, vec!["https://a.b".to_owned()]));
    // Inside the document
    app.activate(LinkTarget::Slide { slide: 2 });
    assert_eq!(app.page(), 2);
    app.activate(bookmark("nope"));
    assert_eq!(app.said().as_deref(), Some(DEAD));
    // The trust ends with the document
    app.close();
    app.open();
    app.url("https://a.b");
    assert_eq!((app.asked().is_some(), app.opened().len()), (true, 1));
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-09] applies the link policy to internal and external links"
#[test]
fn the_policy_applies_to_internal_and_external_links() {
    let mut app = App::with(|| FakePaged::word(4).open());
    app.look();
    app.activate(LinkTarget::Page { page: 2 });
    assert_eq!((app.page(), app.said()), (2, None));
    // A dead one leaves the page
    app.activate(bookmark("missing"));
    assert_eq!((app.page(), app.said().as_deref()), (2, Some(DEAD)));
    app.url("javascript:alert(1)");
    assert_eq!((app.said().as_deref(), app.asked()), (Some(BLOCKED), None));
    // A heading of this name is the bookmark; "#name" is one too
    app.activate(bookmark("Intro"));
    assert_eq!(app.page(), 0);
    app.activate(LinkTarget::Page { page: 3 });
    app.url("#Intro");
    assert_eq!(app.page(), 0);
    // Outside: after the user said so
    app.url(" https://example.com/x ");
    assert_eq!((app.asked().as_deref(), app.opened().len()), (Some("https://example.com/x"), 0));
    app.answer(Some(true));
    assert_eq!((app.asked(), app.opened()), (None, vec!["https://example.com/x".to_owned()]));
}

// Ported: $SRC packages/core/test/services/pdf-kind.test.ts "[F-PDF-18] activates links: a web link asks for confirmation, a page link navigates"
#[test]
fn links_of_a_pdf_follow_the_same_policy() {
    let mut app = App::with(|| FakePaged::pdf(3).open());
    app.look();
    app.activate(LinkTarget::Page { page: 1 });
    assert_eq!(app.page(), 1);
    // Only http, https and mailto are ever opened
    app.url("javascript:alert(1)");
    assert_eq!((app.said().as_deref(), app.asked()), (Some(BLOCKED), None));
    // Mail asks like the web does
    app.url("mailto:a@b.c");
    app.answer(Some(true));
    assert_eq!(app.opened(), ["mailto:a@b.c"]);
}

#[test]
fn a_link_of_a_closed_document_does_nothing() {
    let mut app = App::with(|| FakePaged::word(4).open());
    let old = app.doc;
    // Closed while the question is on screen
    app.url("https://a.b");
    app.close();
    app.answer(Some(true));
    assert_eq!(app.opened(), Vec::<String>::new());
    // Closed before the click arrives, for every way a link can go
    let targets = [
        LinkTarget::Url { url: "https://a.b".into() },
        LinkTarget::Url { url: "javascript:1".into() },
        LinkTarget::Page { page: 1 },
        bookmark("Intro"),
    ];
    for target in targets {
        app.run(CommandRequest::of::<Activate>(ActivateParams { doc: old, target })).unwrap();
    }
    assert_eq!((app.asked(), app.opened().len(), app.said()), (None, 0, None));
    // Closed while the engine looks for the bookmark
    app.open();
    let find = CommandRequest::of::<Activate>(ActivateParams { doc: app.doc, target: bookmark("nope") });
    app.k.kernel.dispatch(find, Origin::Ui).unwrap();
    app.k.kernel.dispatch(CommandRequest::of::<Close>(app.doc), Origin::Ui).unwrap();
    assert!(app.k.settle().unwrap().iter().all(|outcome| outcome.result.is_ok()));
    assert_eq!(app.said(), None);
}

#[test]
fn a_cell_link_goes_to_its_sheet_and_cell() {
    let mut app = App::with(|| FakeSheet::default().open());
    let names: Vec<String> =
        app.k.kernel.read().slice::<OpenDocuments>().unwrap().list[0].sheets.iter().map(|s| s.name.clone()).collect();
    let show = |app: &mut App, sheet: u32| {
        app.run(CommandRequest::of::<Look>(LookParams { doc: app.doc, sheet, ranges: Vec::new(), scale: 1.0 }))
            .unwrap();
        let read = app.k.kernel.read();
        let cell = read.document::<SheetView>(app.doc).unwrap().selection.active;
        (cell.row, cell.col)
    };
    // The first tab is on screen
    show(&mut app, 0);
    let cell = |sheet: &str, reference: &str| LinkTarget::Cell { sheet: sheet.into(), reference: reference.into() };
    app.activate(cell(&names[1], "C5"));
    let tab = app.k.kernel.read().document::<View>(app.doc).unwrap().sheet;
    assert_eq!((tab, show(&mut app, 1)), (1, (4, 2)));
    // A sheet that is not in the file stands for the first
    app.activate(cell("Gone", "B2"));
    assert_eq!(show(&mut app, 0), (1, 1));
    // Not a cell
    app.activate(cell(&names[0], "?"));
    assert_eq!((show(&mut app, 0), app.said().as_deref()), ((1, 1), Some(DEAD)));
}

#[test]
fn a_place_that_the_kind_does_not_have_changes_nothing() {
    let cell = LinkTarget::Cell { sheet: "Summary".into(), reference: "B2".into() };
    // Pages have no cells and no show, but a slide counts as a page
    let mut word = App::with(|| FakePaged::word(4).open());
    word.look();
    word.activate(LinkTarget::Slide { slide: 1 });
    assert_eq!(word.page(), 1);
    word.activate(cell.clone());
    word.activate(LinkTarget::Action { action: ShowAction::Next });
    assert_eq!((word.page(), word.said()), (1, None));
    // Slides have no pages
    let mut slides = App::with(|| FakeSlides::new(4, &[], &[]).open());
    slides.look();
    slides.activate(LinkTarget::Page { page: 2 });
    slides.activate(cell);
    assert_eq!((slides.page(), slides.said()), (0, None));
    // Sheets have neither
    let mut sheet = App::with(|| FakeSheet::default().open());
    sheet.activate(LinkTarget::Page { page: 1 });
    sheet.activate(LinkTarget::Slide { slide: 1 });
    assert_eq!(sheet.said(), None);
}

#[test]
fn only_a_question_can_be_answered() {
    let mut app = App::with(|| FakePaged::word(1).open());
    let answer = json!({ "doc": app.doc, "url": "https://a.b", "answer": true });
    let steps = [("links.answered", answer), ("links.found", json!({ "doc": app.doc, "page": 0 }))];
    // The UI cannot say yes to a question that was never asked
    for (id, params) in steps {
        assert!(app.run(CommandRequest::named(id, params)).is_err(), "{id}");
    }
    assert_eq!(app.opened().len(), 0);
    // An answer about an address that the policy blocks opens nothing either
    let reply = json!({ "command": "links.answered", "params": { "doc": app.doc, "url": "file:///c:/x" } });
    let ask = json!({ "dialog": { "kind": "external-link", "url": "file:///c:/x" }, "reply": reply });
    app.run(CommandRequest::named("interaction.ask", ask)).unwrap();
    app.answer(Some(true));
    assert_eq!(app.opened().len(), 0);
}
