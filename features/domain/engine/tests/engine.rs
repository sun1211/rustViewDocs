//! The engine feature in the test kernel: supervision, fonts, capabilities, remote documents; then with a real child.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use std::fmt::Debug;
use std::io::{PipeWriter, Write, pipe};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use vd_contracts::{
    AreaRenderRequest, CancelToken, CellRange, CivilDateTime, DocumentEngine, ENGINE_API_VERSION, EngineCapabilities,
    EngineDetection, EngineDocument, EngineError, EngineOpenRequest, EngineRestarted, EngineStatus, FindOptions,
    FontFile, FontStyle, HandleBase, KindCapabilities, MediaItem, MediaKind, MemoryLevel, MemoryRelease, Origin,
    PageRenderRequest, PagedHandle, PaperTheme, PdfView, PointPt, Pos, RectCss, RectPt, SheetImage, SheetPicture,
    ShowStartOptions, SizePt, SlideRenderRequest, Warning, WarningCode, WordMode, WordView,
};
use vd_feature_engine::{EngineFeature, ReleaseMemory, RemoteEngine, Start};
use vd_formats::{LimitsProfile, limits_for};
use vd_ipc::{CallTimes, EngineStats, serve};
use vd_kernel::{Command, CommandError, CommandRequest, Ctx, Feature, InstallError, Installer};
use vd_platform::fake::FakePlatform;
use vd_platform::native::ProcessEngineHost;
use vd_platform::{EngineChild, EngineExit, EngineHost, EngineProcess, ExitListener};
use vd_test_support::documents::{FakePaged, FakeSheet, FakeSlides};
use vd_test_support::kernel::{FakeEngine, Recorded, TestKernel, TestKernelBuilder};
use vd_viewer_model::capabilities::{PlatformCapabilities, Support, ViewerFeature};
use vd_viewer_model::host_policy::{RESTART_DELAYS_MS, RESTART_WINDOW_MS};

/// Longer than anything here takes; reached only when something hangs.
const WAIT: Duration = Duration::from_secs(20);

/// An engine "process" that is a thread of this one. Every start serves the engine `make` gives for it.
struct ThreadHost {
    make: Box<dyn Fn(usize) -> Arc<FakeEngine> + Send + Sync>,
    /// One per start: writing garbage into it ends that engine, as a crash would.
    inputs: Mutex<Vec<PipeWriter>>,
}

impl ThreadHost {
    fn new(make: impl Fn(usize) -> Arc<FakeEngine> + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self { make: Box::new(make), inputs: Mutex::default() })
    }

    fn spawned(&self) -> usize {
        self.inputs.lock().unwrap().len()
    }

    fn crash(&self) {
        self.inputs.lock().unwrap().last().unwrap().write_all(&[0xff; 9]).unwrap();
    }
}

struct Thread(PipeWriter);

impl EngineProcess for Thread {
    fn id(&self) -> u32 {
        0
    }

    fn kill(&self) -> Result<(), EngineError> {
        // It may have ended already
        (&self.0).write_all(&[0xff; 9]).unwrap_or_default();
        Ok(())
    }
}

impl EngineHost for ThreadHost {
    fn spawn(&self, on_exit: ExitListener) -> Result<EngineChild, EngineError> {
        // The two pipes a real child has
        let (engine_in, to_engine) = pipe().unwrap();
        let (from_engine, engine_out) = pipe().unwrap();
        let mut inputs = self.inputs.lock().unwrap();
        let engine = (self.make)(inputs.len());
        std::thread::spawn(move || {
            serve(&*engine, &EngineStats::default, engine_in, engine_out, move || on_exit(EngineExit::Code(1)));
        });
        // One end for the test, one for `kill`, one for the app
        inputs.push(to_engine.try_clone().unwrap());
        let process = Box::new(Thread(to_engine.try_clone().unwrap()));
        Ok(EngineChild { to_engine: Box::new(to_engine), from_engine: Box::new(from_engine), process })
    }
}

struct Setup {
    kernel: TestKernel,
    engine: Arc<RemoteEngine>,
    restarted: Recorded<EngineRestarted>,
}

fn setup(host: Arc<dyn EngineHost>, times: CallTimes, platform: FakePlatform) -> Setup {
    let engine = Arc::new(RemoteEngine::with_times(host, platform.clock.clone(), times));
    // The kernel gets the engine it supervises
    let mut builder = TestKernelBuilder::default()
        .platform(platform)
        .engine(engine.clone())
        .feature(EngineFeature { engine: engine.clone() })
        .feature(Idle);
    let restarted = builder.record::<EngineRestarted>();
    let kernel = builder.build().unwrap();
    // Without this no exit would be heard of
    engine.report_to(kernel.kernel.inbox());
    Setup { kernel, engine, restarted }
}

/// Another feature, which sees that the app went idle.
struct Idle;

struct GoIdle;

impl Command for GoIdle {
    const ID: &'static str = "test.idle";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, _params: ()) -> Result<(), CommandError> {
        ctx.emit(MemoryRelease(MemoryLevel::Suspend));
        Ok(())
    }
}

impl Feature for Idle {
    fn id(&self) -> &'static str {
        "idle"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        installer.command::<GoIdle>()
    }
}

impl Setup {
    fn over(host: Arc<dyn EngineHost>) -> Self {
        setup(host, CallTimes::default(), FakePlatform::default())
    }

    fn start(&mut self) {
        self.kernel.kernel.inbox().post(CommandRequest::of::<Start>(()), Origin::Launch);
        self.kernel.settle().unwrap();
    }

    fn status(&self) -> EngineStatus {
        *self.kernel.kernel.read().slice::<EngineStatus>().unwrap()
    }

    /// Settles until the status is `wanted`: an exit is reported by another thread.
    fn wait_for(&mut self, wanted: EngineStatus) {
        let end = Instant::now() + WAIT;
        loop {
            // Whatever was reported until now
            self.kernel.settle().unwrap();
            if self.status() == wanted {
                return;
            }
            // Another status for too long is a failure that names it
            assert!(Instant::now() < end, "{:?} instead of {wanted:?}", self.status());
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn advance(&mut self, ms: u64) {
        self.kernel.advance(Duration::from_millis(ms)).unwrap();
    }

    /// The first exit within a minute: the next engine is started at once.
    fn crash_once(&mut self, host: &ThreadHost) {
        // Counted before the crash, so the next engine cannot be missed
        let (before, end) = (host.spawned(), Instant::now() + WAIT);
        host.crash();
        // `Ready` alone could still be the old engine
        while host.spawned() == before {
            assert!(Instant::now() < end, "no second engine");
            self.kernel.settle().unwrap();
        }
        self.wait_for(EngineStatus::Ready);
    }

    /// The engine ends, and the feature says that it is the `attempt`th time.
    fn crash(&mut self, host: &ThreadHost, attempt: u32) {
        host.crash();
        self.wait_for(EngineStatus::Restarting { attempt });
    }
}

fn plain() -> Arc<ThreadHost> {
    ThreadHost::new(|_| Arc::new(FakeEngine::default()))
}

// Ported: $SRC apps/desktop/test/restart-policy.test.ts "[F-DESK-193] the first three exits within a minute restart the engine after 0, 500 and 2000 ms, and the fourth gives up"
#[test]
fn f_desk_193_three_exits_restart_after_0_500_and_2000_ms_and_the_fourth_gives_up() {
    let host = plain();
    let mut s = Setup::over(host.clone());
    assert_eq!(s.status(), EngineStatus::Starting);
    s.start();
    assert_eq!((s.status(), host.spawned()), (EngineStatus::Ready, 1));
    assert_eq!(s.restarted.all().len(), 0, "the first start is no restart");
    // At once
    s.crash_once(&host);
    // After 500 ms and after 2000 ms, not a millisecond before
    for (attempt, delay, engines) in [(2, 500, 3), (3, 2000, 4)] {
        s.crash(&host, attempt);
        s.advance(delay - 1);
        assert_eq!((s.status(), host.spawned()), (EngineStatus::Restarting { attempt }, engines - 1));
        s.advance(1);
        assert_eq!((s.status(), host.spawned()), (EngineStatus::Ready, engines));
    }
    assert_eq!(s.restarted.all().len(), 3);
    // The fourth within the minute
    host.crash();
    s.wait_for(EngineStatus::Stopped);
    s.advance(600_000);
    assert_eq!((s.status(), host.spawned()), (EngineStatus::Stopped, 4));
    assert_eq!((RESTART_DELAYS_MS, RESTART_WINDOW_MS), ([0, 500, 2000], 60_000));
}

// Ported: $SRC apps/desktop/test/restart-policy.test.ts "[F-DESK-193] only exits within the last minute count: an old crash starts the count again"
#[test]
fn f_desk_193_only_exits_within_the_last_minute_count() {
    let host = plain();
    let mut s = Setup::over(host.clone());
    s.start();
    // Exits at 1.0, 2.0 and 3.0 s; the engine is back 2 s after the third
    s.advance(1000);
    s.crash_once(&host);
    s.advance(1000);
    s.crash(&host, 2);
    s.advance(1000);
    assert_eq!(s.status(), EngineStatus::Ready);
    s.crash(&host, 3);
    s.advance(2000);
    // 61.5 s: the first no longer counts, the other two do
    s.advance(56_500);
    s.crash(&host, 3);
    s.advance(2000);
    assert_eq!(s.status(), EngineStatus::Ready);
    // Long after all of them it starts at once again
    s.advance(500_000);
    s.crash_once(&host);
}

// Ported: $SRC apps/desktop/test/restart-policy.test.ts "[F-DESK-193] an exit exactly one window after another no longer counts, and nothing before the first exit is assumed"
#[test]
fn f_desk_193_an_exit_exactly_one_window_later_starts_the_count_again() {
    // The exits are told by hand, so their times are exact and no engine ends by itself
    let attempts = |second_at: i64| {
        let host = plain();
        let mut s = Setup::over(host.clone());
        s.start();
        let mut exit = |generation: u64, at_ms: i64| {
            let ended = json!({ "generation": generation, "at_ms": at_ms });
            s.kernel.kernel.inbox().post(CommandRequest::named("engine.exited", ended), Origin::EngineExit);
            s.kernel.settle().unwrap();
        };
        // The second engine ends `second_at` ms after the first
        exit(1, 0);
        exit(2, second_at);
        // An empty history: the first restart had no delay, so there are two engines at least
        assert!(host.spawned() >= 2);
        s.status()
    };
    assert_eq!(attempts(RESTART_WINDOW_MS), EngineStatus::Ready, "restarted at once: it counts as the first");
    assert_eq!(attempts(RESTART_WINDOW_MS - 1), EngineStatus::Restarting { attempt: 2 });
}

#[test]
fn an_engine_that_cannot_be_started_counts_as_ended() {
    struct Broken(Mutex<usize>);
    impl EngineHost for Broken {
        fn spawn(&self, _on_exit: ExitListener) -> Result<EngineChild, EngineError> {
            *self.0.lock().unwrap() += 1;
            Err(EngineError::EngineUnavailable { engine: "secret".into() })
        }
    }
    // No engine at all, from the first start on
    let host = Arc::new(Broken(Mutex::default()));
    let mut s = Setup::over(host.clone());
    s.start();
    // The second one follows at once
    s.wait_for(EngineStatus::Restarting { attempt: 2 });
    s.advance(500);
    s.wait_for(EngineStatus::Restarting { attempt: 3 });
    s.advance(2000);
    s.wait_for(EngineStatus::Stopped);
    s.advance(600_000);
    // Three restarts, then no more, and none of them was a restart that worked
    assert_eq!(*host.0.lock().unwrap(), 4);
    assert!(s.restarted.all().is_empty());
}

#[test]
fn the_exit_of_an_older_engine_changes_nothing() {
    let host = plain();
    let mut s = Setup::over(host.clone());
    s.start();
    // A second start while one runs, an exit of an engine that never was, one told twice
    s.start();
    assert_eq!(host.spawned(), 1);
    // The running engine is number 1
    for generation in [0, 2] {
        let ended = json!({ "generation": generation, "at_ms": 0 });
        s.kernel.kernel.inbox().post(CommandRequest::named("engine.exited", ended), Origin::EngineExit);
        s.kernel.settle().unwrap();
        assert_eq!((s.status(), host.spawned()), (EngineStatus::Ready, 1));
    }
}

#[test]
fn an_exit_one_window_ago_is_not_in_the_attempt_that_is_shown() {
    let mut s = Setup::over(plain());
    s.start();
    // The first two exits are almost one window apart, so the second restart waits for 500 ms
    for (generation, at_ms) in [(1, 0), (2, RESTART_WINDOW_MS - 1)] {
        let ended = json!({ "generation": generation, "at_ms": at_ms });
        s.kernel.kernel.inbox().post(CommandRequest::named("engine.exited", ended), Origin::EngineExit);
        s.kernel.settle().unwrap();
    }
    s.advance(500);
    s.wait_for(EngineStatus::Ready);
    // The third is exactly one window after the first: only the second still counts beside it
    let ended = json!({ "generation": 3, "at_ms": RESTART_WINDOW_MS });
    s.kernel.kernel.inbox().post(CommandRequest::named("engine.exited", ended), Origin::EngineExit);
    s.kernel.settle().unwrap();
    assert_eq!(s.status(), EngineStatus::Restarting { attempt: 2 });
}

#[test]
fn a_second_supervisor_is_refused_by_name() {
    // Two supervisors would start two engines
    let clock = FakePlatform::default().clock;
    let engine = Arc::new(RemoteEngine::new(plain(), clock));
    let mut builder = TestKernelBuilder::default().feature(EngineFeature { engine: engine.clone() });
    builder = builder.feature(EngineFeature { engine });
    // The kernel tells features apart by their name
    let refused = builder.build().err();
    assert!(matches!(refused, Some(InstallError::DuplicateFeature("engine"))), "{refused:?}");
}

#[test]
fn an_engine_that_ended_before_its_start_was_reported_is_not_ready() {
    let mut s = Setup::over(plain());
    s.start();
    // Two exits at the same moment: the second restart waits for 500 ms
    for generation in [1, 2] {
        let ended = json!({ "generation": generation, "at_ms": 0 });
        s.kernel.kernel.inbox().post(CommandRequest::named("engine.exited", ended), Origin::EngineExit);
        s.kernel.settle().unwrap();
    }
    assert_eq!(s.status(), EngineStatus::Restarting { attempt: 2 });
    // The report of the second start comes only now
    let started = json!({ "generation": 2, "ended": null });
    s.kernel.kernel.inbox().post(CommandRequest::named("engine.started", started), Origin::Job);
    s.kernel.settle().unwrap();
    assert_eq!(s.status(), EngineStatus::Restarting { attempt: 2 });
    assert_eq!(s.restarted.all().len(), 1);
}

#[test]
fn only_the_supervisor_starts_and_reports_the_engine() {
    let host = plain();
    let mut s = Setup::over(host.clone());
    let ended = json!({ "generation": 1, "at_ms": 0 });
    let started = json!({ "generation": 1, "ended": null });
    // The control channel and the user can do none of it
    for origin in [Origin::Ui, Origin::Control] {
        // Every command that only the app itself may send
        for request in [
            CommandRequest::of::<Start>(()),
            CommandRequest::named("engine.exited", ended.clone()),
            CommandRequest::named("engine.started", started.clone()),
            CommandRequest::named("engine.memoryReleased", json!(null)),
        ] {
            s.kernel.kernel.inbox().post(request, origin);
            assert!(s.kernel.settle().unwrap()[0].result.is_err(), "{origin:?}");
        }
    }
    // Nothing was started and nothing was believed
    assert_eq!((s.status(), host.spawned()), (EngineStatus::Starting, 0));
}

fn font(id: &str) -> FontFile {
    FontFile { id: id.into(), family: "Carlito".into(), style: FontStyle::Regular, bytes: [0u8; 4].as_slice().into() }
}

// Ported: $SRC packages/core/test/services/other-services.test.ts "[F-CORE-10] fonts register once per id"
#[test]
fn f_core_10_fonts_register_once_per_id_and_again_after_a_restart() {
    let engines: Arc<Mutex<Vec<Arc<FakeEngine>>>> = Arc::default();
    let made = engines.clone();
    let host = ThreadHost::new(move |_| {
        let engine = Arc::new(FakeEngine::default());
        made.lock().unwrap().push(engine.clone());
        engine
    });
    let mut s = Setup::over(host.clone());
    // Before the engine runs they are kept for it
    assert_eq!(s.engine.add_fonts(&[font("early")]), Ok(1));
    s.start();
    assert_eq!(s.engine.add_fonts(&[font("carlito-r")]), Ok(1));
    assert_eq!(s.engine.add_fonts(&[font("carlito-r")]), Ok(0));
    // Also when one call has it twice
    assert_eq!(s.engine.add_fonts(&[font("b"), font("b"), font("early")]), Ok(1));
    assert_eq!(engines.lock().unwrap()[0].fonts(), ["early", "carlito-r", "b"]);
    // The next engine knows none of them and gets each once
    s.crash_once(&host);
    assert_eq!(engines.lock().unwrap()[1].fonts(), ["early", "carlito-r", "b"]);
}

fn kind(format: &str) -> KindCapabilities {
    KindCapabilities { formats: vec![format.into()], password: true, legacy: vec!["doc".into()], recalc: true }
}

// Ported: $SRC packages/core/test/services/other-services.test.ts "[F-CORE-12] app boot derives capabilities and registers the font pack"
#[test]
fn f_core_12_the_start_derives_capabilities_and_registers_the_font_pack() {
    // An engine that reads Word files only
    let capabilities = EngineCapabilities { word: kind("docx"), ..EngineCapabilities::default() };
    let engine = Arc::new(FakeEngine::default().with_capabilities(capabilities.clone()));
    let served = engine.clone();
    let platform = FakePlatform::default();
    platform.fonts.add_bundled(font("x"));
    let mut s = setup(ThreadHost::new(move |_| served.clone()), CallTimes::default(), platform);
    let support =
        |s: &Setup, feature| s.kernel.kernel.read().slice::<PlatformCapabilities>().unwrap().get(&feature).copied();
    // Nothing is known before the engine has answered
    assert_eq!(support(&s, ViewerFeature::OpenWord), None);
    assert_eq!(s.engine.capabilities(), &EngineCapabilities::default());
    s.start();
    assert_eq!(support(&s, ViewerFeature::OpenWord), Some(Support::Full));
    // Declared by the desktop, but this engine cannot
    assert_eq!(support(&s, ViewerFeature::OpenSheet), Some(Support::None));
    // The engine could, but the desktop has not built it
    assert_eq!(support(&s, ViewerFeature::Print), Some(Support::None));
    assert_eq!(s.engine.capabilities(), &capabilities);
    assert_eq!(engine.fonts(), ["x"]);
}

#[test]
fn memory_is_released_on_command_and_when_the_app_goes_idle() {
    let engine = Arc::new(FakeEngine::default());
    let served = engine.clone();
    let host = ThreadHost::new(move |_| served.clone());
    let mut s = Setup::over(host);
    let release = || CommandRequest::of::<ReleaseMemory>(MemoryLevel::Background);
    // Without an engine it is a no-op, not an error
    assert!(s.kernel.run(release()).unwrap().iter().all(|outcome| outcome.result.is_ok()));
    s.start();
    s.kernel.run(release()).unwrap();
    // The stats come after it, so it has been carried out
    s.engine.stats().unwrap();
    assert_eq!(engine.released(), 1);
    s.kernel.run(CommandRequest::of::<GoIdle>(())).unwrap();
    s.engine.stats().unwrap();
    assert_eq!(engine.released(), 2);
}

fn request(name: &str, max_open_millis: u64) -> EngineOpenRequest {
    let mut limits = limits_for(LimitsProfile::Desktop);
    limits.max_open_millis = max_open_millis;
    // Any date: these engines do not look at it
    let today = CivilDateTime { year: 2024, month: 1, day: 15, hour: 12, minute: 0, second: 0 };
    EngineOpenRequest { name: name.into(), bytes: b"x".as_slice().into(), password: None, limits, today }
}

#[test]
fn failed_starts_are_counted_by_the_clock_of_the_platform() {
    struct Broken;
    impl EngineHost for Broken {
        fn spawn(&self, _on_exit: ExitListener) -> Result<EngineChild, EngineError> {
            Err(EngineError::EngineUnavailable { engine: "secret".into() })
        }
    }
    // The first start and the first restart both fail
    let mut s = Setup::over(Arc::new(Broken));
    s.start();
    s.wait_for(EngineStatus::Restarting { attempt: 2 });
    // More than a minute later both failures are forgotten: two new ones, not a third and a fourth
    s.advance(RESTART_WINDOW_MS.unsigned_abs() + 1);
    s.wait_for(EngineStatus::Restarting { attempt: 2 });
}

#[test]
fn what_the_open_told_needs_no_engine() {
    let host = ThreadHost::new(|_| Arc::new(FakeEngine::default().with_open(|_, _| Ok(FakePaged::word(2).open()))));
    let mut s = Setup::over(host.clone());
    s.start();
    let cancel = CancelToken::default();
    let Ok(EngineDocument::Word(document)) = s.engine.open(request("a", 60_000), &cancel) else { panic!("not opened") };
    // This engine is gone, and the next one does not know the document
    s.crash_once(&host);
    // The pages keep their place on screen while the document is opened again
    assert_eq!(document.page_size(1), Ok(SizePt { w: 612.0, h: 792.0 }));
    assert!(document.page_size(2).is_err());
}

#[test]
fn the_remote_engine_is_an_engine_of_this_version() {
    let (started, running) = channel();
    // A page that is drawn until the reader gives up
    let document = FakePaged::word(1).on_render(move |_, cancel| {
        started.send(()).unwrap();
        while !cancel.is_cancelled() {
            std::thread::sleep(Duration::from_millis(2));
        }
        Err(EngineError::Cancelled)
    });
    let engine = Arc::new(FakeEngine::default().with_open(move |_, _| Ok(document.open())));
    let served = engine.clone();
    let mut s = Setup::over(ThreadHost::new(move |_| served.clone()));
    s.start();
    assert_eq!(s.engine.api_version(), ENGINE_API_VERSION);
    // Fonts of a document go the same way as those of the start
    s.engine.register_fonts(&[font("embedded")]).unwrap();
    assert_eq!(engine.fonts(), ["embedded"]);
    // Indexing gives way while somebody waits for a page
    let cancel = CancelToken::default();
    let Ok(EngineDocument::Word(document)) = s.engine.open(request("a", 60_000), &cancel) else { panic!("not opened") };
    assert_eq!(s.engine.foreground(), 0);
    std::thread::scope(|scope| {
        let page = PageRenderRequest { page: 0, scale: 1.0 };
        let given_up = cancel.clone();
        // A handle belongs to one thread, so it moves into the one that waits
        let waiting = scope.spawn(move || document.render(&page, &given_up));
        running.recv_timeout(WAIT).unwrap();
        assert_eq!(s.engine.foreground(), 1);
        cancel.cancel();
        assert_eq!(waiting.join().unwrap().err(), Some(EngineError::Cancelled));
    });
    assert_eq!(s.engine.foreground(), 0);
}

#[test]
fn a_document_dies_with_its_engine() {
    let host = ThreadHost::new(|_| Arc::new(FakeEngine::default().with_open(|_, _| Ok(FakePaged::word(2).open()))));
    let mut s = Setup::over(host.clone());
    let cancel = CancelToken::default();
    let unavailable = EngineError::EngineUnavailable { engine: "engine".into() };
    assert_eq!(s.engine.open(request("a", 60_000), &cancel).err(), Some(unavailable.clone()));
    s.start();
    let Ok(EngineDocument::Word(old)) = s.engine.open(request("a", 60_000), &cancel) else { panic!("not opened") };
    let page = PageRenderRequest { page: 0, scale: 1.0 };
    assert!(old.render(&page, &cancel).is_ok());
    assert_eq!(s.engine.stats().unwrap().documents, 1);
    s.crash_once(&host);
    // The new engine numbers its documents from 1 again: the old handle must not reach one of those
    let Ok(EngineDocument::Word(new)) = s.engine.open(request("b", 60_000), &cancel) else { panic!("not opened") };
    assert!(matches!(old.render(&page, &cancel), Err(EngineError::Engine { .. })));
    // What cannot fail says nothing; what the open told stays
    assert_eq!((old.text(None), old.page_count()), (String::new(), 2));
    assert!(new.render(&page, &cancel).is_ok());
    // Dropping the old one closes nothing in the new engine, dropping the new one does
    drop(old);
    assert_eq!(s.engine.stats().unwrap().documents, 1);
    drop(new);
    assert_eq!(s.engine.stats().unwrap().documents, 0);
}

/// Asks both handles the same and compares the answers.
macro_rules! same {
    ($direct:expr, $remote:expr, $handle:ident => $call:expr) => {{
        let $handle = &mut *$direct;
        let direct = $call;
        let $handle = &mut *$remote;
        let remote = $call;
        agree(stringify!($call), &direct, &remote);
    }};
}

fn agree<T: PartialEq + Debug>(call: &str, direct: &T, remote: &T) {
    assert_eq!(direct, remote, "{call}");
}

/// The same document twice: from the engine itself and through the channel.
fn both(open: impl Fn() -> EngineDocument + Clone + Send + Sync + 'static) -> (Setup, EngineDocument, EngineDocument) {
    // Straight from the engine
    let direct = open();
    let host = ThreadHost::new(move |_| {
        let open = open.clone();
        Arc::new(FakeEngine::default().with_open(move |_, _| Ok(open())))
    });
    // The same through a started remote engine
    let mut s = Setup::over(host);
    s.start();
    let remote = s.engine.open(request("a", 60_000), &CancelToken::default()).unwrap();
    (s, direct, remote)
}

fn check_base<H: HandleBase + ?Sized>(direct: &mut H, remote: &mut H) {
    // The methods every document has
    same!(direct, remote, h => h.kind());
    same!(direct, remote, h => h.info().clone());
    same!(direct, remote, h => h.warnings());
    same!(direct, remote, h => h.missing_fonts());
}

fn check_paged<H: PagedHandle + ?Sized>(direct: &mut H, remote: &mut H) {
    let cancel = CancelToken::default();
    check_base(direct, remote);
    same!(direct, remote, h => h.page_count());
    // The last page, and one past the end
    for page in [0, 1, 2] {
        same!(direct, remote, h => h.page_size(page));
        same!(direct, remote, h => h.render(&PageRenderRequest { page, scale: 0.25 }, &cancel));
        let area = RectPt { x: 1.5, y: 2.0, w: 30.0, h: 20.0 };
        same!(direct, remote, h => h.render_area(&AreaRenderRequest { page, scale: 2.0, area }, &cancel));
        same!(direct, remote, h => h.text_runs(page));
        same!(direct, remote, h => h.links(page));
        same!(direct, remote, h => h.hit_test(page, PointPt { x: 20.0, y: 15.0 }));
    }
    // A range inside the first run
    let (from, to) = (Pos { page: 0, run: 0, offset: 1 }, Pos { page: 0, run: 0, offset: 4 });
    same!(direct, remote, h => h.selection_rects(from, to));
    same!(direct, remote, h => h.text(None));
    same!(direct, remote, h => h.text(Some((from, to))));
    // Search and structure
    same!(direct, remote, h => h.find("page", &FindOptions::default(), &cancel));
    same!(direct, remote, h => h.outline());
}

#[test]
fn a_remote_word_document_answers_like_the_engine() {
    let mut word = FakePaged::word(2);
    // Something to report, so that an empty answer is seen as wrong
    word.warnings.lock().unwrap().push(Warning { code: WarningCode::FontsSubstituted, count: 1 });
    word.missing_fonts = vec!["Calibri".into()];
    let recorded = word.recorded.clone();
    let (_s, direct, remote) = both(move || word.open());
    let (EngineDocument::Word(mut direct), EngineDocument::Word(mut remote)) = (direct, remote) else {
        panic!("not Word")
    };
    // Every method of the contract
    check_paged(&mut *direct, &mut *remote);
    // The view arrives with every field
    let view = WordView {
        mode: WordMode::Web,
        markup: true,
        field_codes: false,
        paper: PaperTheme::Dark,
        web_width_pt: Some(600.5),
    };
    assert_eq!(remote.set_view(view), Ok(()));
    assert_eq!(recorded.word_views(), [view]);
    assert_eq!(remote.page_count(), 2);
}

#[test]
fn remote_pdf_vector_and_design_documents_answer_like_the_engine() {
    let dark = PdfView { paper: PaperTheme::Dark };
    // Three kinds with the same methods
    for fake in [FakePaged::pdf(2), FakePaged::vector(2), FakePaged::design(2)] {
        let recorded = fake.recorded.clone();
        let (_s, direct, remote) = both(move || fake.open());
        // The kind survives the way through the channel
        match (direct, remote) {
            (EngineDocument::Pdf(mut direct), EngineDocument::Pdf(mut remote)) => {
                check_paged(&mut *direct, &mut *remote);
                remote.set_view(dark);
            }
            (EngineDocument::Vector(mut direct), EngineDocument::Vector(mut remote)) => {
                check_paged(&mut *direct, &mut *remote);
                remote.set_view(dark);
            }
            (EngineDocument::Design(mut direct), EngineDocument::Design(mut remote)) => {
                check_paged(&mut *direct, &mut *remote);
                remote.set_view(dark);
            }
            _ => panic!("another kind"),
        }
        // The paper was set through the remote handle only
        assert_eq!(recorded.papers(), [dark]);
    }
}

fn deck() -> EngineDocument {
    // Slide 1 is hidden, slide 0 has two clicks, a sound and a line of text
    let mut slides = FakeSlides::new(3, &[1], &[(0, 2)]);
    let rect = RectPt { x: 1.0, y: 2.0, w: 3.0, h: 4.0 };
    slides.media = vec![MediaItem {
        rect,
        id: "m1".into(),
        kind: MediaKind::Audio,
        mime: "audio/mpeg".into(),
        bytes: b"mp3".as_slice().into(),
    }];
    slides.text = vec![vec!["Title".into()]];
    // The link of the PDF fake
    slides.links = FakePaged::pdf(1).links;
    slides.open()
}

#[test]
fn a_remote_deck_answers_like_the_engine_and_its_show_keeps_its_place() {
    let cancel = CancelToken::default();
    let (_s, direct, remote) = both(deck);
    let (EngineDocument::Slides(mut direct), EngineDocument::Slides(mut remote)) = (direct, remote) else {
        panic!("not a deck")
    };
    check_base(&mut *direct, &mut *remote);
    // What the open told once
    same!(direct, remote, h => (h.slide_count(), h.slide_size(), h.outline()));
    // The first, the last, and one past the end
    for slide in [0, 2, 3] {
        same!(direct, remote, h => h.slide_info(slide));
        same!(direct, remote, h => h.render(&SlideRenderRequest { slide, scale: 0.5, step: Some(1) }, &cancel));
        same!(direct, remote, h => (h.links(slide), h.text_runs(slide), h.media(slide)));
        same!(direct, remote, h => h.hit_test(slide, PointPt { x: 20.0, y: 15.0 }));
    }
    same!(direct, remote, h => h.find("Title", &FindOptions::default(), &cancel));
    // Equal because both found something, not because both are empty
    assert_eq!(remote.find("Title", &FindOptions::default(), &cancel).map(|hits| hits.len()), Ok(1));
    assert_eq!(remote.outline().len(), 3);
    assert_eq!(remote.hit_test(2, PointPt { x: 20.0, y: 15.0 }).and_then(|hit| hit.shape_id), Some(3));
    // Before the start, two clicks, over the hidden slide, back, and past the end
    same!(direct, remote, h => h.show().current());
    same!(direct, remote, h => h.show().start(&ShowStartOptions::default()));
    for _ in 0..3 {
        same!(direct, remote, h => h.show().next());
    }
    // Slide 1 is hidden, so the third step is on slide 2
    assert_eq!(remote.show().current().map(|step| step.slide), Some(2));
    same!(direct, remote, h => h.show().frame(12.5, 0.5, &cancel));
    same!(direct, remote, h => h.show().previous());
    same!(direct, remote, h => h.show().goto(2));
    same!(direct, remote, h => h.show().next());
    assert_eq!(remote.show().current(), None);
    same!(direct, remote, h => h.show().custom_shows());
}

#[test]
fn a_remote_workbook_answers_like_the_engine() {
    let cancel = CancelToken::default();
    let recalculated: Arc<Mutex<Vec<Option<u32>>>> = Arc::default();
    let log = recalculated.clone();
    let (_s, direct, remote) = both(move || {
        // Widths that need every bit of an `f32`
        let mut sheet = FakeSheet::default();
        sheet.col_widths = vec![0.1, 64.0, 1.0e-7];
        sheet.recalculated = log.clone();
        // One picture, so the objects are not simply empty
        let rect = RectCss { x: 1.0, y: 2.0, w: 3.0, h: 4.0 };
        sheet.objects.images = vec![SheetImage { rect, mime: "image/png".into(), bytes: b"png".as_slice().into() }];
        sheet.open()
    });
    let (EngineDocument::Sheet(mut direct), EngineDocument::Sheet(mut remote)) = (direct, remote) else {
        panic!("not a workbook")
    };
    check_base(&mut *direct, &mut *remote);
    same!(direct, remote, h => h.sheets().to_vec());
    same!(direct, remote, h => h.styles());
    same!(direct, remote, h => h.geometry(0));
    // A range that reaches past the used cells
    same!(direct, remote, h => h.window(0, CellRange { first_row: 0, first_col: 1, last_row: 9, last_col: 9 }));
    same!(direct, remote, h => h.objects(0));
    assert_eq!(remote.objects(0).map(|objects| objects.images.len()), Ok(1));
    same!(direct, remote, h => h.cell_info(0, 1, 2));
    // Pixels in another scale, and a picture that is not there
    same!(direct, remote, h => h.picture(0, SheetPicture::Image(0), 1.5, &cancel));
    same!(direct, remote, h => h.picture(0, SheetPicture::Chart(0), 1.5, &cancel));
    same!(direct, remote, h => h.find("Row", &FindOptions::default(), &cancel));
    same!(direct, remote, h => h.outline());
    // One sheet, then all of them
    assert_eq!(remote.recalc(Some(1), &cancel), Ok(()));
    assert_eq!(remote.recalc(None, &cancel), Ok(()));
    assert_eq!(*recalculated.lock().unwrap(), [Some(1), None]);
}

#[test]
fn detection_crosses_and_a_missing_engine_detects_nothing() {
    let found: EngineDetection =
        serde_json::from_value(json!({ "kind": "word", "format": "docx", "encrypted": true })).unwrap();
    let answer = found.clone();
    // An engine that knows one name
    let host = ThreadHost::new(move |_| Arc::new(FakeEngine::default().with_detection("a.docx", answer.clone())));
    let mut s = Setup::over(host);
    // Before the start nobody can answer
    assert_eq!(s.engine.detect(b"PK", "a.docx"), None);
    s.start();
    assert_eq!(s.engine.detect(b"PK", "a.docx"), Some(found));
    assert_eq!(s.engine.detect(b"PK", "b.docx"), None);
}

/// A real child process, and how many were started.
struct Counted {
    host: ProcessEngineHost,
    spawned: Mutex<usize>,
}

impl EngineHost for Counted {
    fn spawn(&self, on_exit: ExitListener) -> Result<EngineChild, EngineError> {
        *self.spawned.lock().unwrap() += 1;
        self.host.spawn(on_exit)
    }
}

fn child(args: &[&str]) -> Arc<Counted> {
    let program = PathBuf::from(env!("CARGO_BIN_EXE_vd-feature-engine-stub"));
    let host = ProcessEngineHost::new(program, args.iter().map(|arg| (*arg).to_owned()).collect());
    Arc::new(Counted { host, spawned: Mutex::default() })
}

#[test]
fn a_child_that_dies_at_every_start_is_given_up() {
    let host = child(&["--die"]);
    let mut s = Setup::over(host.clone());
    s.start();
    // The first restart comes at once and dies as well
    s.wait_for(EngineStatus::Restarting { attempt: 2 });
    s.advance(500);
    s.wait_for(EngineStatus::Restarting { attempt: 3 });
    s.advance(2000);
    s.wait_for(EngineStatus::Stopped);
    // No later start either
    s.advance(600_000);
    assert_eq!((s.status(), *host.spawned.lock().unwrap()), (EngineStatus::Stopped, 4));
}

#[test]
fn a_child_that_ignores_its_deadline_is_killed_and_started_again() {
    let host = child(&[]);
    // Short, so the test does not wait the five seconds of the app
    let times = CallTimes { grace: Duration::from_millis(300), other: WAIT };
    let mut s = setup(host.clone(), times, FakePlatform::default());
    s.start();
    let cancel = CancelToken::default();
    let timeout = EngineError::Timeout { operation: "open".into() };
    let start = Instant::now();
    assert_eq!(s.engine.open(request("hang", 200), &cancel).err(), Some(timeout));
    assert!(start.elapsed() >= Duration::from_millis(500), "after the deadline and the grace time");
    let end = Instant::now() + WAIT;
    // Its process was ended, and the feature starts another one
    while s.restarted.all().is_empty() {
        assert!(Instant::now() < end);
        s.kernel.settle().unwrap();
    }
    assert_eq!((s.status(), *host.spawned.lock().unwrap()), (EngineStatus::Ready, 2));
    // The next open works
    assert_eq!(s.engine.open(request("a", 60_000), &cancel).err(), Some(EngineError::NeedsPassword));
}

#[test]
fn a_child_that_keeps_its_deadline_is_not_restarted() {
    let host = child(&[]);
    let mut s = setup(host.clone(), CallTimes::default(), FakePlatform::default());
    s.start();
    let cancel = CancelToken::default();
    let timeout = EngineError::Timeout { operation: "open".into() };
    // It stops when it is told to, within the grace time
    assert_eq!(s.engine.open(request("slow", 200), &cancel).err(), Some(timeout));
    assert_eq!(s.engine.open(request("a", 60_000), &cancel).err(), Some(EngineError::NeedsPassword));
    // The same process answered, so it was not ended
    s.kernel.settle().unwrap();
    assert_eq!((s.status(), *host.spawned.lock().unwrap()), (EngineStatus::Ready, 1));
}
