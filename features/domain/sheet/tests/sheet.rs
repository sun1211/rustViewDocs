//! `sheet` with the real kernel, `documents`, `view` and `selection`, and a UI that says which cells are on screen.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use vd_contracts::{
    CellRange, CellView, DocId, Drawing, EngineCapabilities, EngineDocument, EngineError, EngineOpenRequest, Freeze,
    KindCapabilities, MemoryLevel, MemoryRelease, OpenDocument, OpenDocuments, OpenLimits, Origin, RectCss, SheetChart,
    SheetImage, SheetPicture, Warning, WarningCode,
};
use vd_feature_documents::{Close, DocumentsFeature, Open, OpenParams};
use vd_feature_interaction::InteractionFeature;
use vd_feature_notifications::{Notifications, NotificationsFeature};
use vd_feature_recents::RecentsFeature;
use vd_feature_selection::{Copy, SelectionFeature};
use vd_feature_settings::SettingsFeature;
use vd_feature_sheet::{
    GoTo, GoToParams, Look, LookParams, MAX_STAT_CELLS, MAX_TILES, Recalc, Select, SelectParams, SheetFeature,
    SheetView, Tiles,
};
use vd_feature_view::{View, ViewFeature};
use vd_formats::{LimitsProfile, limits_for};
use vd_grid_view::stats::quick_stats;
use vd_kernel::{Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, InstallError, Installer};
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::{FakePaged, FakeSheet};
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};

fn limits() -> OpenLimits {
    limits_for(LimitsProfile::Desktop)
}

/// The memory watch of `render`, in one command.
struct Sleep;

impl Command for Sleep {
    const ID: &'static str = "test.release";
    type Params = MemoryLevel;
    type Output = ();

    fn metadata() -> CommandMeta {
        CommandMeta::default()
    }

    fn run(ctx: &mut Ctx<'_>, level: MemoryLevel) -> Result<(), CommandError> {
        ctx.emit(MemoryRelease(level));
        Ok(())
    }
}

struct TestFeature;

impl Feature for TestFeature {
    fn id(&self) -> &'static str {
        "test"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        installer.command::<Sleep>()
    }
}

struct App {
    k: TestKernel,
    doc: DocId,
}

impl App {
    /// The app with one open file that the engine reads as `open` says.
    fn with(can_recalc: bool, open: impl Fn() -> EngineDocument + Send + Sync + 'static) -> Self {
        let platform = FakePlatform::default();
        // A valid package; the engine decides what is in it
        let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
        platform.files.add("/a.docx", "a.docx", &file);
        let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
        let sheet = KindCapabilities { recalc: can_recalc, ..KindCapabilities::default() };
        let capabilities = EngineCapabilities { word, sheet, ..EngineCapabilities::default() };
        let engine = FakeEngine::default().with_capabilities(capabilities).with_open(move |_, _| Ok(open()));
        let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
        // The features an open needs, those a sheet talks to, and the one under test
        let builder = builder.feature(DocumentsFeature::new(limits())).feature(InteractionFeature);
        let builder = builder.feature(SettingsFeature).feature(RecentsFeature).feature(ViewFeature);
        let builder = builder.feature(NotificationsFeature).feature(SelectionFeature).feature(TestFeature);
        let k = builder.feature(SheetFeature::new(limits())).build().unwrap();
        let mut app = Self { k, doc: DocId(0) };
        app.open();
        app
    }

    /// A workbook on screen: its sizes are read, no cells yet.
    fn new(book: &FakeSheet) -> Self {
        let book = book.clone();
        let mut app = Self::with(true, move || book.clone().open());
        // The first frame of the tab
        app.look(0, &[]);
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

    /// The UI shows these cells of this tab.
    fn look(&mut self, sheet: u32, ranges: &[CellRange]) {
        let params = LookParams { doc: self.doc, sheet, ranges: ranges.to_vec(), scale: 1.0 };
        self.run(CommandRequest::of::<Look>(params)).unwrap();
    }

    fn select(&mut self, row: u32, col: u32, range: CellRange) -> Result<Value, CommandError> {
        self.run(CommandRequest::of::<Select>(SelectParams { doc: self.doc, row, col, range }))
    }

    fn go_to(&mut self, sheet: u32, row: u32, col: u32) -> Result<Value, CommandError> {
        self.run(CommandRequest::of::<GoTo>(GoToParams { doc: self.doc, sheet, row, col }))
    }

    fn view(&self) -> SheetView {
        self.k.kernel.read().document::<SheetView>(self.doc).unwrap().clone()
    }

    fn document(&self) -> Arc<OpenDocument> {
        self.k.kernel.read().slice::<OpenDocuments>().unwrap().get(self.doc).unwrap().clone()
    }

    fn cell(&self, sheet: u32, row: u32, col: u32) -> Option<CellView> {
        self.k.kernel.read().slice::<Tiles>().unwrap().cell(self.doc, sheet, row, col).cloned()
    }

    fn text(&self, row: u32, col: u32) -> Option<String> {
        self.cell(0, row, col).map(|cell| cell.text)
    }

    fn tiles(&self) -> usize {
        self.k.kernel.read().slice::<Tiles>().unwrap().count()
    }
}

fn range(first_row: u32, first_col: u32, last_row: u32, last_col: u32) -> CellRange {
    CellRange { first_row, first_col, last_row, last_col }
}

/// The first cells of the windows that were read, sorted.
fn asked(book: &FakeSheet) -> Vec<(u32, u32)> {
    // Jobs run side by side, so the order says nothing
    let mut asked: Vec<_> =
        book.windows.lock().unwrap().iter().map(|(_, range)| (range.first_row, range.first_col)).collect();
    asked.sort_unstable();
    asked
}

// Ported: $SRC packages/react/test/react.test.ts "[F-REACT-04] fetches only tiles that intersect the used area, once each"
#[test]
fn only_the_used_cells_are_read_and_only_once() {
    let book = FakeSheet::sized(100, 40);
    let mut app = App::new(&book);
    assert!(asked(&book).is_empty());
    // Far more than the sheet has: two tiles by two
    let everything = range(0, 0, 1_000_000, 16_000);
    app.look(0, &[everything]);
    app.look(0, &[everything]);
    assert_eq!(asked(&book), [(0, 0), (0, 32), (64, 0), (64, 32)]);
    // Read from the state, without a question
    assert_eq!((app.text(0, 0).as_deref(), app.text(64, 32).as_deref()), (Some("r0"), Some("r64")));
    assert_eq!(app.cell(0, 5, 5), None);
}

// Ported: $SRC packages/react/test/react.test.ts "[F-REACT-04] a range wholly outside the used area requests nothing, and dispose cancels"
#[test]
fn the_empty_rest_of_a_sheet_and_a_closed_one_are_not_read() {
    let begun = Arc::new(AtomicBool::new(false));
    let (flag, go_on) = (begun.clone(), Arc::new(AtomicBool::new(false)));
    let gate = go_on.clone();
    // Two columns of tiles; the first window waits for the test
    let book = FakeSheet::sized(10, 40).on_window(move |_, _| {
        flag.store(true, Ordering::SeqCst);
        while !gate.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        Ok(())
    });
    let mut app = App::new(&book);
    // Far below and far to the right
    app.look(0, &[range(500, 500, 600, 600)]);
    assert!(asked(&book).is_empty());
    // Closed while the first is being read: the second, which waits for the workbook, is never asked for
    let look = LookParams { doc: app.doc, sheet: 0, ranges: vec![range(0, 0, 5, 39)], scale: 1.0 };
    app.k.kernel.inbox().post(CommandRequest::of::<Look>(look), Origin::Ui);
    pump_until(&mut app, &begun);
    app.k.kernel.inbox().post(CommandRequest::of::<Close>(app.doc), Origin::Ui);
    app.k.kernel.pump();
    app.k.kernel.pump();
    go_on.store(true, Ordering::SeqCst);
    app.k.settle().unwrap();
    assert_eq!((asked(&book).len(), app.tiles()), (1, 0));
}

#[test]
fn a_little_more_than_the_screen_is_read_and_each_tile_once() {
    let (begun, go_on) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let (flag, gate) = (begun.clone(), go_on.clone());
    // The engine waits for the test
    let book = FakeSheet::sized(1000, 100).on_window(move |_, _| {
        flag.store(true, Ordering::SeqCst);
        while !gate.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        Ok(())
    });
    let mut app = App::new(&book);
    // The next tiles are 40 rows and 8 columns away or nearer: above and on the left, not below and on the right
    let look = |app: &mut App| {
        let look = LookParams { doc: app.doc, sheet: 0, ranges: vec![range(230, 39, 240, 50)], scale: 1.0 };
        app.k.kernel.inbox().post(CommandRequest::of::<Look>(look), Origin::Ui);
    };
    look(&mut app);
    pump_until(&mut app, &begun);
    // More frames while the engine is still at the first tile
    (0..5).for_each(|_| look(&mut app));
    app.k.kernel.pump();
    go_on.store(true, Ordering::SeqCst);
    app.k.settle().unwrap();
    assert_eq!(asked(&book), [(128, 0), (128, 32), (192, 0), (192, 32), (256, 0), (256, 32)]);
}

/// Pumps until a job has begun.
fn pump_until(app: &mut App, begun: &AtomicBool) {
    // Reached only when something hangs
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while !begun.load(Ordering::SeqCst) {
        assert!(std::time::Instant::now() < end, "the engine was not asked");
        app.k.kernel.pump();
        std::thread::yield_now();
    }
}

// Ported: $SRC packages/react/test/react.test.ts "[F-PERF-15] scrolling a 200,000-row sheet from top to bottom never holds more than the cap, and scrolling back fetches the first tiles again"
#[test]
fn scrolling_through_a_huge_sheet_keeps_no_more_than_the_cap() {
    let book = FakeSheet::sized(200_000, 40);
    let mut app = App::new(&book);
    let mut most = 0;
    // A screen of 128 rows at a time, to the very end
    for row in (0..200_000).step_by(128) {
        app.look(0, &[range(row, 0, row + 127, 39)]);
        most = most.max(app.tiles());
    }
    // The sheet has 6250 tiles
    assert_eq!((most, MAX_TILES), (256, 256));
    assert_eq!(app.text(199_936, 0).as_deref(), Some("r199936"));
    assert_eq!(app.text(0, 0), None);
    // Back at the top the first tile is read a second time
    let reads = |book: &FakeSheet| asked(book).iter().filter(|at| **at == (0, 0)).count();
    assert_eq!(reads(&book), 1);
    app.look(0, &[range(0, 0, 29, 39)]);
    assert_eq!((reads(&book), app.text(0, 0).as_deref()), (2, Some("r0")));
}

// Ported: $SRC packages/react/test/react.test.ts "[F-PERF-15] the tiles in view are never evicted, however old, and a failed tile is not requested again in a loop"
#[test]
fn what_is_on_screen_is_never_dropped_and_a_failure_is_not_repeated() {
    // A frozen strip keeps the first tile on screen while everything else scrolls past the cap
    let book = FakeSheet::sized(100_000, 32);
    let mut app = App::new(&book);
    for tile in 1..u32::try_from(MAX_TILES).unwrap() + 40 {
        app.look(0, &[range(tile * 64 + 45, 0, tile * 64 + 50, 31), range(0, 0, 0, 31)]);
    }
    assert_eq!(app.tiles() as u64, MAX_TILES);
    assert_eq!(app.text(0, 0).as_deref(), Some("r0"));
    assert_eq!(asked(&book).iter().filter(|at| **at == (0, 0)).count(), 1);
    // A tile that cannot be read is empty, and is not asked for with every frame
    let broken = FakeSheet::default().on_window(|_, _| Err(EngineError::Validation { field: "range".into() }));
    let mut app = App::new(&broken);
    app.look(0, &[range(0, 0, 3, 2)]);
    app.look(0, &[range(0, 0, 3, 2)]);
    assert_eq!((broken.windows.lock().unwrap().len(), app.cell(0, 0, 0)), (1, None));
}

// Ported: $SRC packages/core/test/services/other-services.test.ts "[F-CORE-06] sheet service fetches 64-row bands once and caps windows"
#[test]
fn a_band_is_read_once_and_a_hostile_sheet_asks_for_a_limited_number() {
    let book = FakeSheet::default();
    let mut app = App::new(&book);
    // Two ranges of the same band
    app.look(0, &[range(0, 0, 1, 2)]);
    app.look(0, &[range(2, 0, 3, 2)]);
    assert_eq!(*book.windows.lock().unwrap(), [(0, range(0, 0, 63, 31))]);
    // A tab that does not exist
    let look = LookParams { doc: app.doc, sheet: 5, ranges: vec![range(0, 0, 1, 1)], scale: 1.0 };
    let error = app.run(CommandRequest::of::<Look>(look)).unwrap_err();
    assert_eq!(error, EngineError::Validation { field: "sheet".into() }.into());
    // Columns and rows without a size: 17 billion cells are on screen at once
    let hostile = FakeSheet::sized(1_048_576, 16_384);
    let mut app = App::new(&hostile);
    app.look(0, &[range(0, 0, 1_048_575, 16_383)]);
    let windows = hostile.windows.lock().unwrap().clone();
    assert_eq!(windows.len(), 1024);
    assert!(windows.iter().all(|(_, r)| (r.last_row - r.first_row, r.last_col - r.first_col) == (63, 31)));
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-06] serves sheet geometry, windows, cell info and recalculation"
#[test]
fn a_workbook_shows_its_cells_and_recalculates() {
    let book = FakeSheet::default();
    let mut app = App::new(&book);
    let data = app.view().data.unwrap();
    assert_eq!(data.metrics.geometry().freeze, Some(Freeze { rows: 1, cols: 0 }));
    assert_eq!(data.styles.len(), 1);
    app.look(0, &[range(0, 0, 3, 2)]);
    let texts = [(0, 0), (0, 1), (1, 0), (1, 1)].map(|(row, col)| app.text(row, col).unwrap());
    assert_eq!(texts, ["Item", "Q1", "Row 1", "11"]);
    // The formula bar follows the active cell
    app.select(1, 1, range(1, 1, 1, 1)).unwrap();
    assert_eq!(app.view().info.unwrap().formula.as_deref(), Some("=1*10+1"));
    // Recalculating changes values, so everything is read again
    let (revision, windows) = (app.document().revision, book.windows.lock().unwrap().len());
    app.run(CommandRequest::of::<Recalc>(app.doc)).unwrap();
    assert_eq!(*book.recalculated.lock().unwrap(), [None]);
    assert_eq!(app.document().revision, revision + 1);
    assert_eq!((book.windows.lock().unwrap().len(), book.sized.lock().unwrap().len()), (windows + 1, 2));
    // The selection is still there, and the reader is told
    let view = app.view();
    assert_eq!((view.is_recalculating, view.selection.active.row, view.info.is_some()), (false, 1, true));
    let message = app.k.kernel.read().slice::<Notifications>().unwrap().items[0].message.clone();
    assert_eq!(message, "Recalculated");
    // Copied as text with tabs
    app.select(0, 0, range(0, 0, 1, 1)).unwrap();
    app.run(CommandRequest::of::<Copy>(app.doc)).unwrap();
    assert_eq!(app.k.platform.clipboard.text(), "Item\tQ1\nRow 1\t11");
}

// Ported: $SRC packages/core/test/services/other-services.test.ts "[F-SHEET-11] recalc is capability-gated"
#[test]
fn an_engine_that_cannot_recalculate_is_not_asked() {
    let book = FakeSheet::default();
    let open = book.clone();
    // The same engine without the ability
    let mut app = App::with(false, move || open.clone().open());
    app.run(CommandRequest::of::<Recalc>(app.doc)).unwrap();
    // Refused, said, and nothing is read again
    let view = app.view();
    assert_eq!((view.is_recalculating, view.failure.unwrap().key.as_str()), (false, "error.unsupported-on-platform"));
    assert!(book.recalculated.lock().unwrap().is_empty());
    assert_eq!(app.document().revision, 0);
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-06] sums and averages numeric cells and counts non-empty ones"
#[test]
fn the_sums_count_what_a_cell_shows() {
    let cell = |text: &str, numeric| CellView {
        text: text.into(),
        numeric,
        // The rest does not matter here
        row: 0,
        col: 0,
        color: None,
        style_id: 0,
        cf: None,
        error: None,
    };
    // Thousands, a currency, and a negative number in parentheses
    let stats = quick_stats(&[
        cell("1,200", true),
        cell("$5.50", true),
        cell("(3)", true),
        cell("abc", false),
        cell("", false),
    ]);
    assert_eq!((stats.count, stats.numeric_count, stats.sum), (4, 3, 1202.5));
    assert!((stats.average.unwrap() - 1202.5 / 3.0).abs() < 1e-9);
    // No number, no mean
    assert_eq!(quick_stats(&[cell("x", false)]).average, None);
}

#[test]
fn the_sums_follow_the_selection_and_the_cells_that_come() {
    let mut app = App::new(&FakeSheet::default());
    // Selected before the cells are there
    app.select(1, 1, range(1, 1, 2, 2)).unwrap();
    assert_eq!(app.view().stats.unwrap().count, 0);
    app.look(0, &[range(0, 0, 3, 2)]);
    let stats = app.view().stats.unwrap();
    assert_eq!((stats.count, stats.sum, stats.average), (4, 66.0, Some(16.5)));
    // One cell sums up nothing, and more than the limit is not summed
    app.select(1, 1, range(1, 1, 1, 1)).unwrap();
    assert_eq!(app.view().stats, None);
    let rows = u32::try_from(MAX_STAT_CELLS).unwrap();
    app.select(0, 0, range(0, 0, rows - 1, 0)).unwrap();
    assert_eq!(app.view().stats.unwrap().count, 4);
    app.select(0, 0, range(0, 0, rows, 0)).unwrap();
    assert_eq!(app.view().stats, None);
}

// Ported: $SRC packages/core/test/services/memory.test.ts "[F-PERF-14] 'suspend' also forgets the cell bands of sheets, 'background' does not; the search index stays in both"
// The search index is the business of `search` (P4-14)
#[test]
fn sleep_forgets_the_cells_that_are_not_on_screen() {
    let book = FakeSheet::sized(1000, 10);
    let mut app = App::new(&book);
    let (top, bottom) = (range(0, 0, 5, 9), range(900, 0, 905, 9));
    app.look(0, &[top]);
    app.look(0, &[bottom]);
    let reads = asked(&book).len();
    // A hidden window keeps them
    app.run(CommandRequest::of::<Sleep>(MemoryLevel::Background)).unwrap();
    app.look(0, &[top]);
    assert_eq!(asked(&book).len(), reads);
    // Sleep keeps what is on screen; the rest is read again, with the same cells
    app.run(CommandRequest::of::<Sleep>(MemoryLevel::Suspend)).unwrap();
    assert_eq!((app.text(0, 0).as_deref(), app.text(896, 0)), (Some("r0"), None));
    app.look(0, &[bottom]);
    assert!(asked(&book).len() > reads);
    assert_eq!(app.text(896, 0).as_deref(), Some("r896"));
}

// Ported: $SRC packages/core/test/services/memory.test.ts "[F-VIEWER-16] a sheet that cannot be read when it is first shown reaches the snapshot as a late warning, once per sheet"
#[test]
fn a_damaged_sheet_is_reported_when_it_is_first_shown() {
    let skipped = |count| Warning { code: WarningCode::SheetSkipped, count };
    let mut book = FakeSheet::default();
    book.is_damaged = true;
    // One was known at the open
    book.warnings = Arc::new(Mutex::new(vec![skipped(1)]));
    let mut app = App::new(&book);
    assert_eq!((app.document().warnings.clone(), app.document().late_warnings.len()), (vec![skipped(1)], 0));
    // The second sheet adds one, which the dialog after the open could not list
    app.look(1, &[]);
    assert_eq!(app.document().warnings, [skipped(2)]);
    assert_eq!(app.document().late_warnings.len(), 1);
    assert_eq!(app.document().late_warnings[0].code, WarningCode::SheetSkipped);
    // Going there and back says nothing new and reads nothing again
    let before = app.document();
    app.look(0, &[]);
    app.look(1, &[]);
    assert_eq!(app.document().late_warnings, before.late_warnings);
    assert_eq!(*book.sized.lock().unwrap(), [0, 1]);
}

#[test]
fn a_real_window_equals_the_oracle() {
    use vd_contracts::{CancelToken, CivilDateTime, DocumentEngine};
    let files = vd_test_support::corpus::manifest().unwrap();
    let file = files.iter().find(|file| file.path == "sheet/a-0a07c2f1.xlsx").unwrap();
    let bytes = file.bytes().unwrap();
    // The real engine on a real workbook
    let mut app = App::with(true, move || {
        let today = CivilDateTime { year: 2026, month: 1, day: 2, hour: 3, minute: 4, second: 5 };
        let name = "a.xlsx".into();
        let request =
            EngineOpenRequest { name, bytes: bytes.as_slice().into(), password: None, limits: limits(), today };
        vd_engine::RustEngine::new().open(request, &CancelToken::default()).unwrap()
    });
    // The export holds A1:Z200
    app.look(0, &[]);
    app.look(0, &[range(0, 0, 199, 25)]);
    // Cell by cell, as the painter reads them
    let cells = (0..200).flat_map(|row| (0..26).map(move |col| (row, col)));
    let cells: Vec<CellView> = cells.filter_map(|(row, col)| app.cell(0, row, col)).collect();
    let want = vd_test_support::oracle::Oracle::of(file).json("window/0.json").unwrap();
    assert!(cells.len() > 10, "{}", cells.len());
    assert_eq!(vd_test_support::oracle::differences(&want, &json!(cells)), Vec::<String>::new());
}

#[test]
fn a_jump_to_another_sheet_lands_when_that_sheet_is_shown() {
    let mut app = App::new(&FakeSheet::default());
    app.go_to(1, 7, 2).unwrap();
    // `view` was asked for the tab; the first sheet is still on screen, as it was
    let tab = |app: &App| app.k.kernel.read().document::<View>(app.doc).unwrap().sheet;
    assert_eq!((tab(&app), app.view().selection.active.row, app.view().reveal.number), (1, 0, 0));
    app.look(1, &[]);
    let view = app.view();
    assert_eq!((view.selection.active.row, view.selection.active.col), (7, 2));
    assert_eq!((view.reveal.number, view.reveal.cell), (1, view.selection.active));
    // On the sheet that is shown it lands at once; the same cell again scrolls again
    app.go_to(1, 7, 2).unwrap();
    assert_eq!(app.view().reveal.number, 2);
    // A jump whose sheet never came is over: the next sheet starts at A1
    app.go_to(0, 3, 3).unwrap();
    app.look(1, &[]);
    app.go_to(0, 3, 3).unwrap();
    app.look(0, &[]);
    assert_eq!(app.view().selection.active.row, 3);
    app.look(1, &[]);
    assert_eq!((app.view().selection.active.row, app.view().reveal.number), (0, 3));
}

#[test]
fn a_jump_that_was_overtaken_by_another_tab_is_forgotten() {
    let mut app = App::new(&FakeSheet::default());
    app.look(1, &[]);
    // Aimed at the first sheet before the UI has shown it, then the reader opens a new version of the second
    app.go_to(0, 3, 3).unwrap();
    app.open();
    app.go_to(1, 5, 5).unwrap();
    app.look(0, &[]);
    app.look(1, &[]);
    // Both jumps are over
    assert_eq!((app.view().selection.active.row, app.view().reveal.number), (0, 0));
}

#[test]
fn cells_outside_a_sheet_cannot_be_selected() {
    let mut app = App::new(&FakeSheet::default());
    let refused = |field: &str| Err::<Value, _>(EngineError::Validation { field: field.into() }.into());
    // One past the last row and column
    assert_eq!(app.select(1_048_576, 0, range(0, 0, 1_048_576, 0)), refused("cell"));
    assert_eq!(app.select(0, 0, range(0, 0, 0, 16_384)), refused("cell"));
    assert_eq!(app.go_to(0, 0, 16_384), refused("cell"));
    assert_eq!(app.go_to(2, 0, 0), refused("sheet"));
    // The active cell belongs to the range
    assert_eq!(app.select(5, 5, range(0, 0, 4, 4)), refused("range"));
    assert_eq!(app.view().selection.active.row, 0);
    app.select(1_048_575, 16_383, range(0, 0, 1_048_575, 16_383)).unwrap();
}

#[test]
fn a_recalculation_that_takes_too_long_is_given_up() {
    let begun = Arc::new(AtomicBool::new(false));
    let flag = begun.clone();
    // Ends only when it is cancelled
    let book = FakeSheet::default().on_recalc(move |cancel| {
        flag.store(true, Ordering::SeqCst);
        while !cancel.is_cancelled() {
            std::thread::yield_now();
        }
        Err(EngineError::Cancelled)
    });
    let mut app = App::new(&book);
    app.k.kernel.inbox().post(CommandRequest::of::<Recalc>(app.doc), Origin::Ui);
    pump_until(&mut app, &begun);
    // A second click does not start it over
    app.k.kernel.inbox().post(CommandRequest::of::<Recalc>(app.doc), Origin::Ui);
    app.k.kernel.pump();
    app.k.platform.clock.advance(Duration::from_millis(limits().max_open_millis - 1));
    app.k.kernel.pump();
    assert!(app.view().is_recalculating);
    // At the limit
    app.k.advance(Duration::from_millis(1)).unwrap();
    let view = app.view();
    assert_eq!((view.is_recalculating, view.failure.unwrap().key.as_str()), (false, "error.timeout"));
    assert_eq!((book.recalculated.lock().unwrap().len(), app.document().revision), (1, 0));
}

#[test]
fn a_finished_recalculation_is_not_called_late_afterwards() {
    let mut app = App::new(&FakeSheet::default());
    app.run(CommandRequest::of::<Recalc>(app.doc)).unwrap();
    // The time it could have taken
    app.k.advance(Duration::from_millis(limits().max_open_millis)).unwrap();
    assert_eq!(app.view().failure, None);
}

#[test]
fn two_workbooks_do_not_share_cells() {
    let mut app = App::new(&FakeSheet::sized(200, 10));
    app.look(0, &[range(0, 0, 9, 9)]);
    // Ten more, so that one number begins with another
    let first = app.doc;
    for _ in 0..10 {
        app.open();
        app.look(0, &[]);
        app.look(0, &[range(0, 0, 9, 9)]);
    }
    let last = app.doc;
    assert!(last.0.to_string().starts_with(&first.0.to_string()));
    app.run(CommandRequest::of::<Close>(first)).unwrap();
    // Only the cells of the closed one are gone
    assert_eq!((app.text(0, 0).as_deref(), app.tiles()), (Some("r0"), 10));
}

#[test]
fn cells_nobody_asked_for_are_not_kept() {
    // The engine answers backwards, with a cell of another tile among the others
    let mut book = FakeSheet::default();
    book.is_wild = true;
    let mut app = App::new(&book);
    app.look(0, &[range(0, 0, 3, 2)]);
    assert_eq!((app.text(0, 0).as_deref(), app.text(3, 2).as_deref()), (Some("Item"), Some("32")));
    // All that is selected: the twelve cells of the block, not the stray one
    app.select(0, 0, range(0, 0, 200, 2)).unwrap();
    assert_eq!(app.view().stats.unwrap().count, 12);
}

#[test]
fn a_document_of_pages_has_no_cells() {
    let mut app = App::with(true, || FakePaged::word(2).open());
    let look = LookParams { doc: app.doc, sheet: 0, ranges: Vec::new(), scale: 1.0 };
    let error = Err(EngineError::Validation { field: "kind".into() }.into());
    assert_eq!(app.run(CommandRequest::of::<Look>(look)), error);
    // Laid out again, it says nothing to `sheet` that would fail
    assert_eq!(app.run(CommandRequest::of::<Recalc>(app.doc)), error);
    app.run(CommandRequest::named("view.change", json!({ "doc": app.doc, "patch": { "markup": false } }))).unwrap();
}

#[test]
fn a_tab_that_does_not_exist_is_refused() {
    let mut app = App::new(&FakeSheet::default());
    // Two tabs: 0 and 1
    let look = LookParams { doc: app.doc, sheet: 2, ranges: Vec::new(), scale: 1.0 };
    let refused = app.run(CommandRequest::of::<Look>(look)).unwrap_err();
    assert!(format!("{refused:?}").contains("validation"), "{refused:?}");
    // The one on screen stays
    assert_eq!((app.view().sheet, app.view().failure), (Some(0), None));
}

#[test]
fn its_own_steps_are_closed_to_the_ui() {
    let mut app = App::new(&FakeSheet::default());
    let doc = app.doc;
    // A tile of the open sheet
    let place = json!({ "doc": doc, "sheet": 0, "row": 0, "col": 0 });
    // Every command that only jobs, timers and events may send
    let steps = [
        ("sheet.dataRead", json!({ "doc": doc, "sheet": 0 })),
        ("sheet.tileRead", json!({ "place": place })),
        ("sheet.pictureRead", json!({ "doc": doc, "sheet": 0, "picture": { "image": 0 }, "scale": 1.0 })),
        ("sheet.infoRead", json!({ "doc": doc })),
        ("sheet.recalculated", json!({ "doc": doc })),
        ("sheet.timedOut", json!(doc)),
        ("sheet.again", json!(doc)),
        ("sheet.forget", json!(doc)),
        ("sheet.release", Value::Null),
    ];
    // None may succeed
    for (id, params) in steps {
        let result = app.run(CommandRequest::named(id, params));
        assert!(matches!(result, Err(CommandError::Forbidden { .. })), "{id}: {result:?}");
    }
}

/// A sheet with a picture in its first rows and one in row 500, 100 by 50 px each.
fn with_pictures() -> FakeSheet {
    let mut book = FakeSheet::sized(1000, 10);
    let at = |y: f64| RectCss { x: 10.0, y, w: 100.0, h: 50.0 };
    // 20 px for each row
    let image = |y| SheetImage { rect: at(y), mime: "image/png".into(), bytes: b"png".as_slice().into() };
    book.objects.images = vec![image(0.0), image(10_000.0)];
    book
}

/// The pictures that are kept, with their scales.
fn drawn(app: &App) -> Vec<(SheetPicture, f64)> {
    app.view().pictures.iter().map(|(at, picture)| (*at, picture.scale)).collect()
}

fn look_at(app: &mut App, first_row: u32, scale: f64) {
    // About a screen
    let ranges = vec![range(first_row, 0, first_row + 30, 9)];
    app.run(CommandRequest::of::<Look>(LookParams { doc: app.doc, sheet: 0, ranges, scale })).unwrap();
}

#[test]
fn pictures_are_drawn_once_for_each_scale_and_only_while_they_are_in_view() {
    let book = with_pictures();
    let asked = || book.pictures.lock().unwrap().clone();
    let mut app = App::new(&book);
    assert!(asked().is_empty());
    let (top, low) = (SheetPicture::Image(0), SheetPicture::Image(1));
    // Twice the same screen, then a little further: nothing new
    [0, 0, 5].into_iter().for_each(|row| look_at(&mut app, row, 1.5));
    assert_eq!((asked(), drawn(&app)), (vec![(top, 1.5)], vec![(top, 1.5)]));
    assert_eq!(app.view().pictures[&top].bitmap.width, 150);
    // A zoom
    look_at(&mut app, 0, 3.0);
    assert_eq!((asked().len(), drawn(&app)), (2, vec![(top, 3.0)]));
    // Far down there is the other one
    look_at(&mut app, 490, 3.0);
    assert_eq!(drawn(&app), [(low, 3.0)]);
    // Nothing of this sheet on the next one
    app.look(1, &[]);
    assert!(drawn(&app).is_empty());
}

#[test]
fn a_huge_or_highly_zoomed_picture_gets_fewer_pixels() {
    let mut book = with_pictures();
    // Both at the top
    book.objects.images[0].rect = RectCss { x: 0.0, y: 0.0, w: 8000.0, h: 8000.0 };
    book.objects.images[1].rect = RectCss { x: 0.0, y: 0.0, w: 4000.0, h: 1.0 };
    let mut app = App::new(&book);
    look_at(&mut app, 0, 12.0);
    let view = app.view();
    let size = |at| view.pictures.get(&SheetPicture::Image(at)).map(|p| (p.bitmap.width, p.bitmap.height)).unwrap();
    // By its area, and by its longest side
    assert_eq!(size(0), (2048, 2048));
    assert_eq!(size(1), (8192, 3));
}

#[test]
fn a_picture_that_cannot_be_drawn_is_left_out_and_not_asked_for_again() {
    let mut book = with_pictures();
    let rect = book.objects.images[0].rect;
    let drawing = Drawing { width: 1.0, height: 1.0, items: Vec::new() };
    book.objects.charts = vec![SheetChart { rect, title: None, drawing }];
    book.is_picture_damaged = true;
    let mut app = App::new(&book);
    // The same screen twice
    look_at(&mut app, 0, 1.0);
    look_at(&mut app, 0, 1.0);
    // The chart and the picture, once each
    assert_eq!((book.pictures.lock().unwrap().len(), drawn(&app)), (2, vec![]));
}

#[test]
fn a_new_version_of_the_workbook_draws_its_pictures_again() {
    let book = with_pictures();
    let mut app = App::new(&book);
    look_at(&mut app, 0, 1.0);
    // Everything is read again, without a word from the screen
    app.run(CommandRequest::of::<Recalc>(app.doc)).unwrap();
    assert_eq!(book.pictures.lock().unwrap().len(), 2);
    assert_eq!(drawn(&app), [(SheetPicture::Image(0), 1.0)]);
}
