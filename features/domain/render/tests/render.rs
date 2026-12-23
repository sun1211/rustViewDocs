//! `render` with the real kernel, `documents` and `engine`, and an engine that draws what the test says.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use vd_contracts::{
    Bitmap, DocId, EngineCapabilities, EngineDocument, EngineError, EngineOpenRequest, KindCapabilities, MemoryLevel,
    MemoryRelease, OpenDocument, OpenDocuments, OpenLimits, Origin, Picture, PictureItem, PictureList, RectPt,
};
use vd_feature_documents::{Activate, Close, DocumentsFeature, Open, OpenParams, Refresh, RefreshParams};
use vd_feature_interaction::InteractionFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_render::queue::QUIET;
use vd_feature_render::{
    HIDDEN_DELAY, IDLE_POLL, IDLE_RELEASE, PAGE_BUDGET, Pictures, Plan, PlanParams, RenderFeature, SMALL_BUDGET,
    Window, watch_power,
};
use vd_feature_settings::SettingsFeature;
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::{Command, CommandError, CommandRequest, Ctx, Feature, InstallError, Installer, JobEnv, JobSpec, Pool};
use vd_paged_view::handles::{is_text_paged, page_count_of, page_size_of};
use vd_platform::PowerEvent;
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::{FakePaged, FakeSheet, FakeSlides};
use vd_test_support::kernel::{FakeEngine, Recorded, TestKernel, TestKernelBuilder};

const MIB: u64 = 1024 * 1024;

fn limits() -> OpenLimits {
    limits_for(LimitsProfile::Desktop)
}

/// Stands for a feature that says a layout is out of date.
struct Other;

struct Stale;

impl Command for Stale {
    const ID: &'static str = "test.stale";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        ctx.enqueue(CommandRequest::of::<Refresh>(RefreshParams { doc, view: None, is_stale: true }));
        Ok(())
    }
}

/// Stands for `engine`, which passes a release on to the engine.
struct PassOn;

impl Command for PassOn {
    const ID: &'static str = "test.passOn";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        // As `engine` does it: from a job
        let run = |env: &JobEnv<'_>| {
            env.engine.release_memory();
            CommandRequest::of::<Passed>(())
        };
        ctx.start_job(JobSpec { pool: Pool::Io, key: None, name: "release", run: Box::new(run) });
        Ok(())
    }
}

struct Passed;

impl Command for Passed {
    const ID: &'static str = "test.passed";
    type Params = ();
    type Output = ();

    fn run(_ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        Ok(())
    }
}

impl Feature for Other {
    fn id(&self) -> &'static str {
        "other"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // What the two stand-ins need
        installer.command::<Stale>()?;
        installer.command::<PassOn>()?;
        installer.command::<Passed>()?;
        installer.on(|_view, _event: &MemoryRelease, out| out.push(CommandRequest::of::<PassOn>(())));
        Ok(())
    }
}

struct App {
    k: TestKernel,
    engine: Arc<FakeEngine>,
    releases: Recorded<MemoryRelease>,
}

type Opens = Box<dyn Fn(&EngineOpenRequest) -> EngineDocument + Send + Sync>;

impl App {
    /// An app that opens every file as `document`.
    fn new(document: &FakePaged) -> Self {
        let document = document.clone();
        Self::with(PAGE_BUDGET, Box::new(move |_| document.open()))
    }

    fn with(budget: u64, open: Opens) -> Self {
        let platform = FakePlatform::default();
        // A valid package for each kind, the engine decides what is in it
        let read = |name: &str| std::fs::read(vd_test_support::fixtures().join("corpus").join(name)).unwrap();
        platform.files.add("/a.docx", "a.docx", &read("word/a-ab5c44b9.docx"));
        platform.files.add("/b.docx", "b.docx", &read("word/a-ab5c44b9.docx"));
        platform.files.add("/s.xlsx", "s.xlsx", &read("sheet/a-2efae2b8.xlsx"));
        let kind = |format: &str| KindCapabilities { formats: vec![format.to_owned()], ..KindCapabilities::default() };
        let capabilities = EngineCapabilities { word: kind("docx"), sheet: kind("xlsx"), ..Default::default() };
        let engine = FakeEngine::default().with_capabilities(capabilities).with_open(move |r, _| Ok(open(r)));
        let engine = Arc::new(engine);
        // The features an open needs, and the one under test
        let mut builder = TestKernelBuilder::default().platform(platform).engine(engine.clone());
        let releases = builder.record();
        let builder = builder.feature(DocumentsFeature::new(limits())).feature(InteractionFeature).feature(Other);
        let builder = builder.feature(SettingsFeature).feature(RecentsFeature);
        let k = builder.feature(RenderFeature::with_budget(limits(), budget)).build().unwrap();
        Self { k, engine, releases }
    }

    fn run(&mut self, request: CommandRequest) -> Result<Value, CommandError> {
        let outcomes = self.k.run(request).unwrap();
        // Nothing that it caused may go wrong unseen
        for outcome in &outcomes[1..] {
            assert!(outcome.result.is_ok(), "{}: {:?}", outcome.id, outcome.result);
        }
        outcomes[0].result.clone()
    }

    /// Opens a file and returns it as an open document.
    fn open(&mut self, path: &str) -> DocId {
        self.run(CommandRequest::of::<Open>(OpenParams { paths: vec![path.into()] })).unwrap();
        self.k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap()
    }

    fn plan(&mut self, doc: DocId, list: PictureList, items: &[PictureItem]) {
        self.run(plan(doc, list, items)).unwrap();
        // Thumbnails wait until nothing else has happened for a while
        if list != PictureList::Pages {
            self.k.advance(QUIET).unwrap();
        }
    }

    fn pictures(&self) -> Pictures {
        self.k.kernel.read().slice::<Pictures>().unwrap().clone()
    }

    fn document(&self, doc: DocId) -> Arc<OpenDocument> {
        self.k.kernel.read().slice::<OpenDocuments>().unwrap().get(doc).unwrap().clone()
    }

    fn picture(&self, doc: DocId, item: &PictureItem) -> Option<Arc<Picture>> {
        self.pictures().get(&self.document(doc), item).cloned()
    }

    fn failure(&self, doc: DocId, item: &PictureItem) -> Option<String> {
        self.pictures().failure(&self.document(doc), item).map(|error| error.key.clone())
    }

    /// Sends a command without waiting for what it starts.
    fn post(&self, request: CommandRequest) {
        self.k.kernel.inbox().post(request, Origin::Ui);
    }

    /// Pumps until `is_done`; a hang ends the test.
    fn pump_until(&mut self, is_done: impl Fn(&Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !is_done(self) {
            assert!(Instant::now() < end, "it did not happen");
            // As the frame loop of the app does
            self.k.kernel.pump();
            std::thread::yield_now();
        }
    }
}

fn plan(doc: DocId, list: PictureList, items: &[PictureItem]) -> CommandRequest {
    CommandRequest::of::<Plan>(PlanParams { doc, list, items: items.to_vec() })
}

/// A whole page on screen.
fn page(index: u32, scale: f64) -> PictureItem {
    PictureItem { index, scale, area: None, step: None, is_visible: true }
}

/// A whole page near the screen.
fn near(index: u32, scale: f64) -> PictureItem {
    PictureItem { is_visible: false, ..page(index, scale) }
}

fn size_of(picture: Option<Arc<Picture>>) -> (u32, u32) {
    picture.map(|picture| (picture.width, picture.height)).unwrap_or_default()
}

/// The pixels of a picture that nobody has shown yet.
fn pixels(picture: &Picture) -> Arc<Bitmap> {
    picture.show(Some).unwrap()
}

/// Blocks every render until it is opened; a cancelled one goes on.
#[derive(Clone, Default)]
struct Gate(Arc<AtomicBool>);

impl Gate {
    fn open(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// `document` behind the gate.
    fn close(&self, document: FakePaged) -> FakePaged {
        // Shared with the test, which opens it
        let gate = self.0.clone();
        document.on_render(move |_, cancel| {
            while !gate.load(Ordering::SeqCst) {
                // What the real engine does between two steps of a page
                if cancel.is_cancelled() {
                    return Err(EngineError::Cancelled);
                }
                std::thread::yield_now();
            }
            Ok(())
        })
    }
}

// Ported: $SRC packages/core/test/services/other-services.test.ts "[F-CORE-05] render service caches, shares in-flight renders and enforces bitmap limits"
#[test]
fn pictures_are_kept_shared_and_limited() {
    let word = FakePaged::word(5);
    let mut app = App::new(&word);
    let doc = app.open("/a.docx");
    // Two lists want the same picture: one render
    let item = page(1, 1.0);
    app.post(plan(doc, PictureList::Pages, &[item]));
    app.plan(doc, PictureList::Grid, &[item]);
    let first = app.picture(doc, &item).unwrap();
    assert_eq!((word.recorded.rendered(), first.width, first.height), (vec![1], 612, 792));
    // Asked for again: the very same one
    app.plan(doc, PictureList::Pages, &[item]);
    assert!(Arc::ptr_eq(&first, &app.picture(doc, &item).unwrap()));
    // A page that is not there and a scale over the limit never reach the engine's drawing
    let (missing, large) = (page(9, 1.0), page(0, 999.0));
    app.plan(doc, PictureList::Pages, &[missing, large]);
    let failures = (app.failure(doc, &missing), app.failure(doc, &large));
    assert_eq!(failures, (Some("error.validation".into()), Some("error.limit".into())));
    assert_eq!(word.recorded.rendered(), [1]);
    // Closing frees everything
    app.run(CommandRequest::of::<Close>(doc)).unwrap();
    assert_eq!((app.pictures().bytes(), app.pictures().count()), (0, 0));
}

/// Pages, tiles, the cache, a page past the end and a thumbnail of one paged kind.
fn draws_pages_and_tiles(document: &FakePaged, size: (u32, u32)) -> u32 {
    let mut app = App::new(document);
    let doc = app.open("/a.docx");
    let whole = page(0, 1.0);
    app.plan(doc, PictureList::Pages, &[whole]);
    let first = app.picture(doc, &whole);
    assert_eq!(size_of(first.clone()), size);
    // A part of another page, at twice the scale; the page on screen is not drawn again
    let tile = PictureItem { area: Some(RectPt { x: 0.0, y: 0.0, w: 100.0, h: 50.0 }), ..page(1, 2.0) };
    app.plan(doc, PictureList::Pages, &[whole, tile]);
    assert_eq!(size_of(app.picture(doc, &tile)), (200, 100));
    assert!(Arc::ptr_eq(&first.unwrap(), &app.picture(doc, &whole).unwrap()));
    assert_eq!(document.recorded.rendered(), [0]);
    // One past the end
    app.plan(doc, PictureList::Pages, &[page(2, 1.0)]);
    assert_eq!(app.failure(doc, &page(2, 1.0)).as_deref(), Some("error.validation"));
    // A thumbnail is a page at a small scale
    app.plan(doc, PictureList::Sidebar, &[page(0, 0.2)]);
    size_of(app.picture(doc, &page(0, 0.2))).0
}

// Ported: $SRC packages/core/test/services/pdf-kind.test.ts "[F-PDF-19] renders pages and tiles, and caches the page bitmaps"
#[test]
fn pdf_pages_and_tiles() {
    let width = draws_pages_and_tiles(&FakePaged::pdf(2), (595, 842));
    assert!((101..140).contains(&width), "{width}");
}

// Ported: $SRC packages/core/test/services/vector-kind.test.ts "[F-VEC-19] renders artboards and tiles, and caches the page bitmaps"
#[test]
fn vector_artboards_and_tiles() {
    draws_pages_and_tiles(&FakePaged::vector(2), (800, 800));
}

/// Count and size through the helpers that hide the kind.
fn shape(document: &FakePaged) -> (Option<u32>, (f64, f64), bool) {
    let document = document.open();
    let size = page_size_of(&document, 1).unwrap().unwrap();
    (page_count_of(&document), (size.w, size.h), is_text_paged(&document))
}

// Ported: $SRC packages/core/test/services/pdf-kind.test.ts "[F-PDF-21] helpers read page counts and sizes of every paged handle"
#[test]
fn helpers_read_a_pdf() {
    assert_eq!(shape(&FakePaged::pdf(3)), (Some(3), (595.0, 842.0), true));
    assert_eq!(page_count_of(&FakePaged::word(4).open()), Some(4));
}

// Ported: $SRC packages/core/test/services/vector-kind.test.ts "[F-VEC-18] helpers read page counts and sizes of every paged handle"
#[test]
fn helpers_read_a_vector_file() {
    assert_eq!(shape(&FakePaged::vector(3)), (Some(3), (800.0, 800.0), true));
    assert_eq!(page_count_of(&FakePaged::word(4).open()), Some(4));
}

// Ported: $SRC packages/core/test/services/design-kind.test.ts "[F-FIG-14] helpers read page counts and sizes of every paged handle"
#[test]
fn helpers_read_a_design_file() {
    assert_eq!(shape(&FakePaged::design(3)), (Some(3), (390.0, 844.0), true));
    assert_eq!(page_count_of(&FakeSheet::default().open()), None);
}

// Ported: $SRC packages/core/test/services/memory.test.ts "[F-PERF-12] follows the platform profile: 64 MiB on desktop, 32 on web, 16 on mobile"
// v2.0 has one app and one cache: 192 MiB for pages and 24 MiB for small items (ARCHITECTURE §16)
#[test]
fn the_budgets_are_those_of_the_architecture() {
    assert_eq!((PAGE_BUDGET, SMALL_BUDGET), (192 * MIB, 24 * MIB));
    // `new` uses them: a thumbnail list beside pages that fill their budget
    let mut app = App::with(PAGE_BUDGET, Box::new(|_| FakePaged::word(200).open()));
    let doc = app.open("/a.docx");
    fill(&mut app, doc, 3.0, 14);
    let bytes = app.pictures().bytes();
    assert!(bytes > 170 * MIB && bytes <= PAGE_BUDGET, "{bytes}");
}

/// Draws page 0 at `count` slightly different scales, one after another.
fn fill(app: &mut App, doc: DocId, base: f64, count: u32) {
    for i in 0..count {
        app.plan(doc, PictureList::Pages, &[near(0, base + f64::from(i) * 0.05)]);
    }
}

// Ported: $SRC packages/core/test/services/memory.test.ts "[F-PERF-12] createViewer uses the profile's budget when the host passes none, and the host's own when it does"
#[test]
fn a_budget_of_its_own_is_kept() {
    // Pages at scale 2 are about 8 MB; the cache holds at most two of them
    let mut app = App::with(20 * MIB, Box::new(|_| FakePaged::word(3).open()));
    let doc = app.open("/a.docx");
    fill(&mut app, doc, 2.0, 8);
    let bytes = app.pictures().bytes();
    assert!(bytes > 0 && bytes <= 20 * MIB, "{bytes}");
    // A budget of 1 MiB cannot hold a page of 17 MB at all, and that is said
    let mut app = App::with(MIB, Box::new(|_| FakePaged::word(3).open()));
    let doc = app.open("/a.docx");
    app.plan(doc, PictureList::Pages, &[page(0, 3.0)]);
    assert_eq!((app.pictures().bytes(), app.failure(doc, &page(0, 3.0))), (0, Some("error.limit".into())));
}

// Ported: $SRC packages/core/test/services/memory.test.ts "[F-PERF-14] releaseMemory empties the host's render cache and asks the engine, and open documents render the same bytes afterwards"
#[test]
fn after_a_release_a_page_has_the_same_pixels() {
    // The real engine on a real file: the pixels come from drawing, not from a script
    let bytes = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    let mut app = App::with(PAGE_BUDGET, Box::new(move |_| real_word(&bytes)));
    let doc = app.open("/a.docx");
    let (whole, thumbnail) = (near(0, 0.5), near(0, 0.2));
    app.plan(doc, PictureList::Pages, &[whole]);
    app.plan(doc, PictureList::Sidebar, &[thumbnail]);
    let before = pixels(&app.picture(doc, &whole).unwrap());
    assert!(before.rgba.iter().any(|byte| *byte != before.rgba[0]), "the page is blank");
    // Released: nothing is kept, the engine was asked once, the document stays
    app.run(CommandRequest::of::<Window>(false)).unwrap();
    app.k.advance(HIDDEN_DELAY).unwrap();
    assert_eq!((app.pictures().bytes(), app.engine.released()), (0, 1));
    assert_eq!(app.document(doc).id, doc);
    // Drawn again, byte for byte
    app.plan(doc, PictureList::Pages, &[whole]);
    let after = pixels(&app.picture(doc, &whole).unwrap());
    assert!(!Arc::ptr_eq(&before.rgba, &after.rgba) && before == after);
}

fn real_word(bytes: &[u8]) -> EngineDocument {
    use vd_contracts::{CancelToken, CivilDateTime, DocumentEngine};
    // Any day: the file has no date field
    let today = CivilDateTime { year: 2026, month: 1, day: 2, hour: 3, minute: 4, second: 5 };
    let request =
        EngineOpenRequest { name: "a.docx".into(), bytes: bytes.into(), password: None, limits: limits(), today };
    vd_engine::RustEngine::new().open(request, &CancelToken::default()).unwrap()
}

// Ported: $SRC packages/react/test/memory.test.tsx "[F-PERF-13] closing a document empties its entries in all four caches and leaves the other documents' entries alone"
// Sizes and text live in the document itself (`view`) and go with it
#[test]
fn closing_a_document_leaves_the_pictures_of_the_others() {
    let mut app = App::new(&FakePaged::word(3));
    // Both documents with a page and a thumbnail
    let first = app.open("/a.docx");
    app.plan(first, PictureList::Pages, &[page(0, 0.5)]);
    app.plan(first, PictureList::Sidebar, &[page(0, 0.1)]);
    let of_first = app.pictures().bytes();
    let second = app.open("/b.docx");
    app.plan(second, PictureList::Pages, &[page(0, 0.5)]);
    app.plan(second, PictureList::Sidebar, &[page(0, 0.1)]);
    assert_eq!((app.pictures().bytes(), app.pictures().count()), (2 * of_first, 4));
    // The first closes in the background
    app.run(CommandRequest::of::<Close>(first)).unwrap();
    assert_eq!((app.pictures().bytes(), app.pictures().count()), (of_first, 2));
    assert!(app.picture(second, &page(0, 0.5)).is_some() && app.picture(second, &page(0, 0.1)).is_some());
}

// Ported: $SRC packages/react/test/memory.test.tsx "[F-PERF-13] a new revision removes the older layout's entries, exactly, and keeps the current ones"
#[test]
fn a_new_revision_drops_the_old_pictures_of_this_document_only() {
    let word = FakePaged::word(3);
    let mut app = App::new(&word);
    // Documents 1 and 10 to 12 begin with the same digit
    let ids: Vec<DocId> = (0..12).map(|_| app.open("/a.docx")).collect();
    let (one, twelve) = (ids[0], ids[11]);
    assert_eq!((one, twelve), (DocId(1), DocId(12)));
    app.plan(twelve, PictureList::Pages, &[page(0, 0.5)]);
    let kept = app.picture(twelve, &page(0, 0.5)).unwrap();
    app.run(CommandRequest::of::<Activate>(one)).unwrap();
    app.plan(one, PictureList::Pages, &[page(0, 0.5), near(1, 0.5)]);
    let old = app.picture(one, &page(0, 0.5)).unwrap();
    let drawn = word.recorded.rendered().len();
    // Laid out again: what is wanted is drawn anew without being asked for
    app.run(CommandRequest::of::<Stale>(one)).unwrap();
    assert_eq!((app.document(one).revision, word.recorded.rendered().len()), (1, drawn + 2));
    assert!(!Arc::ptr_eq(&old, &app.picture(one, &page(0, 0.5)).unwrap()));
    // Two of this layout, one of the other document
    assert_eq!(app.pictures().count(), 3);
    assert!(Arc::ptr_eq(&kept, &app.picture(twelve, &page(0, 0.5)).unwrap()));
}

// Ported: $SRC packages/react/test/memory.test.tsx "[F-PERF-13] disposing the runtime stops the clean-up (nothing is deleted after it)"
// There is no runtime to dispose: what must not come back here is a picture of a document that has closed
#[test]
fn a_picture_that_comes_after_the_close_is_not_kept() {
    let gate = Gate::default();
    let word = gate.close(FakePaged::word(3));
    let mut app = App::new(&word);
    let doc = app.open("/a.docx");
    // Asked for, and pumped until the engine is drawing
    app.post(plan(doc, PictureList::Pages, &[page(0, 0.5)]));
    app.pump_until(|_| !word.recorded.rendered().is_empty());
    // Closed while it is drawn; the engine finishes all the same
    app.post(CommandRequest::of::<Close>(doc));
    app.k.kernel.pump();
    gate.open();
    app.k.settle().unwrap();
    assert_eq!((app.pictures().count(), word.recorded.closed()), (0, 1));
}

// Ported: $SRC packages/react/test/memory.test.tsx "[F-PERF-14] after the delay a hidden window drops every bitmap but the pinned page and asks the host to release; showing it again cancels a pending release"
#[test]
fn a_test_of_the_whole_app_can_shorten_the_wait_of_a_hidden_window() {
    let delay = Duration::from_millis(50);
    // Only the feature under test
    let mut builder = TestKernelBuilder::default();
    let releases = builder.record::<MemoryRelease>();
    let feature = RenderFeature::new(limits()).with_hidden_delay(delay);
    let mut k = builder.feature(feature).build().unwrap();
    k.run(CommandRequest::of::<Window>(false)).unwrap();
    // Not before the time, and then once
    k.advance(delay / 2).unwrap();
    assert_eq!(releases.all().len(), 0);
    k.advance(delay / 2).unwrap();
    assert_eq!(releases.all().len(), 1);
}

#[test]
fn a_hidden_window_keeps_only_what_is_on_screen() {
    let word = FakePaged::word(9);
    let mut app = App::new(&word);
    let doc = app.open("/a.docx");
    let shown = [page(0, 1.0), near(1, 1.0)];
    app.plan(doc, PictureList::Pages, &shown);
    // A thumbnail on screen stays too
    app.plan(doc, PictureList::Sidebar, &[page(4, 0.2), near(5, 0.2)]);
    assert_eq!(app.pictures().count(), 4);
    // Hidden and shown again before the time is over: nothing happens
    app.run(CommandRequest::of::<Window>(false)).unwrap();
    app.k.advance(Duration::from_millis(29_999)).unwrap();
    app.run(CommandRequest::of::<Window>(true)).unwrap();
    app.k.advance(HIDDEN_DELAY).unwrap();
    assert_eq!((app.releases.all().len(), app.pictures().count()), (0, 4));
    // Hidden for the whole time, and told twice that it is
    app.run(CommandRequest::of::<Window>(false)).unwrap();
    app.k.advance(Duration::from_secs(15)).unwrap();
    app.run(CommandRequest::of::<Window>(false)).unwrap();
    app.k.advance(Duration::from_secs(15)).unwrap();
    assert_eq!(app.releases.all(), [MemoryRelease(MemoryLevel::Background)]);
    assert!(app.picture(doc, &page(0, 1.0)).is_some() && app.picture(doc, &page(4, 0.2)).is_some());
    assert_eq!((app.pictures().count(), app.engine.released()), (2, 1));
}

// Ported: $SRC packages/react/test/memory.test.tsx "[F-PERF-14] a page that scrolled away is no longer pinned and goes with the rest when the window has been hidden"
#[test]
fn a_page_that_scrolled_away_goes_with_the_rest() {
    let mut app = App::new(&FakePaged::word(9));
    let doc = app.open("/a.docx");
    app.plan(doc, PictureList::Pages, &[page(0, 1.0)]);
    // Seen, then passed: kept for scrolling back, but not for ever
    app.plan(doc, PictureList::Pages, &[]);
    assert_eq!(app.pictures().count(), 1);
    // The window hides without it on screen
    app.run(CommandRequest::of::<Window>(false)).unwrap();
    app.k.advance(HIDDEN_DELAY).unwrap();
    assert_eq!((app.releases.all().len(), app.pictures().count()), (1, 0));
}

// Ported: $SRC packages/react/test/react.test.ts "[F-REACT-06] a cancelled or not-found call is 'gone' and ignored; any other failure is still reported"
#[test]
fn only_what_is_gone_is_no_failure() {
    // The rule itself
    assert!(EngineError::Cancelled.is_gone() && EngineError::NotFound { what: "document".into() }.is_gone());
    assert!(!EngineError::Validation { field: "kind".into() }.is_gone() && !EngineError::OutOfMemory.is_gone());
    // The same through the pictures: page 0 is gone, page 1 is broken
    let word = FakePaged::word(3).on_render(|index, _| match index {
        0 => Err(EngineError::NotFound { what: "document".into() }),
        1 => Err(EngineError::CorruptDocument { reason: "x".into() }),
        _ => Ok(()),
    });
    let mut app = App::new(&word);
    let doc = app.open("/a.docx");
    app.plan(doc, PictureList::Pages, &[page(0, 1.0), page(1, 1.0), page(2, 1.0)]);
    let failures = [0, 1, 2].map(|index| app.failure(doc, &page(index, 1.0)));
    assert_eq!(failures, [None, Some("error.corrupt".into()), None]);
}

#[test]
fn a_failed_page_is_tried_again_only_when_it_comes_back() {
    let tries = Arc::new(AtomicU32::new(0));
    // Counts how often the engine is asked
    let count = tries.clone();
    let word = FakePaged::word(3).on_render(move |_, _| {
        count.fetch_add(1, Ordering::SeqCst);
        Err(EngineError::OutOfMemory)
    });
    let mut app = App::new(&word);
    let doc = app.open("/a.docx");
    // Every frame of a scroll plans again: that must not hammer the engine
    for _ in 0..5 {
        app.plan(doc, PictureList::Pages, &[page(0, 1.0)]);
    }
    assert_eq!(tries.load(Ordering::SeqCst), 1);
    // Scrolled away and back
    app.plan(doc, PictureList::Pages, &[]);
    assert_eq!(app.failure(doc, &page(0, 1.0)), None);
    app.plan(doc, PictureList::Pages, &[page(0, 1.0)]);
    assert_eq!(tries.load(Ordering::SeqCst), 2);
}

#[test]
fn two_hundred_pages_scroll_by_within_the_budget() {
    let word = FakePaged::word(200);
    let budget = 40 * MIB;
    let opened = word.clone();
    let mut app = App::with(budget, Box::new(move |_| opened.open()));
    let doc = app.open("/a.docx");
    let mut most = 0;
    for first in 0..198 {
        // Two pages on screen, one near it, as a reader scrolls
        app.plan(doc, PictureList::Pages, &[page(first, 1.5), page(first + 1, 1.5), near(first + 2, 1.5)]);
        let pictures = app.pictures();
        most = most.max(pictures.bytes());
        assert!(pictures.bytes() <= budget, "page {first}: {}", pictures.bytes());
        assert!(app.picture(doc, &page(first, 1.5)).is_some(), "page {first} is blank");
    }
    // Every page was drawn once: the cache served those that stayed
    assert_eq!(word.recorded.rendered().len(), 200);
    assert!(most > budget - 5 * MIB, "the budget was never used: {most}");
}

#[test]
fn thumbnails_never_push_a_page_out() {
    let mut app = App::new(&FakePaged::word(200));
    let doc = app.open("/a.docx");
    app.plan(doc, PictureList::Pages, &[near(0, 1.0)]);
    app.plan(doc, PictureList::Pages, &[]);
    // Far more thumbnails than their cache holds
    for index in 0..60 {
        app.plan(doc, PictureList::Sidebar, &[near(index, 0.6)]);
    }
    assert!(app.picture(doc, &near(0, 1.0)).is_some());
    // The first thumbnails made room for the last
    assert!(app.picture(doc, &near(0, 0.6)).is_none() && app.picture(doc, &near(59, 0.6)).is_some());
    assert!(app.pictures().bytes() <= SMALL_BUDGET + 2 * MIB);
}

#[test]
fn what_scrolls_away_is_stopped_and_its_place_is_taken() {
    let gate = Gate::default();
    let word = gate.close(FakePaged::word(100));
    let mut app = App::new(&word);
    let doc = app.open("/a.docx");
    app.post(plan(doc, PictureList::Pages, &[page(0, 0.5), page(1, 0.5), page(2, 0.5), near(3, 0.5)]));
    app.pump_until(|_| word.recorded.rendered().len() == 1);
    // A jump to the end: none of those is wanted, neither the running ones nor the one that waits
    app.post(plan(doc, PictureList::Pages, &[page(99, 0.5)]));
    app.pump_until(|_| word.recorded.rendered().contains(&99));
    gate.open();
    app.k.settle().unwrap();
    // One was begun, two were stopped before they were, one never left the queue
    assert_eq!(word.recorded.rendered().len(), 2, "{:?}", word.recorded.rendered());
    assert_eq!((app.pictures().count(), app.picture(doc, &page(99, 0.5)).is_some()), (1, true));
}

#[test]
fn the_page_is_drawn_before_the_thumbnails_that_were_asked_for_first() {
    let order = Arc::new(Mutex::new(Vec::new()));
    // The order in which the engine draws
    let log = order.clone();
    let word = FakePaged::word(9).on_render(move |index, _| {
        log.lock().unwrap().push(index);
        Ok(())
    });
    let mut app = App::new(&word);
    let doc = app.open("/a.docx");
    app.post(plan(doc, PictureList::Sidebar, &[page(1, 0.1), page(2, 0.1)]));
    app.k.kernel.pump();
    app.plan(doc, PictureList::Pages, &[page(7, 1.0)]);
    // The clock stands still, so the quiet spell has not passed
    assert_eq!(*order.lock().unwrap(), [7]);
    // The spell takes 80 ms
    app.k.advance(Duration::from_millis(79)).unwrap();
    assert_eq!(*order.lock().unwrap(), [7]);
    app.k.advance(Duration::from_millis(1)).unwrap();
    assert_eq!(*order.lock().unwrap(), [7, 1, 2]);
}

#[test]
fn only_the_document_in_front_is_drawn() {
    let word = FakePaged::word(3);
    let mut app = App::new(&word);
    let first = app.open("/a.docx");
    let second = app.open("/b.docx");
    // A frame of the old tab that came late
    app.plan(first, PictureList::Pages, &[page(0, 1.0)]);
    assert_eq!((word.recorded.rendered().len(), app.pictures().count()), (0, 0));
    app.plan(second, PictureList::Pages, &[page(1, 1.0)]);
    // Back to the first: its page no longer keeps the other one's
    app.run(CommandRequest::of::<Activate>(first)).unwrap();
    app.plan(first, PictureList::Pages, &[page(0, 1.0)]);
    app.run(CommandRequest::of::<Window>(false)).unwrap();
    app.k.advance(HIDDEN_DELAY).unwrap();
    assert!(app.picture(first, &page(0, 1.0)).is_some() && app.picture(second, &page(1, 1.0)).is_none());
}

#[test]
fn slides_have_steps_and_no_tiles_and_sheets_have_no_pictures() {
    let open: Opens = Box::new(|request| match request.name.as_str() {
        "s.xlsx" => FakeSheet::default().open(),
        _ => FakeSlides::new(3, &[], &[]).open(),
    });
    let mut app = App::with(PAGE_BUDGET, open);
    let slides = app.open("/a.docx");
    // The built slide and its second step are two pictures
    let (built, step) = (page(0, 1.0), PictureItem { step: Some(1), ..page(0, 1.0) });
    let tile = PictureItem { area: Some(RectPt { x: 0.0, y: 0.0, w: 9.0, h: 9.0 }), ..page(0, 1.0) };
    app.plan(slides, PictureList::Pages, &[built, step, tile]);
    let (built, step) = (app.picture(slides, &built).unwrap(), app.picture(slides, &step).unwrap());
    assert_eq!((pixels(&built).rgba[0], pixels(&step).rgba[0]), (255, 1));
    assert_eq!(app.failure(slides, &tile).as_deref(), Some("error.validation"));
    // The app draws the grid of a sheet itself
    let sheet = app.open("/s.xlsx");
    app.plan(sheet, PictureList::Pages, &[page(0, 1.0)]);
    assert_eq!(app.failure(sheet, &page(0, 1.0)).as_deref(), Some("error.validation"));
}

#[test]
fn a_picture_with_too_many_pixels_is_refused_before_it_is_drawn() {
    let mut word = FakePaged::word(1);
    // As long as a till receipt: allowed scales, too long a side
    word.size.h = 20_000.0;
    let mut app = App::new(&word);
    let doc = app.open("/a.docx");
    // No scale is no scale either
    let small = Some(RectPt { x: 0.0, y: 0.0, w: 9.0, h: 9.0 });
    let sharp = PictureItem { area: small, ..page(0, limits().max_render_scale + 0.1) };
    let bad = [page(0, 1.0), page(0, 0.0), page(0, -1.0), sharp];
    app.plan(doc, PictureList::Pages, &bad);
    assert!(bad.iter().all(|item| app.failure(doc, item).as_deref() == Some("error.limit")));
    assert!(word.recorded.rendered().is_empty());
    // A part of the same page is small enough
    let tile = PictureItem { area: Some(RectPt { x: 0.0, y: 9000.0, w: 500.0, h: 500.0 }), ..page(0, 1.0) };
    app.plan(doc, PictureList::Pages, &[tile]);
    assert_eq!(size_of(app.picture(doc, &tile)), (500, 500));
}

#[test]
fn sleep_and_lock_release_at_once() {
    let mut app = App::new(&FakePaged::word(3));
    watch_power(&app.k.platform.platform(), app.k.kernel.inbox()).unwrap();
    let doc = app.open("/a.docx");
    app.plan(doc, PictureList::Pages, &[page(0, 1.0), near(1, 1.0)]);
    // The system asks nobody to wait
    app.k.platform.power.emit(PowerEvent::Suspend);
    app.k.settle().unwrap();
    assert_eq!((app.releases.all(), app.pictures().count()), (vec![MemoryRelease(MemoryLevel::Suspend)], 1));
    // Locking counts like sleeping, each time
    app.k.platform.power.emit(PowerEvent::LockScreen);
    app.k.settle().unwrap();
    assert_eq!(app.releases.all(), [MemoryRelease(MemoryLevel::Suspend); 2]);
}

/// Lets `minutes` pass on an idle computer, one look at a time.
fn idle(app: &mut App, from: u64, minutes: u64) {
    // As the system counts: up, until somebody touches it
    for minute in 1..=minutes {
        app.k.platform.power.set_idle_seconds(from + minute * 60);
        app.k.advance(IDLE_POLL).unwrap();
    }
}

#[test]
fn an_idle_computer_releases_once_until_somebody_comes_back() {
    let mut app = App::new(&FakePaged::word(3));
    // Nothing is open: nothing is looked at
    app.k.advance(IDLE_RELEASE).unwrap();
    assert_eq!(app.k.platform.power.idle_reads(), 0);
    app.open("/a.docx");
    idle(&mut app, 0, 4);
    assert_eq!((app.releases.all().len(), app.k.platform.power.idle_reads()), (0, 4));
    // Five minutes: once, however long it goes on
    idle(&mut app, 240, 10);
    assert_eq!(app.releases.all(), [MemoryRelease(MemoryLevel::Background)]);
    // Somebody moved the mouse; the next idle spell counts again
    app.k.platform.power.set_idle_seconds(3);
    app.k.advance(IDLE_POLL).unwrap();
    idle(&mut app, 3, 6);
    assert_eq!(app.releases.all().len(), 2);
}

#[test]
fn a_hidden_window_is_not_watched_for_idleness() {
    let mut app = App::new(&FakePaged::word(3));
    let doc = app.open("/a.docx");
    app.run(CommandRequest::of::<Window>(false)).unwrap();
    idle(&mut app, 0, 10);
    // The one release of the hidden window, and not a single look
    assert_eq!((app.releases.all().len(), app.k.platform.power.idle_reads()), (1, 0));
    app.run(CommandRequest::of::<Window>(true)).unwrap();
    app.k.advance(IDLE_POLL).unwrap();
    assert_eq!((app.releases.all().len(), app.k.platform.power.idle_reads()), (2, 1));
    // Everything closed and given back: nothing polls any more
    app.run(CommandRequest::of::<Close>(doc)).unwrap();
    app.k.advance(IDLE_POLL).unwrap();
    let reads = app.k.platform.power.idle_reads();
    app.k.advance(IDLE_RELEASE).unwrap();
    assert_eq!(app.k.platform.power.idle_reads(), reads);
}

#[test]
fn its_own_steps_are_closed_to_the_ui() {
    let mut app = App::new(&FakePaged::word(3));
    // One open document, so that they could do something
    app.open("/a.docx");
    // Every command that only jobs, timers and events may send
    let steps = [
        ("render.drawn", json!({ "key": "x" })),
        ("render.quietPassed", Value::Null),
        ("render.forget", json!(1)),
        ("render.release", Value::Null),
        ("render.hidden", Value::Null),
        ("render.watchIdle", Value::Null),
        ("render.lookIdle", Value::Null),
        ("render.idleFor", json!(1)),
        ("render.suspended", Value::Null),
    ];
    // Well-formed, so nothing but the origin can refuse them
    for (id, params) in steps {
        let result = app.run(CommandRequest::named(id, params));
        assert!(matches!(result, Err(CommandError::Forbidden { .. })), "{id}: {result:?}");
    }
}
