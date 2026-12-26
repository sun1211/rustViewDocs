//! An app where nothing happens draws no frame (ARCHITECTURE §9.6), in a real window with the real engine process.
//! It has its own `main`: a window needs the main thread, and this program is also the engine process of the app under
//! test, as the app itself is.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{Context, Rect, Ui, ViewportCommand};
use vd_contracts::{EngineStatus, OpenDocuments};
use vd_feature_render::Pictures;
use vd_test_support::corpus::manifest;

/// How long nothing happens.
const IDLE: Duration = Duration::from_secs(10);
/// No frame for so long means that the app has come to rest after its start.
const REST: Duration = Duration::from_secs(1);
/// The frames that an input causes come within this time; an app that never stops drawing goes on after it.
const ANSWER: Duration = Duration::from_millis(500);
const DEADLINE: Duration = Duration::from_secs(90);

/// What the window did.
#[derive(Default)]
struct Seen {
    /// The time of every frame, also of those that input caused.
    all: Vec<Instant>,
    /// Frames without input: whoever moves the mouse over the window causes frames too, and rightly so.
    unasked: Vec<Instant>,
    /// The time of the last frame with input.
    asked: Option<Instant>,
    /// Where the window is, in points.
    place: Option<Rect>,
    is_ready: bool,
    pictures: usize,
}

struct Watched {
    app: viewdocs::App,
    seen: Arc<Mutex<Seen>>,
}

impl eframe::App for Watched {
    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.app.logic(ctx, frame);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
        let view = self.app.read();
        let mut seen = self.seen.lock().unwrap();
        // Noted after the frame, so the state is the one that was drawn
        seen.all.push(Instant::now());
        // Someone who drags the window causes frames too, but `egui` has no event for that
        let place = ui.input(|input| input.viewport().outer_rect);
        let is_moved = place != std::mem::replace(&mut seen.place, place);
        if is_moved || ui.input(|input| !input.events.is_empty()) {
            seen.asked = Some(Instant::now());
        }
        // `egui` answers an input with a few frames, such as the focus it gets when the window of the other test closes
        if seen.asked.is_none_or(|asked| asked.elapsed() > ANSWER) {
            seen.unasked.push(Instant::now());
        }
        seen.is_ready = view.slice::<EngineStatus>() == Some(&EngineStatus::Ready);
        let is_open = view.slice::<OpenDocuments>().is_some_and(|documents| documents.active.is_some());
        // Pictures count only with a document in front
        seen.pictures = if is_open { view.slice::<Pictures>().unwrap().count() } else { 0 };
    }
}

/// Waits for the rest after the start, watches, and closes the window. Answers the frames nobody asked for.
fn watch(ctx: &Context, seen: &Mutex<Seen>, wants_page: bool) -> Result<usize, String> {
    let start = Instant::now();
    let from = loop {
        std::thread::sleep(Duration::from_millis(20));
        let now = seen.lock().unwrap();
        let is_resting = now.all.last().is_some_and(|last| last.elapsed() > REST);
        // At rest, and with what was asked for on the screen
        if now.is_ready && is_resting && (now.pictures > 0) == wants_page {
            break Instant::now();
        }
        // Closing the window lets the test end with a reason
        if start.elapsed() > DEADLINE {
            let (frames, pictures) = (now.all.len(), now.pictures);
            drop(now);
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return Err(format!("the app never came to rest: {frames} frames, {pictures} pictures"));
        }
    };
    // The behaviour is that time passes and nothing is drawn
    std::thread::sleep(IDLE);
    let drawn = seen.lock().unwrap().unasked.iter().filter(|at| **at > from).count();
    ctx.send_viewport_cmd(ViewportCommand::Close);
    Ok(drawn)
}

/// Runs the app with these files open and counts the frames of ten quiet seconds.
fn frames_when_idle(name: &str, files: Vec<String>) -> usize {
    // The tests with a window take turns, also those of `vd-platform`: when another window opens, X11 has this one drawn
    // again, and `egui` has no event for that
    let screen = std::fs::File::create(std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("screen.lock")).unwrap();
    screen.lock().unwrap();
    // A data folder of its own, never one that is in use
    let data = std::env::temp_dir().join(format!("viewdocs-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&data).unwrap();
    let platform = viewdocs::native_platform(Some(data.clone())).unwrap();
    assert_eq!(platform.paths.data_dir().unwrap(), data);
    let (seen, wants_page) = (Arc::new(Mutex::new(Seen::default())), !files.is_empty());
    let (to_app, answer) = (seen.clone(), Arc::new(Mutex::new(None)));
    let result = answer.clone();
    // With the graphics that the app itself would take: a virtual machine may have no OpenGL
    let parts = (platform, files, to_app, result);
    viewdocs::with_first_that_works(viewdocs::GRAPHICS, parts, |graphics, parts| {
        let create = |cc: &eframe::CreationContext<'_>| -> Result<Box<dyn eframe::App>, viewdocs::Error> {
            let (platform, files, to_app, result) = parts.take().ok_or("the app was built already")?;
            let app = viewdocs::build(&cc.egui_ctx, platform, files, false)?;
            // Another thread, because the window must be free to sleep
            let (ctx, seen) = (cc.egui_ctx.clone(), to_app.clone());
            std::thread::spawn(move || *result.lock().unwrap() = Some(watch(&ctx, &seen, wants_page)));
            Ok(Box::new(Watched { app, seen: to_app }))
        };
        // Returns when the watcher has closed the window
        Ok(eframe::run_native("ViewDocs", vd_shell::window_options(graphics), Box::new(create))?)
    })
    .unwrap();
    std::fs::remove_dir_all(&data).ok();
    let drawn = answer.lock().unwrap().take().expect("the window was closed by hand");
    println!("{name}: {} frames in all, {drawn:?} while idle", seen.lock().unwrap().all.len());
    drawn.unwrap()
}

fn the_home_screen_draws_no_frame_in_10_s() {
    assert_eq!(frames_when_idle("home", Vec::new()), 0);
}

fn an_open_document_draws_no_frame_in_10_s() {
    // A real page, whose pictures and viewport have settled
    let file = manifest().unwrap().into_iter().find(|file| file.path.ends_with(".txt")).unwrap();
    let path = std::env::temp_dir().join(format!("viewdocs-idle-{}.txt", std::process::id()));
    std::fs::write(&path, file.bytes().unwrap()).unwrap();
    let drawn = frames_when_idle("document", vec![path.to_str().unwrap().to_owned()]);
    std::fs::remove_file(&path).ok();
    assert_eq!(drawn, 0);
}

const TESTS: [(&str, fn()); 2] = [
    ("the_home_screen_draws_no_frame_in_10_s", the_home_screen_draws_no_frame_in_10_s),
    ("an_open_document_draws_no_frame_in_10_s", an_open_document_draws_no_frame_in_10_s),
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some(vd_platform::native::ENGINE_HOST_ARG) {
        return viewdocs::engine_host::run();
    }
    // What a test runner asks: which tests there are, and to run the ones it names
    if args.iter().any(|arg| arg == "--list") {
        let listed = TESTS.iter().filter(|_| !args.iter().any(|arg| arg == "--ignored"));
        listed.for_each(|(name, _)| println!("{name}: test"));
        return ExitCode::SUCCESS;
    }
    // Without a name all of them run, one after another
    let is_asked = |name: &str| args.iter().all(|arg| arg.starts_with("--")) || args.iter().any(|arg| arg == name);
    TESTS.iter().filter(|(name, _)| is_asked(name)).for_each(|(_, test)| test());
    ExitCode::SUCCESS
}
