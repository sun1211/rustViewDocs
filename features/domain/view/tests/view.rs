//! `view` with the real kernel, `documents` and `render`, and a UI that reports its viewport as the app does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use vd_contracts::{
    CancelToken, CivilDateTime, DocId, DocumentEngine, EngineCapabilities, EngineDocument, EngineError,
    EngineOpenRequest, KindCapabilities, OpenDocument, OpenDocuments, OpenLimits, PageLayoutMode, PaperTheme, PdfView,
    Picture, PictureItem, SizePt, WordMode,
};
use vd_feature_documents::{Close, DocumentsFeature, Open, OpenParams, Reload};
use vd_feature_interaction::InteractionFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_render::{Pictures, RenderFeature};
use vd_feature_settings::SettingsFeature;
use vd_feature_view::{
    Change, ChangeParams, GoTo, GoToParams, MAX_BASE_SIDE, Panels, PanelsPatch, Sheet, SheetParams, SidebarTab, View,
    ViewFeature, ViewPatch, Viewport, ViewportParams, ZOOM_SETTLE, Zoom, ZoomChange, ZoomParams,
};
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::{CommandError, CommandRequest};
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::{FakePaged, FakeSheet, FakeSlides};
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};
use vd_viewer_model::fit::FitMode;

fn limits() -> OpenLimits {
    limits_for(LimitsProfile::Desktop)
}

struct App {
    k: TestKernel,
    doc: DocId,
}

impl App {
    /// The app with one open file that the engine reads as `open` says; no frame was drawn yet.
    fn with(open: impl Fn() -> EngineDocument + Send + Sync + 'static) -> Self {
        let platform = FakePlatform::default();
        // A valid package; the engine decides what is in it
        let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
        platform.files.add("/a.docx", "a.docx", &file);
        let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
        let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
        let engine = FakeEngine::default().with_capabilities(capabilities).with_open(move |_, _| Ok(open()));
        let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
        // The features an open needs, the one that draws, and the one under test
        let builder = builder.feature(DocumentsFeature::new(limits())).feature(InteractionFeature);
        let builder = builder.feature(SettingsFeature).feature(RecentsFeature).feature(RenderFeature::new(limits()));
        let k = builder.feature(ViewFeature).build().unwrap();
        let mut app = Self { k, doc: DocId(0) };
        app.open();
        app
    }

    fn new(document: &FakePaged) -> Self {
        let document = document.clone();
        Self::with(move || document.open())
    }

    /// `new`, seen in a window of 800 × 600 on a plain screen.
    fn seen(document: &FakePaged) -> Self {
        let mut app = Self::new(document);
        app.look(0.0);
        app
    }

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

    fn viewport(&self, top: f64) -> ViewportParams {
        // A list that has answered every scroll so far
        let scroll = self.k.kernel.read().document::<View>(self.doc).map_or(0, |view| view.scroll.number);
        ViewportParams { doc: self.doc, width: 800.0, height: 600.0, left: 0.0, top, pixel_ratio: 1.0, scroll }
    }

    /// The UI draws a frame at this scroll position.
    fn look(&mut self, top: f64) {
        let viewport = self.viewport(top);
        self.run(CommandRequest::of::<Viewport>(viewport)).unwrap();
    }

    fn zoom(&mut self, change: ZoomChange) {
        self.run(CommandRequest::of::<Zoom>(ZoomParams { doc: self.doc, change })).unwrap();
    }

    fn go_to(&mut self, page: u32) {
        let params = GoToParams { doc: self.doc, page, offset_pt: None, is_smooth: false };
        self.run(CommandRequest::of::<GoTo>(params)).unwrap();
    }

    fn change(&mut self, patch: ViewPatch) -> Result<Value, CommandError> {
        self.run(CommandRequest::of::<Change>(ChangeParams { doc: self.doc, patch }))
    }

    fn view(&self) -> View {
        self.k.kernel.read().document::<View>(self.doc).unwrap().clone()
    }

    fn document(&self) -> Arc<OpenDocument> {
        self.k.kernel.read().slice::<OpenDocuments>().unwrap().get(self.doc).unwrap().clone()
    }

    fn picture(&self, item: &PictureItem) -> Option<Arc<Picture>> {
        self.k.kernel.read().slice::<Pictures>().unwrap().get(&self.document(), item).cloned()
    }

    /// The pages that are wanted, and whether each is on screen.
    fn wanted(&self) -> Vec<(u32, bool)> {
        self.view().pictures.iter().map(|item| (item.index, item.is_visible)).collect()
    }
}

fn paper(paper: PaperTheme) -> ViewPatch {
    ViewPatch { paper: Some(paper), ..ViewPatch::default() }
}

// Ported: $SRC packages/react/test/react.test.ts "[F-REACT-02] starts Word fitted to width, Slides fitted to the page and sheets at 100%"
#[test]
fn each_kind_starts_with_its_own_fit() {
    let mut app = App::seen(&FakePaged::word(3));
    // 800 px less a margin of 16 on both sides, for a page of 612 points
    let fitted = 768.0 / (612.0 * 96.0 / 72.0);
    assert_eq!(app.view().fit, FitMode::Width);
    assert!((app.view().zoom - fitted).abs() < 1e-9, "{}", app.view().zoom);
    // The other kinds need no window to have a fit
    assert_eq!(App::new(&FakePaged::pdf(1)).view().fit, FitMode::Width);
    assert_eq!(App::new(&FakePaged::vector(1)).view().fit, FitMode::Page);
    assert_eq!(App::with(|| FakeSlides::new(3, &[], &[]).open()).view().fit, FitMode::Page);
    let sheet = App::with(|| FakeSheet::default().open()).view();
    assert_eq!((sheet.fit, sheet.zoom), (FitMode::None, 1.0));
    // A step of the zoom takes the fit off and starts from what is shown
    app.zoom(ZoomChange::To(1.0));
    app.zoom(ZoomChange::In);
    assert_eq!((app.view().fit, app.view().zoom), (FitMode::None, 1.25));
    app.zoom(ZoomChange::Out);
    app.zoom(ZoomChange::Out);
    assert_eq!(app.view().zoom, 0.75);
    app.zoom(ZoomChange::Fit(FitMode::Width));
    assert!((app.view().zoom - fitted).abs() < 1e-9);
}

// Ported: $SRC packages/react/test/react.test.ts "[F-REACT-02] keeps state per document and forgets closed ones"
#[test]
fn each_document_has_a_state_of_its_own() {
    let mut app = App::seen(&FakePaged::word(9));
    let first = app.doc;
    app.go_to(4);
    app.open();
    app.zoom(ZoomChange::To(2.0));
    // What is done to one does not touch the other
    assert_eq!((app.view().current, app.view().zoom), (0, 2.0));
    let read = app.k.kernel.read();
    let kept = read.document::<View>(first).unwrap();
    assert_eq!((kept.current, kept.fit), (4, FitMode::Width));
    app.run(CommandRequest::of::<Close>(first)).unwrap();
    assert!(app.k.kernel.read().document::<View>(first).is_none());
    // A frame of the closed one that comes late is refused, not a crash
    let late = ViewportParams { doc: first, ..app.viewport(0.0) };
    assert!(app.run(CommandRequest::of::<Viewport>(late)).is_err());
}

// Ported: $SRC packages/core/test/services/other-services.test.ts "[F-WORD-19] view service pushes Word views to the engine and invalidates pixels"
#[test]
fn a_change_of_paper_reaches_the_engine_and_the_pixels() {
    let word = FakePaged::word(3);
    let mut app = App::seen(&word);
    let item = app.view().pictures[0];
    let before = app.picture(&item).unwrap();
    // Told once when it opened
    assert_eq!(word.recorded.word_views().len(), 1);
    app.change(paper(PaperTheme::Dark)).unwrap();
    let views = word.recorded.word_views();
    assert_eq!((views.len(), views[1].paper), (2, PaperTheme::Dark));
    assert_eq!(app.document().view.unwrap().paper, PaperTheme::Dark);
    assert!(!Arc::ptr_eq(&before, &app.picture(&item).unwrap()));
    // The zoom has an end
    app.zoom(ZoomChange::To(100.0));
    assert_eq!(app.view().zoom, 8.0);
}

/// Opens with the light paper, changes it, and compares pixels and what the engine was told.
fn only_the_paper_is_sent(document: &FakePaged, to: PaperTheme) {
    let mut app = App::seen(document);
    assert_eq!(document.recorded.papers(), [PdfView { paper: PaperTheme::Light }]);
    // The page on screen
    let item = app.view().pictures[0];
    let before = app.picture(&item).unwrap();
    // Markup means nothing here, and nothing of it arrives
    app.change(ViewPatch { markup: Some(false), ..paper(to) }).unwrap();
    assert_eq!(document.recorded.papers().last(), Some(&PdfView { paper: to }));
    assert_eq!(app.document().view.unwrap().paper, to);
    // The same request has new pixels
    assert!(!Arc::ptr_eq(&before, &app.picture(&item).unwrap()));
}

// Ported: $SRC packages/core/test/services/pdf-kind.test.ts "[F-PDF-19] sends only the paper to the engine and drops cached pixels when it changes"
#[test]
fn a_pdf_gets_the_paper_only() {
    only_the_paper_is_sent(&FakePaged::pdf(2), PaperTheme::Dark);
}

// Ported: $SRC packages/core/test/services/vector-kind.test.ts "[F-VEC-19] sends only the paper to the engine and drops cached pixels when it changes"
#[test]
fn a_vector_file_gets_the_paper_only() {
    only_the_paper_is_sent(&FakePaged::vector(2), PaperTheme::Sepia);
}

// Ported: $SRC packages/core/test/services/design-kind.test.ts "[F-FIG-15] renders screens and tiles, caches bitmaps, and sends only the paper to the engine"
#[test]
fn a_design_file_draws_screens_and_tiles_and_gets_the_paper_only() {
    let design = FakePaged::design(2);
    only_the_paper_is_sent(&design, PaperTheme::Sepia);
    let mut app = App::seen(&design);
    assert_eq!(*app.view().sizes, [SizePt { w: 390.0, h: 844.0 }; 2]);
    // At its own size, one pixel for each point
    app.zoom(ZoomChange::To(0.75));
    app.k.advance(ZOOM_SETTLE).unwrap();
    let item = app.view().pictures[0];
    let first = app.picture(&item).unwrap();
    assert_eq!((first.width, first.height), (390, 844));
    // The next frame draws nothing again
    let drawn = design.recorded.rendered().len();
    app.look(0.0);
    assert!(Arc::ptr_eq(&first, &app.picture(&item).unwrap()));
    assert_eq!(design.recorded.rendered().len(), drawn);
    // Very large: tiles of 512 pixels
    app.zoom(ZoomChange::To(8.0));
    app.k.advance(ZOOM_SETTLE).unwrap();
    let tile = *app.view().pictures.iter().find(|item| item.area.is_some()).unwrap();
    let tile = app.picture(&tile).unwrap();
    assert!((510..=513).contains(&tile.width), "{}", tile.width);
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-04] renders pages, thumbnails and page content with validated indices"
// Thumbnails and bad indices are in `render`; a fractional or negative index cannot be written down here
#[test]
fn the_pages_on_screen_come_with_pixels_and_text() {
    let word = FakePaged::word(9);
    let mut app = App::new(&word);
    // The sizes need no drawing
    assert_eq!((app.view().sizes.len(), word.recorded.rendered().len()), (9, 0));
    app.look(0.0);
    let view = app.view();
    assert_eq!(app.wanted(), [(0, true), (1, false), (2, false)]);
    let page = app.picture(&view.pictures[0]).unwrap();
    // As many pixels as the box on screen has
    let rect = view.layout.pages[0].rect;
    assert_eq!((f64::from(page.width), f64::from(page.height)), (rect.w, rect.h));
    // Text of what is seen only
    assert_eq!(view.contents.keys().copied().collect::<Vec<_>>(), [0]);
    assert_eq!(view.contents[&0].runs[0].text, "page 0");
    // The last page: a page number past the end means it
    app.go_to(99);
    assert_eq!((app.view().current, app.wanted()[0]), (8, (8, true)));
    assert_eq!(app.view().contents[&8].runs[0].text, "page 8");
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-08] changing the Word view bumps the revision and resets derived state"
// The search it resets belongs to P4-12
#[test]
fn a_change_of_the_view_is_a_new_revision() {
    let word = FakePaged::word(3);
    let mut app = App::seen(&word);
    let (before, text) = (app.document(), app.view().contents[&0].clone());
    app.change(ViewPatch { markup: Some(false), ..paper(PaperTheme::Dark) }).unwrap();
    let after = app.document();
    let view = after.view.unwrap();
    assert_eq!((after.revision, view.paper, view.markup), (before.revision + 1, PaperTheme::Dark, false));
    // The text was read again from the new layout
    assert!(!Arc::ptr_eq(&text, &app.view().contents[&0]));
    // Only an open document with such a view can be changed
    app.doc = DocId(999);
    assert!(app.change(paper(PaperTheme::Light)).is_err());
    let mut slides = App::with(|| FakeSlides::new(3, &[], &[]).open());
    assert!(slides.change(paper(PaperTheme::Dark)).is_err());
    assert_eq!(slides.document().revision, 0);
}

#[test]
fn two_quick_changes_both_count() {
    let word = FakePaged::word(3);
    let mut app = App::seen(&word);
    // The second is asked for before the engine has answered the first
    let first = ChangeParams { doc: app.doc, patch: paper(PaperTheme::Sepia) };
    let patch = ViewPatch { mode: Some(WordMode::Web), web_width_pt: Some(400.0), ..ViewPatch::default() };
    app.k.kernel.dispatch(CommandRequest::of::<Change>(first), vd_contracts::Origin::Ui).unwrap();
    // Another choice than the first one
    app.change(patch).unwrap();
    let view = app.document().view.unwrap();
    assert_eq!((view.paper, view.mode, view.web_width_pt), (PaperTheme::Sepia, WordMode::Web, Some(400.0)));
    assert_eq!(word.recorded.word_views().last(), Some(&view));
}

#[test]
fn a_change_between_the_answer_and_the_refresh_keeps_the_one_before() {
    let word = FakePaged::word(3);
    let mut app = App::seen(&word);
    let doc = app.doc;
    let change = |patch| CommandRequest::of::<Change>(ChangeParams { doc, patch });
    // Many times, because the answer has to be there when the next change comes, and nothing tells when it is
    for round in 0..40 {
        let theme = if round % 2 == 0 { PaperTheme::Sepia } else { PaperTheme::Dark };
        let told = word.recorded.word_views().len();
        app.k.kernel.dispatch(change(paper(theme)), vd_contracts::Origin::Ui).unwrap();
        // The engine has it; its answer follows at once
        while word.recorded.word_views().len() == told {
            std::thread::yield_now();
        }
        (0..500).for_each(|_| std::thread::yield_now());
        app.change(ViewPatch::default()).unwrap();
        assert_eq!(app.document().view.unwrap().paper, theme, "round {round}");
    }
}

#[test]
fn a_view_that_cannot_be_laid_out_is_said() {
    let word = FakePaged::word(3);
    let mut app = App::seen(&word);
    *word.view_error.lock().unwrap() = Some(EngineError::OutOfMemory);
    app.change(paper(PaperTheme::Dark)).unwrap();
    // The document shows what it showed before
    assert_eq!(app.view().failure.unwrap().key, "error.out-of-memory");
    assert_eq!((app.document().revision, app.document().view.unwrap().paper), (0, PaperTheme::Light));
    // And the next change starts from there
    app.change(ViewPatch { markup: Some(false), ..ViewPatch::default() }).unwrap();
    assert_eq!(word.recorded.word_views().last().unwrap().paper, PaperTheme::Light);
}

#[test]
fn scrolling_moves_the_current_page_and_its_neighbours() {
    let mut app = App::seen(&FakePaged::word(9));
    let layout = app.view().layout;
    // The middle of the window is on page 4
    app.look(layout.pages[4].rect.y);
    assert_eq!(
        (app.view().current, app.wanted()),
        (4, vec![(4, true), (5, false), (3, false), (6, false), (2, false)])
    );
    // Two pages are seen: both first, top to bottom
    app.look(layout.pages[4].rect.y + layout.pages[4].rect.h - 400.0);
    assert_eq!(app.wanted()[..2], [(4, true), (5, true)]);
    // Scrolling is not answered with a scroll
    assert_eq!(app.view().scroll.number, 0);
}

#[test]
fn text_is_read_once_and_dropped_when_it_is_far_away() {
    let mut app = App::seen(&FakePaged::word(9));
    let text = app.view().contents[&0].clone();
    // Many frames over the same page
    for top in 1..5 {
        app.look(f64::from(top));
    }
    assert!(Arc::ptr_eq(&text, &app.view().contents[&0]));
    let second = app.view().layout.pages[1].rect.y;
    app.look(second);
    assert!(Arc::ptr_eq(&text, &app.view().contents[&0]));
    // Far away: only the text that is seen is kept
    app.go_to(8);
    assert_eq!(app.view().contents.keys().copied().collect::<Vec<_>>(), [8]);
}

#[test]
fn scrolling_does_not_start_a_read_again_that_is_on_its_way() {
    let (begun, go_on) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
    let (count, gate) = (begun.clone(), go_on.clone());
    // The engine takes its time with the text
    let mut app = App::new(&FakePaged::word(9).on_text(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        while !gate.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
    }));
    let look = |app: &mut App, top: u32| {
        let viewport = CommandRequest::of::<Viewport>(app.viewport(f64::from(top)));
        app.k.kernel.dispatch(viewport, vd_contracts::Origin::Ui).unwrap();
    };
    look(&mut app, 0);
    // Reached only when something hangs
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while begun.load(Ordering::SeqCst) == 0 {
        assert!(std::time::Instant::now() < end, "the text was not asked for");
        std::thread::yield_now();
    }
    // Four more frames of a scroll; one of them asking anew would read the page a second time
    (1..5).for_each(|top| look(&mut app, top));
    go_on.store(true, Ordering::SeqCst);
    app.k.settle().unwrap();
    assert_eq!((begun.load(Ordering::SeqCst), app.view().contents.len()), (1, 1));
}

#[test]
fn pictures_follow_the_zoom_when_it_stands_still() {
    let word = FakePaged::word(3);
    let mut app = App::seen(&word);
    let (old, drawn) = (app.view().pictures, word.recorded.rendered().len());
    // A wheel: a new zoom every 40 ms. The layout follows at once, the pictures wait
    for _ in 0..5 {
        app.zoom(ZoomChange::By(1.1));
        app.k.advance(Duration::from_millis(40)).unwrap();
    }
    // Five steps from the fitted zoom
    let zoom = 768.0 / 816.0 * 1.1_f64.powi(5);
    assert!((app.view().zoom - zoom).abs() < 1e-9);
    assert!((app.view().layout.pages[0].rect.w - 816.0 * zoom).abs() <= 1.0);
    let scales = |app: &App| app.view().pictures.iter().map(|item| item.scale).collect::<Vec<_>>();
    assert_eq!((scales(&app)[0], word.recorded.rendered().len()), (old[0].scale, drawn));
    // Scrolling does not make it wait longer: 40 + 49 ms are not enough, 1 more is
    app.k.advance(Duration::from_millis(49)).unwrap();
    app.look(5.0);
    assert_eq!(scales(&app)[0], old[0].scale);
    app.k.advance(Duration::from_millis(1)).unwrap();
    assert!((scales(&app)[0] - zoom * 96.0 / 72.0).abs() < 1e-6);
    assert!(word.recorded.rendered().len() > drawn);
}

#[test]
fn a_zoom_that_comes_back_needs_no_new_pictures() {
    let word = FakePaged::word(3);
    let mut app = App::seen(&word);
    let drawn = word.recorded.rendered().len();
    // There and back within one wait
    app.zoom(ZoomChange::To(2.0));
    app.zoom(ZoomChange::Fit(FitMode::Width));
    // The wait is over before it ended
    app.k.advance(ZOOM_SETTLE).unwrap();
    assert_eq!(word.recorded.rendered().len(), drawn);
}

#[test]
fn a_zoom_keeps_the_same_part_in_view() {
    let mut app = App::seen(&FakePaged::word(9));
    let before = app.view().layout.clone();
    // A third into page 5
    let top = before.pages[5].rect.y + before.pages[5].rect.h / 3.0;
    app.look(top);
    app.zoom(ZoomChange::To(2.0));
    let view = app.view();
    // The same share of the content is above the window, and the UI is told once
    let share = view.scroll.top_css / view.layout.height_css;
    assert!((share - top / before.height_css).abs() < 1e-9);
    assert_eq!((view.scroll.number, view.scroll.is_smooth, view.current), (1, false, 5));
}

#[test]
fn going_to_a_page_or_a_point_in_it_scrolls_there() {
    let mut app = App::seen(&FakePaged::word(9));
    app.go_to(3);
    let view = app.view();
    // The gap above the page stays visible
    assert_eq!(view.scroll.top_css, view.layout.pages[3].rect.y - 16.0);
    assert_eq!((view.current, view.visible.unwrap().first), (3, 3));
    // A search hit 200 pt down the page comes to a third of the window; a glide is for the UI to do
    let offset = 200.0 * view.zoom * 96.0 / 72.0;
    let params = GoToParams { doc: app.doc, page: 6, offset_pt: Some(200.0), is_smooth: true };
    app.run(CommandRequest::of::<GoTo>(params)).unwrap();
    let scroll = app.view().scroll;
    assert_eq!((scroll.top_css, scroll.is_smooth), (view.layout.pages[6].rect.y + offset - 200.0, true));
    // The same place again is another scroll
    app.run(CommandRequest::of::<GoTo>(params)).unwrap();
    assert_eq!(app.view().scroll.number, scroll.number + 1);
}

/// Three pages of three sizes, "Fit page", and a glide from the first to the last.
fn gliding() -> App {
    // Low and wide, then high, then between
    let sizes = [(800.0, 300.0), (390.0, 844.0), (390.0, 600.0)].map(|(w, h)| SizePt { w, h });
    let mut app = App::seen(&FakePaged::design(3).with_sizes(sizes.to_vec()));
    assert_eq!((app.view().fit, app.view().current), (FitMode::Page, 0));
    let params = GoToParams { doc: app.doc, page: 2, offset_pt: None, is_smooth: true };
    app.run(CommandRequest::of::<GoTo>(params)).unwrap();
    app
}

#[test]
fn a_glide_is_aimed_at_the_layout_that_fits_its_page_and_passes_the_others() {
    let mut app = gliding();
    let aimed = app.view();
    // Fitted to page 3, not to page 1, and still a glide
    assert!((aimed.zoom - 568.0 / 800.0).abs() < 1e-9, "{}", aimed.zoom);
    assert_eq!((aimed.current, aimed.scroll.is_smooth), (2, true));
    assert_eq!(aimed.scroll.top_css, aimed.layout.pages[2].rect.y - 16.0);
    // Page 2 has another shape. Fitting it on the way would end the glide
    for top in [aimed.layout.pages[1].rect.y, aimed.layout.pages[1].rect.y + 200.0, aimed.scroll.top_css] {
        app.look(top);
        let view = app.view();
        assert_eq!((view.current, view.zoom, view.scroll.number), (2, aimed.zoom, aimed.scroll.number), "{top}");
    }
    // It is there, so scrolling counts again
    app.look(aimed.layout.pages[1].rect.y);
    assert_eq!(app.view().current, 1);
}

#[test]
fn a_glide_goes_on_to_the_new_place_of_its_page_when_the_window_changes() {
    let mut app = gliding();
    let aimed = app.view();
    app.look(aimed.layout.pages[1].rect.y);
    // A scroll bar has come: the pages are fitted to less room
    let top = aimed.layout.pages[1].rect.y + 50.0;
    let lower = ViewportParams { height: 580.0, ..app.viewport(top) };
    app.run(CommandRequest::of::<Viewport>(lower)).unwrap();
    let view = app.view();
    // Aimed again, at the new layout
    assert!(view.zoom < aimed.zoom);
    assert_eq!((view.current, view.scroll.is_smooth), (2, true));
    assert_eq!(view.scroll.top_css, view.layout.pages[2].rect.y - 16.0);
}

#[test]
fn a_glide_that_has_arrived_does_not_start_again_with_a_new_layout() {
    let mut app = gliding();
    app.look(app.view().scroll.top_css);
    // The window gets lower: the same part stays in view, as after any other scroll
    let lower = ViewportParams { height: 580.0, ..app.viewport(app.view().scroll.top_css) };
    app.run(CommandRequest::of::<Viewport>(lower)).unwrap();
    assert!(!app.view().scroll.is_smooth);
}

#[test]
fn scrolling_away_stops_a_glide_but_a_frame_from_before_it_does_not() {
    let mut app = gliding();
    let aimed = app.view();
    // Drawn before the list knew of the glide
    let late = ViewportParams { scroll: aimed.scroll.number - 1, ..app.viewport(0.0) };
    app.run(CommandRequest::of::<Viewport>(late)).unwrap();
    assert_eq!(app.view().current, 2);
    let second = aimed.layout.pages[1].rect.y;
    app.look(second + 100.0);
    assert_eq!(app.view().current, 2);
    // The user turns the wheel back: the page in view counts
    app.look(second);
    assert_eq!(app.view().current, 1);
}

#[test]
fn a_frame_from_before_a_jump_does_not_undo_it() {
    // Three shapes, so the wrong page would also bring another zoom
    let sizes = [(800.0, 300.0), (390.0, 844.0), (390.0, 600.0)].map(|(w, h)| SizePt { w, h });
    let mut app = App::seen(&FakePaged::design(3).with_sizes(sizes.to_vec()));
    app.go_to(1);
    // The list was still moving in the frame in which the user asked for page 3
    let second = app.view().layout.pages[1].rect.y;
    let late = app.viewport(second + 10.0);
    app.go_to(2);
    let aimed = app.view();
    // At its top in the layout that fits it
    assert_eq!(aimed.scroll.top_css, aimed.layout.pages[2].rect.y - 16.0);
    app.run(CommandRequest::of::<Viewport>(late)).unwrap();
    let view = app.view();
    assert_eq!((view.current, view.zoom, view.scroll), (2, aimed.zoom, aimed.scroll));
}

#[test]
fn slides_are_shown_one_at_a_time() {
    let mut app = App::with(|| FakeSlides::new(5, &[], &[]).open());
    app.look(0.0);
    assert_eq!((app.view().mode, app.wanted()), (PageLayoutMode::Single, vec![(0, true)]));
    app.go_to(3);
    // Another slide, no scroll; the text of a slide comes like that of a page
    assert_eq!((app.view().current, app.wanted(), app.view().scroll.number), (3, vec![(3, true)], 0));
    assert!(app.view().contents.contains_key(&3));
    // Scrolling a tall slide does not change it
    app.look(40.0);
    assert_eq!(app.view().current, 3);
}

#[test]
fn a_page_too_large_for_one_picture_gets_tiles_where_it_is_seen() {
    let mut app = App::seen(&FakePaged::word(3));
    app.zoom(ZoomChange::To(8.0));
    app.k.advance(ZOOM_SETTLE).unwrap();
    let view = app.view();
    let (tiles, whole): (Vec<&PictureItem>, Vec<&PictureItem>) =
        view.pictures.iter().partition(|item| item.area.is_some());
    // The stretched page below is as large as a picture may be
    let longest = whole.iter().map(|item| (792.0 * item.scale).ceil() as u32).max().unwrap();
    assert_eq!(longest, MAX_BASE_SIDE);
    // The window and 128 px around it: at most 4 × 4 tiles of 512 pixels, all of the page on screen
    assert!((2..=16).contains(&tiles.len()), "{}", tiles.len());
    let exact = 8.0 * 96.0 / 72.0;
    assert!(tiles.iter().all(|tile| tile.is_visible && tile.index == 0 && (tile.scale - exact).abs() < 1e-6));
    // Tiles come after the pages on screen and before those near it
    let first_near = view.pictures.iter().position(|item| !item.is_visible).unwrap();
    assert!(view.pictures[0].area.is_none() && view.pictures[1..first_near].iter().all(|item| item.area.is_some()));
    // Further to the right are other tiles, and none where the page ends
    let right = ViewportParams { left: 4000.0, ..app.viewport(0.0) };
    app.run(CommandRequest::of::<Viewport>(right)).unwrap();
    let moved: Vec<PictureItem> = app.view().pictures.iter().filter(|item| item.area.is_some()).copied().collect();
    assert!(!moved.is_empty() && moved.iter().all(|tile| !tiles.contains(&tile)));
    assert!(moved.iter().all(|tile| tile.area.is_some_and(|area| area.x + area.w <= 612.0 + 1e-9)));
}

#[test]
fn a_retina_screen_gets_twice_the_pixels() {
    let mut app = App::new(&FakePaged::word(3));
    // The same window on a screen of 200 %
    let retina = ViewportParams { pixel_ratio: 2.0, ..app.viewport(0.0) };
    app.run(CommandRequest::of::<Viewport>(retina)).unwrap();
    let view = app.view();
    let page = app.picture(&view.pictures[0]).unwrap();
    // The box is as large as on a plain screen
    let rect = view.layout.pages[0].rect;
    assert_eq!((f64::from(page.width), f64::from(page.height)), (rect.w * 2.0, rect.h * 2.0));
    assert!((rect.w - 768.0).abs() <= 0.5);
}

#[test]
fn a_page_asked_for_before_the_first_frame_is_where_it_starts() {
    let mut app = App::new(&FakePaged::word(9));
    app.go_to(5);
    app.look(0.0);
    let view = app.view();
    // The UI is told to scroll before it draws page 0
    assert_eq!((view.current, view.scroll.number), (5, 1));
    assert_eq!(view.scroll.top_css, view.layout.pages[5].rect.y - 16.0);
}

#[test]
fn a_reload_keeps_the_page_and_the_zoom() {
    let mut app = App::seen(&FakePaged::word(9));
    app.zoom(ZoomChange::To(1.5));
    app.go_to(6);
    let old = app.doc;
    // The new version is a new document
    app.run(CommandRequest::of::<Reload>(old)).unwrap();
    app.doc = app.k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
    assert_ne!(app.doc, old);
    // The first frame of the new one starts at the top and is sent to the page
    app.look(0.0);
    let view = app.view();
    assert_eq!((view.fit, view.zoom, view.current), (FitMode::None, 1.5, 6));
    assert_eq!(view.scroll.top_css, view.layout.pages[6].rect.y - 16.0);
}

#[test]
fn a_document_that_got_shorter_ends_at_its_last_page() {
    let pages = Arc::new(AtomicU32::new(9));
    let count = pages.clone();
    let mut app = App::with(move || FakePaged::word(count.load(Ordering::SeqCst)).open());
    app.look(0.0);
    // On the last page of nine
    app.go_to(8);
    // Somebody saved it with two
    pages.store(2, Ordering::SeqCst);
    app.run(CommandRequest::of::<Reload>(app.doc)).unwrap();
    app.doc = app.k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
    app.look(0.0);
    assert_eq!((app.view().sizes.len(), app.view().current), (2, 1));
}

#[test]
fn another_layout_with_fewer_pages_ends_at_its_last_page() {
    // Eight pages on paper, one endless page in the browser view
    let bytes = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-5559719c.docx")).unwrap();
    let mut app = App::with(move || {
        let today = CivilDateTime { year: 2026, month: 1, day: 2, hour: 3, minute: 4, second: 5 };
        let name = "a.docx".into();
        let request =
            EngineOpenRequest { name, bytes: bytes.as_slice().into(), password: None, limits: limits(), today };
        vd_engine::RustEngine::new().open(request, &CancelToken::default()).unwrap()
    });
    app.look(0.0);
    // One page at a time: no scroll position says which page is there
    app.run(CommandRequest::named("settings.update", json!({ "layout": "single" }))).unwrap();
    app.go_to(7);
    assert_eq!((app.view().sizes.len(), app.view().current), (8, 7));
    app.change(ViewPatch { mode: Some(WordMode::Web), ..ViewPatch::default() }).unwrap();
    let view = app.view();
    assert_eq!((view.sizes.len(), view.current, view.pictures.len()), (1, 0, 1));
}

#[test]
fn another_layout_keeps_the_page_that_is_read() {
    let mut app = App::seen(&FakePaged::word(9));
    app.go_to(5);
    app.run(CommandRequest::named("settings.update", json!({ "layout": "facing" }))).unwrap();
    let view = app.view();
    assert_eq!((view.mode, view.current), (PageLayoutMode::Facing, 5));
    // Pages 5 and 6 lie side by side, half as wide as before
    let (left, right) = (view.layout.pages[5].rect, view.layout.pages[6].rect);
    assert!(left.y.to_bits() == right.y.to_bits() && left.w < 400.0);
    assert_eq!(view.scroll.top_css, left.y - 16.0);
    // Another preference is none of its business
    let number = view.scroll.number;
    app.run(CommandRequest::named("settings.update", json!({ "showStatusBar": false }))).unwrap();
    assert_eq!(app.view().scroll.number, number);
}

#[test]
fn a_sheet_starts_at_its_first_visible_tab() {
    let mut app = App::with(|| FakeSheet::default().open());
    app.look(0.0);
    let count = app.document().sheets.len() as u32;
    assert_eq!((app.view().sheet, app.view().sizes.len()), (0, 0));
    // Past the end means the last one
    app.run(CommandRequest::of::<Sheet>(SheetParams { doc: app.doc, sheet: 99 })).unwrap();
    assert_eq!(app.view().sheet, count - 1);
    // The zoom of the grid, without pages
    app.zoom(ZoomChange::In);
    assert_eq!((app.view().zoom, app.view().pictures.len()), (1.25, 0));
}

#[test]
fn panels_open_one_by_one() {
    let mut app = App::with(|| FakeSlides::new(3, &[], &[]).open());
    let nothing = PanelsPatch { doc: app.doc, sidebar_tab: None, sheet_sidebar: None, notes: None, grid: None };
    // The four choices at one glance
    let shown = |app: &App| {
        let view = app.view();
        (view.sidebar_tab, view.is_sheet_sidebar_open, view.is_notes_open, view.is_grid_open)
    };
    assert_eq!(shown(&app), (SidebarTab::Thumbs, false, false, false));
    // Each leaves the others as they are
    let outline = PanelsPatch { sidebar_tab: Some(SidebarTab::Outline), ..nothing };
    let notes = PanelsPatch { notes: Some(true), ..nothing };
    for patch in [outline, notes, PanelsPatch { grid: Some(true), ..nothing }] {
        app.run(CommandRequest::of::<Panels>(patch)).unwrap();
    }
    assert_eq!(shown(&app), (SidebarTab::Outline, false, true, true));
    // Two at once, one of them closing
    let patch = PanelsPatch { sheet_sidebar: Some(true), notes: Some(false), ..nothing };
    app.run(CommandRequest::of::<Panels>(patch)).unwrap();
    assert_eq!(shown(&app), (SidebarTab::Outline, true, false, true));
}

#[test]
fn a_viewport_that_makes_no_sense_shows_nothing() {
    let word = FakePaged::word(3);
    let mut app = App::new(&word);
    // A minimised window has no size; numbers that are none come from a division by zero
    for (width, height) in [(0.0, 0.0), (f64::NAN, 600.0), (800.0, f64::INFINITY), (-5.0, 600.0)] {
        let viewport = ViewportParams { width, height, ..app.viewport(0.0) };
        app.run(CommandRequest::of::<Viewport>(viewport)).unwrap();
        assert!(app.view().pictures.is_empty(), "{width} × {height}");
    }
    // A pixel ratio or a position that is none counts as the plain one
    let viewport = ViewportParams { pixel_ratio: 0.0, top: f64::NAN, left: -9.0, ..app.viewport(0.0) };
    app.run(CommandRequest::of::<Viewport>(viewport)).unwrap();
    assert_eq!(app.picture(&app.view().pictures[0]).unwrap().width, 768);
}

#[test]
fn laying_out_is_followed_by_a_look_at_the_warnings() {
    let mut app = App::new(&FakePaged::word(3));
    // The page count and late warnings of the document are those after the layout
    app.k
        .kernel
        .inbox()
        .post(CommandRequest::of::<Open>(OpenParams { paths: vec!["/a.docx".into()] }), vd_contracts::Origin::Ui);
    let ids: Vec<String> = app.k.settle().unwrap().into_iter().map(|outcome| outcome.id).collect();
    // The order of the commands is the order of the work
    let at = |id: &str| ids.iter().position(|other| other == id);
    assert!(at("view.measured").is_some() && at("documents.refresh") > at("view.measured"), "{ids:?}");
}

#[test]
fn its_own_steps_are_closed_to_the_ui() {
    let mut app = App::seen(&FakePaged::word(3));
    // Every command that only jobs, timers and events may send
    let steps = [
        ("view.start", json!({ "doc": 1, "kept": null })),
        ("view.relayout", Value::Null),
        ("view.settled", json!(1)),
        ("view.measure", json!(1)),
        ("view.measured", json!({ "doc": 1 })),
        ("view.contentRead", json!({ "doc": 1, "index": 0 })),
        ("view.changed", json!({ "doc": 1, "view": app.document().view })),
    ];
    // Well-formed, so nothing but the origin can refuse them
    for (id, params) in steps {
        let result = app.run(CommandRequest::named(id, params));
        assert!(matches!(result, Err(CommandError::Forbidden { .. })), "{id}: {result:?}");
    }
}
