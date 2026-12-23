//! The app as its own engine process: `viewdocs --engine-host`, started and used the way the app does it.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use vd_contracts::{
    AreaRenderRequest, CancelToken, CivilDateTime, EngineDocument, EngineError, EngineOpenRequest, EngineRestarted,
    EngineStatus, Origin, PageRenderRequest, RectPt, WordHandle,
};
use vd_feature_engine::{EngineFeature, RemoteEngine, Start};
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::CommandRequest;
use vd_platform::fake::FakePlatform;
use vd_platform::native::{ENGINE_HOST_ARG, PackFontProvider, ProcessEngineHost};
use vd_platform::{EngineChild, EngineExit, EngineHost, EngineProcess, ExitListener, FontProvider};
use vd_test_support::contract::document_engine_contract;
use vd_test_support::corpus::{CorpusFile, manifest};
use vd_test_support::kernel::{Recorded, TestKernel, TestKernelBuilder};
use vd_test_support::oracle::{Oracle, differences};

const WAIT: Duration = Duration::from_secs(20);

fn native() -> ProcessEngineHost {
    ProcessEngineHost::new(PathBuf::from(env!("CARGO_BIN_EXE_viewdocs")), vec![ENGINE_HOST_ARG.into()])
}

/// The real child, with a way for the test to kill it from outside.
#[derive(Default)]
struct Killable(Mutex<Vec<Arc<dyn EngineProcess>>>);

struct Shared(Arc<dyn EngineProcess>);

impl EngineProcess for Shared {
    fn id(&self) -> u32 {
        self.0.id()
    }

    fn kill(&self) -> Result<(), EngineError> {
        self.0.kill()
    }
}

impl EngineHost for Killable {
    fn spawn(&self, on_exit: ExitListener) -> Result<EngineChild, EngineError> {
        let child = native().spawn(on_exit)?;
        // Kept by the test as well, so the feature and the test can both end it
        let process: Arc<dyn EngineProcess> = Arc::from(child.process);
        self.0.lock().unwrap().push(process.clone());
        Ok(EngineChild { process: Box::new(Shared(process)), ..child })
    }
}

struct App {
    kernel: TestKernel,
    engine: Arc<RemoteEngine>,
    restarted: Recorded<EngineRestarted>,
    host: Arc<Killable>,
}

/// The kernel with the engine feature over the real child, started, with the font pack the app ships.
fn app() -> App {
    let platform = FakePlatform::default();
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    // The pack the app ships: other fonts would give other pixels
    for font in PackFontProvider::for_this_os(pack).bundled_fonts().unwrap() {
        platform.fonts.add_bundled(font);
    }
    // The parts as the composition root puts them together
    let host = Arc::new(Killable::default());
    let engine = Arc::new(RemoteEngine::new(host.clone(), platform.clock.clone()));
    let mut builder = TestKernelBuilder::default()
        .platform(platform)
        .engine(engine.clone())
        .feature(EngineFeature { engine: engine.clone() });
    let restarted = builder.record::<EngineRestarted>();
    let mut kernel = builder.build().unwrap();
    engine.report_to(kernel.kernel.inbox());
    // As at launch
    kernel.kernel.inbox().post(CommandRequest::of::<Start>(()), Origin::Launch);
    kernel.settle().unwrap();
    let app = App { kernel, engine, restarted, host };
    assert_eq!(app.status(), EngineStatus::Ready);
    app
}

impl App {
    fn status(&self) -> EngineStatus {
        *self.kernel.kernel.read().slice::<EngineStatus>().unwrap()
    }

    fn open(&self, file: &CorpusFile) -> Box<dyn WordHandle> {
        // The date of the export
        let today = CivilDateTime { year: 2026, month: 1, day: 1, hour: 0, minute: 0, second: 0 };
        let request = EngineOpenRequest {
            name: file.file_name().into(),
            bytes: file.bytes().unwrap().into(),
            password: None,
            limits: limits_for(LimitsProfile::Desktop),
            today,
        };
        // Text files are Word documents
        match vd_contracts::DocumentEngine::open(&*self.engine, request, &CancelToken::default()).unwrap() {
            EngineDocument::Word(handle) => handle,
            _ => panic!("not a Word document"),
        }
    }
}

fn text_files() -> Vec<CorpusFile> {
    let files: Vec<_> = manifest().unwrap().into_iter().filter(|file| file.path.ends_with(".txt")).collect();
    assert!(files.len() >= 3, "{} .txt files", files.len());
    files
}

#[test]
fn text_files_render_through_the_child_with_the_pixels_of_v1() {
    let app = app();
    let cancel = CancelToken::default();
    let mut pictures = 0;
    for file in text_files() {
        let (oracle, handle) = (Oracle::of(&file), app.open(&file));
        // Text first: a wrong run explains wrong pixels
        assert_eq!(
            differences(&oracle.json("text/0.json").unwrap(), &json!(handle.text_runs(0))),
            Vec::<String>::new()
        );
        assert_eq!(differences(&oracle.json("outline.json").unwrap(), &json!(handle.outline())), Vec::<String>::new());
        // Both scales, where the export has them
        for scale in [1.0, 2.0] {
            let name = format!("pixels/0@{scale}.png");
            if !oracle.has(&name) {
                continue;
            }
            let bitmap = handle.render(&PageRenderRequest { page: 0, scale }, &cancel).unwrap();
            let diff = oracle.image(&name, &bitmap).unwrap();
            assert!(diff.within_d5(), "{} {name}: {diff:?}", file.path);
            pictures += 1;
        }
    }
    // A test that compared nothing must not pass
    assert!(pictures >= 3, "{pictures} pictures compared");
}

#[test]
fn the_engine_process_keeps_the_contract_of_the_engine() {
    // The suite `engine/engine/tests/contract.rs` runs in this process, here in one child from the first case to the last
    let app = app();
    assert_eq!(document_engine_contract(&*app.engine), Vec::<String>::new());
    assert_eq!((app.status(), app.host.0.lock().unwrap().len()), (EngineStatus::Ready, 1));
}

#[test]
fn a_child_killed_while_it_renders_is_an_engine_error_and_the_next_open_works() {
    let mut app = app();
    let file = text_files().remove(0);
    let handle = app.open(&file);
    let cancel = CancelToken::default();
    // Large tiles, one after the other, so the kill falls into one of them
    let area = RectPt { x: 0.0, y: 0.0, w: 600.0, h: 700.0 };
    let request = AreaRenderRequest { page: 0, scale: 4.0, area };
    let (first, rendering) = channel();
    let host = app.host.clone();
    let killer = std::thread::spawn(move || {
        rendering.recv_timeout(WAIT).unwrap();
        host.0.lock().unwrap()[0].kill().unwrap();
    });
    let end = Instant::now() + WAIT;
    let error = loop {
        assert!(Instant::now() < end, "still rendering");
        match handle.render_area(&request, &cancel) {
            // The killer has gone after the first one
            Ok(_) => first.send(()).unwrap_or_default(),
            Err(error) => break error,
        }
    };
    killer.join().unwrap();
    assert!(matches!(error, EngineError::Engine { .. }), "{error:?}");
    let end = Instant::now() + WAIT;
    // The feature hears of the exit and starts the next one
    while app.restarted.all().is_empty() {
        assert!(Instant::now() < end, "{:?}", app.status());
        app.kernel.settle().unwrap();
    }
    assert_eq!((app.status(), app.host.0.lock().unwrap().len()), (EngineStatus::Ready, 2));
    // The fonts were given to the new engine too: the pixels are right again
    let again = app.open(&file).render(&PageRenderRequest { page: 0, scale: 1.0 }, &cancel).unwrap();
    assert!(Oracle::of(&file).image("pixels/0@1.png", &again).unwrap().within_d5());
}

fn spawn() -> (EngineChild, Receiver<EngineExit>) {
    let (send, exits) = channel();
    let child = native().spawn(Box::new(move |exit| send.send(exit).unwrap_or_default())).unwrap();
    (child, exits)
}

#[test]
fn the_child_ends_when_the_app_is_gone_or_sends_garbage() {
    // The app closes the pipe, or dies, which closes it too
    let (child, exits) = spawn();
    drop(child.to_engine);
    assert_eq!(exits.recv_timeout(WAIT), Ok(EngineExit::Code(0)));
    // A length over the limit
    let (mut child, exits) = spawn();
    child.to_engine.write_all(&[0xff; 9]).unwrap();
    child.to_engine.flush().unwrap();
    assert_eq!(exits.recv_timeout(WAIT), Ok(EngineExit::Code(0)));
}
