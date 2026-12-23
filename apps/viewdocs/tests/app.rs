//! The app as the composition root builds it, with the real engine process, without a window. The operating system is a
//! fake one: its picker answers at once, and its files are in memory.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{Queryable, by};
use vd_contracts::OpenDocuments;
use vd_platform::fake::FakePlatform;
use vd_platform::native::{ENGINE_HOST_ARG, PackFontProvider, ProcessEngineHost};
use vd_platform::{FontProvider, Platform};
use vd_test_support::corpus::manifest;
use viewdocs::{App, build, native_platform};

const DEADLINE: Duration = Duration::from_secs(30);

type Window = Harness<'static, App>;

/// The fake system with one text file, the fonts of the app and the real engine process.
fn system() -> (FakePlatform, Platform) {
    let fake = FakePlatform::default();
    let text = manifest().unwrap().into_iter().find(|file| file.path.ends_with(".txt")).unwrap();
    fake.files.add("/home/someone/Notes.txt", "Notes.txt", &text.bytes().unwrap());
    // As the native platform finds them
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    for font in PackFontProvider::for_this_os(pack).bundled_fonts().unwrap() {
        fake.fonts.add_bundled(font);
    }
    // The program itself is the engine process
    let host = ProcessEngineHost::new(PathBuf::from(env!("CARGO_BIN_EXE_viewdocs")), vec![ENGINE_HOST_ARG.into()]);
    let platform = Platform { engine_host: Arc::new(host), ..fake.platform() };
    (fake, platform)
}

fn window(platform: Platform, files: &[&str]) -> Window {
    let files = files.iter().map(|file| (*file).to_owned()).collect();
    // The size of the real window
    Harness::builder()
        .with_size(vec2(1280.0, 860.0))
        .with_step_dt(0.02)
        .build_eframe(|cc| build(&cc.egui_ctx, platform, files, false).unwrap())
}

fn count(window: &Window, id: &str) -> usize {
    window.query_all(by().predicate(|node| node.author_id() == Some(id))).count()
}

/// Draws frames until the widget is there.
fn wait_for(window: &mut Window, id: &str) {
    let start = Instant::now();
    while count(window, id) == 0 {
        assert!(start.elapsed() < DEADLINE, "{id} never came");
        window.step();
        // The engine is another process and needs its time
        std::thread::yield_now();
    }
}

fn active(window: &Window) -> Option<String> {
    let view = window.state().read();
    let documents = view.slice::<OpenDocuments>().unwrap();
    documents.active.map(|id| documents.get(id).unwrap().name.clone())
}

#[test]
fn a_file_from_the_picker_is_shown_with_its_pixels() {
    let (fake, platform) = system();
    let mut window = window(platform, &[]);
    wait_for(&mut window, "open-file-button");
    assert_eq!(active(&window), None);
    // The first click may come before the engine is ready: then the failure offers the same file again
    let start = Instant::now();
    let is_ready = |window: &Window| {
        *window.state().read().slice::<vd_contracts::EngineStatus>().unwrap() == vd_contracts::EngineStatus::Ready
    };
    while !is_ready(&window) {
        assert!(start.elapsed() < DEADLINE, "the engine never started");
        window.step();
    }
    // Two paths of one user: the picker, then the page
    fake.dialogs.answer(Some(vec!["/home/someone/Notes.txt".into()]));
    window.get(by().predicate(|node| node.author_id() == Some("open-file-button"))).click();
    wait_for(&mut window, "page-canvas");
    assert_eq!(active(&window).as_deref(), Some("Notes.txt"));
    assert_eq!(count(&window, "open-file-button"), 0);
    // Nothing went wrong, and the log has neither the name nor the folder of the file
    let log = format!("{:?}", fake.log.lines());
    assert!(!log.contains("Error") && !log.contains("Notes") && !log.contains("someone"), "{log}");
}

#[test]
fn a_file_of_the_command_line_opens_by_itself() {
    let (_fake, platform) = system();
    // Nobody clicks
    let mut window = window(platform, &["/home/someone/Notes.txt"]);
    wait_for(&mut window, "page-canvas");
    assert_eq!(active(&window).as_deref(), Some("Notes.txt"));
}

#[test]
fn a_picker_that_does_not_work_is_logged_and_the_home_screen_stays() {
    let (fake, platform) = system();
    // What the native platform has until its picker is built
    let dialogs = Arc::new(vd_platform::native::UnsupportedDialogs);
    let mut window = window(Platform { dialogs, ..platform }, &[]);
    wait_for(&mut window, "open-file-button");
    // The click must not take the app down
    window.get(by().predicate(|node| node.author_id() == Some("open-file-button"))).click();
    window.run_steps(5);
    assert_eq!(count(&window, "open-file-button"), 1);
    assert!(format!("{:?}", fake.log.lines()).contains("no file picker: unsupported-on-platform"));
}

#[cfg(debug_assertions)]
#[test]
fn a_debug_build_uses_the_data_folder_viewdocs_dev() {
    // Without the variable, and with it: never the folder of the installed app
    let folder = |chosen: Option<PathBuf>| native_platform(chosen).unwrap().paths.data_dir().unwrap();
    let usual = folder(None);
    assert_eq!(usual.file_name().unwrap(), "ViewDocs-dev");
    let installed = usual.with_file_name("ViewDocs");
    assert_eq!(folder(Some(installed)), usual);
    // A folder of one's own is taken as it is
    let own = std::env::temp_dir().join("viewdocs-own");
    assert_eq!(folder(Some(own.clone())), own);
}
