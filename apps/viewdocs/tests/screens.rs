//! What a user sees of the whole app, without a window: the real features, screens and engine process over a fake system.
// Ported: $SRC packages/ui-dom/test/app.test.tsx
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{Event, Key, Modifiers, ViewportCommand, ViewportId, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable, by};
use vd_contracts::{AppTheme, EngineStatus, ViewSettings};
use vd_e2e_client::Fixtures;
use vd_kernel::CommandRequest;
use vd_platform::fake::FakePlatform;
use vd_platform::native::{ENGINE_HOST_ARG, PackFontProvider, ProcessEngineHost};
use vd_platform::{EngineChild, EngineHost, EngineProcess, ExitListener, FontProvider, Platform};
use viewdocs::{App, build};

/// The time from one frame to the next.
const FRAME: Duration = Duration::from_millis(20);
const DEADLINE: Duration = Duration::from_secs(30);
/// Of the protected file of the fixtures.
const PASSWORD: &str = "ViewDocs1";

/// The real engine processes, so that a test can end one.
struct Engines {
    host: ProcessEngineHost,
    newest: Mutex<Option<Arc<dyn EngineProcess>>>,
}

/// The app's half of a process that the test holds as well.
struct Shared(Arc<dyn EngineProcess>);

impl EngineProcess for Shared {
    fn id(&self) -> u32 {
        self.0.id()
    }

    fn kill(&self) -> vd_platform::Result<()> {
        self.0.kill()
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // The app lets go of an engine to end it
        self.0.kill().ok();
    }
}

impl EngineHost for Engines {
    fn spawn(&self, on_exit: ExitListener) -> vd_platform::Result<EngineChild> {
        let mut child = self.host.spawn(on_exit)?;
        // Both hold the same one
        let process: Arc<dyn EngineProcess> = Arc::from(child.process);
        child.process = Box::new(Shared(process.clone()));
        *self.newest.lock().unwrap() = Some(process);
        Ok(child)
    }
}

struct Window {
    fake: FakePlatform,
    engines: Arc<Engines>,
    app: Harness<'static, App>,
}

/// The app on a system with these files, by their keys in the fixtures; `/<name>` is the path of each.
fn window_on(fake: FakePlatform, keys: &[&str]) -> Window {
    // Each test has a folder of its own, for tests run at the same time
    let folder = tempfile_dir();
    let fixtures = Fixtures::prepare(&folder).unwrap();
    for key in keys {
        let path = fixtures.path(key).unwrap();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        fake.files.add(&format!("/{name}"), &name, &std::fs::read(&path).unwrap());
    }
    std::fs::remove_dir_all(&folder).ok();
    // The fonts as the native platform finds them
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    for font in PackFontProvider::for_this_os(pack).bundled_fonts().unwrap() {
        fake.fonts.add_bundled(font);
    }
    // The program itself is the engine process
    let host = ProcessEngineHost::new(PathBuf::from(env!("CARGO_BIN_EXE_viewdocs")), vec![ENGINE_HOST_ARG.into()]);
    let engines = Arc::new(Engines { host, newest: Mutex::default() });
    let platform = Platform { engine_host: engines.clone(), ..fake.platform() };
    let app = Harness::builder()
        .with_size(vec2(1280.0, 860.0))
        .with_step_dt(0.02)
        .build_eframe(|cc| build(&cc.egui_ctx, platform, Vec::new(), false).unwrap());
    let mut window = Window { fake, engines, app };
    window.until("the engine", |window| window.slice::<EngineStatus>() == Some(EngineStatus::Ready));
    window
}

fn window(keys: &[&str]) -> Window {
    window_on(FakePlatform::default(), keys)
}

/// A new folder for the files of one test.
fn tempfile_dir() -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static SO_FAR: AtomicUsize = AtomicUsize::new(0);
    // The process and a number make it unique
    let name = format!("viewdocs-screens-{}-{}", std::process::id(), SO_FAR.fetch_add(1, Ordering::SeqCst));
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// A file as the system hands it over.
#[derive(Debug)]
struct Dropped(PathBuf);

impl eframe::egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        // The app opens files by their path
        Err("not read here".to_owned())
    }
}

impl Window {
    fn slice<T: Clone + Send + Sync + 'static>(&self) -> Option<T> {
        self.app.state().read().slice::<T>().cloned()
    }

    /// Draws frames until it is so; the engine is another process and needs its time.
    fn until(&mut self, what: &str, is_so: impl Fn(&Self) -> bool) {
        // A wait that never ends must fail, not hang
        let start = Instant::now();
        while !is_so(self) {
            assert!(
                start.elapsed() < DEADLINE,
                "never: {what}; dialogs {:?}",
                self.slice::<vd_feature_interaction::Dialogs>()
            );
            // The clock of the fake system moves with the frames
            self.fake.clock.advance(FRAME);
            self.app.step();
            std::thread::yield_now();
        }
    }

    fn wait_for(&mut self, id: &'static str) {
        self.until(id, |window| window.count(id) > 0);
    }

    fn wait_gone(&mut self, id: &'static str) {
        self.until(&format!("{id} is gone"), |window| window.count(id) == 0);
    }

    fn count(&self, id: &str) -> usize {
        self.app.query_all(by().predicate(|node| node.author_id() == Some(id))).count()
    }

    /// The words of each such element: texts have a value, controls a label.
    fn texts(&self, id: &str) -> Vec<String> {
        let nodes = self.app.query_all(by().predicate(|node| node.author_id() == Some(id)));
        // A label where there is one
        let text = |node: &egui_kittest::Node<'_>| {
            let node = node.accesskit_node();
            node.label().or(node.value()).unwrap_or_default()
        };
        nodes.map(|node| text(&node)).collect()
    }

    fn text(&self, id: &str) -> String {
        self.texts(id).into_iter().next().unwrap_or_else(|| panic!("no {id}"))
    }

    /// What stands in a field.
    fn value(&self, id: &str) -> String {
        let field = self.app.get(by().predicate(|node| node.author_id() == Some(id)));
        field.accesskit_node().value().unwrap_or_default()
    }

    fn wait_text(&mut self, id: &str, text: &str) {
        self.until(&format!("{id}: {text}"), |window| window.texts(id).first().is_some_and(|shown| shown == text));
    }

    fn click_nth(&mut self, id: &str, nth: usize) {
        self.app.query_all(by().predicate(|node| node.author_id() == Some(id))).nth(nth).unwrap().click();
        self.app.run_steps(3);
    }

    fn click(&mut self, id: &str) {
        self.click_nth(id, 0);
    }

    fn press(&mut self, modifiers: Modifiers, key: Key) {
        self.app.key_press_modifiers(modifiers, key);
        self.app.run_steps(3);
    }

    fn type_text(&mut self, text: &str) {
        self.app.event(Event::Text(text.to_owned()));
        self.app.run_steps(3);
    }

    /// Files let go over the window.
    fn drop_files(&mut self, paths: &[&str]) {
        let files = paths.iter().map(|path| Arc::new(Dropped(path.into())) as _);
        self.app.input_mut().dropped_files = files.collect();
        self.app.step();
    }

    /// Runs a command as a screen would ask for it.
    fn run(&mut self, request: CommandRequest) {
        self.app.state_mut().kernel_mut().dispatch(request, vd_contracts::Origin::Ui).unwrap();
        self.app.run_steps(3);
    }

    fn open(&mut self, names: &[&str]) {
        let paths: Vec<_> = names.iter().map(|name| format!("/{name}")).collect();
        self.run(CommandRequest::named("documents.open", serde_json::json!({ "paths": paths })));
    }

    /// Opens files and waits until the last one is in front, without the notice about its fonts.
    fn show(&mut self, names: &[&str]) {
        self.open(names);
        self.wait_text("file-chip", names.last().unwrap());
        self.until("the notices", |window| window.count("doc-tab-select") == names.len());
        // A notice about fonts covers the window
        while self.count("warnings-modal") > 0 {
            self.press(Modifiers::NONE, Key::Escape);
        }
    }

    /// Ends the engine as a crash does.
    fn kill_engine(&self) {
        self.engines.newest.lock().unwrap().as_ref().unwrap().kill().unwrap();
    }

    fn theme(&self) -> Option<AppTheme> {
        self.slice::<ViewSettings>().and_then(|settings| settings.app_theme)
    }
}

const NOTES: &str = "Notes.txt";
const REPORT: &str = "Quarterly report.docx";
const BUDGET: &str = "Budget 2026.xlsx";
const DECK: &str = "Pitch deck.pptx";

// Ported: "[F-UI-12] starts on the home screen and shows a Word document with its pager, status bar and page frames"
#[test]
fn a_document_takes_the_place_of_the_home_screen() {
    // Nothing open yet
    let mut window = window(&["report"]);
    assert_eq!((window.count("empty-state"), window.text("state-title").as_str()), (1, "Drop a file here"));
    window.show(&[REPORT]);
    window.wait_for("page-frame");
    // Everything that stands around the pages
    assert_eq!((window.count("empty-state"), window.text("file-chip").as_str()), (0, REPORT));
    assert_eq!((window.value("pager-input").as_str(), window.text("status-left").as_str()), ("1", "Page 1 of 8"));
    assert_eq!(window.theme(), Some(AppTheme::Light));
}

// Ported: "[F-UI-12] Ctrl+F opens the search bar and a query finds the match"
#[test]
fn a_word_is_found_and_escape_closes_the_bar() {
    let mut window = window(&["text"]);
    window.show(&[NOTES]);
    window.press(Modifiers::COMMAND, Key::F);
    window.wait_for("search-bar");
    // Nowhere in the notes
    window.type_text("zzzz");
    window.wait_text("search-count", "No results");
    // Typed over the first word
    window.press(Modifiers::COMMAND, Key::A);
    window.type_text("e");
    window.until("matches", |window| window.text("search-count").starts_with("1 of "));
    window.press(Modifiers::NONE, Key::Escape);
    window.wait_gone("search-bar");
}

// Ported: "[F-UI-12] a password-protected file shows the dialog, reports a wrong password, and opens with the right one"
#[test]
fn a_protected_file_asks_until_the_password_is_right() {
    let mut window = window(&["secret"]);
    window.open(&["Secret.docx"]);
    window.wait_for("password-modal");
    // The field has the focus
    window.type_text("wrong");
    window.click("password-open");
    window.wait_for("password-wrong");
    // The dialog has stayed for another try
    window.type_text(PASSWORD);
    window.click("password-open");
    window.wait_text("file-chip", "Secret.docx");
    assert_eq!(window.count("password-modal"), 0);
}

// Ported: "[F-UI-12] a damaged file shows the error state with a retry that opens it again"
#[test]
fn a_damaged_file_can_be_tried_again_when_it_is_mended() {
    let mut window = window(&["broken", "report"]);
    // Its content is no document
    window.open(&["Broken.docx"]);
    window.wait_for("error-state");
    assert_eq!(window.text("state-title"), "This file can't be opened.");
    // The same path with a good file in it
    let good = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    window.fake.files.add("/Broken.docx", "Broken.docx", &good);
    window.click("error-retry");
    window.wait_text("file-chip", "Broken.docx");
}

// Ported: "[F-UI-12] a sheet shows the cell bar, the tabs (hidden ones marked) and no pager"
#[test]
fn a_workbook_has_cells_and_sheets_but_no_pages() {
    let mut window = window(&["budget"]);
    window.show(&[BUDGET]);
    window.wait_for("cell-address");
    // The first cell is chosen
    assert_eq!(window.value("cell-address"), "A1");
    assert_eq!((window.count("pager-input"), window.texts("sheet-tab").len()), (0, 3));
    // The hidden one says so
    let tabs = window.app.query_all(by().predicate(|node| node.author_id() == Some("sheet-tab")));
    let hidden: Vec<_> = tabs.map(|tab| tab.accesskit_node().description().is_some()).collect();
    assert_eq!(hidden, [false, false, true]);
}

// Ported: "[F-UI-12] a presentation shows slide status and Present, and the show opens and closes with Escape"
#[test]
fn the_show_takes_the_screen_and_gives_it_back() {
    let mut window = window(&["deck"]);
    window.show(&[DECK]);
    assert!(window.text("status-left").starts_with("Slide 1 of "), "{}", window.text("status-left"));
    window.click("present-button");
    window.wait_for("slideshow");
    // Counted in the bar of the show, and the way out is there
    assert!(window.text("show-count").starts_with("1 / "), "{}", window.text("show-count"));
    // Back to the slides
    window.press(Modifiers::NONE, Key::Escape);
    window.wait_gone("slideshow");
    assert_eq!(window.count("present-button"), 1);
}

// Ported: "[F-UI-12] changing the theme preference through More updates the document theme"
#[test]
fn the_theme_of_the_settings_is_drawn_at_once() {
    let mut window = window(&[]);
    let canvas = |window: &Window| window.app.ctx.theme();
    assert_eq!(canvas(&window), eframe::egui::Theme::Light);
    // As the entry of the More menu asks for it
    window.run(CommandRequest::named("settings.update", serde_json::json!({ "appTheme": "dark" })));
    assert_eq!((canvas(&window), window.theme()), (eframe::egui::Theme::Dark, Some(AppTheme::Dark)));
}

/// A system in this theme, with these settings of an earlier run.
fn system(theme: AppTheme, settings: Option<&str>) -> FakePlatform {
    // The settings are there before the app starts
    let fake = FakePlatform::default();
    fake.theme.set(theme);
    settings.into_iter().for_each(|text| fake.platform().store.set("settings.json", text).unwrap());
    fake
}

// Ported: "[F-UI-12] on the first launch the system picks the theme once; the app saves it and a later system change does not move it"
#[test]
fn the_system_picks_the_theme_only_at_the_first_launch() {
    let fake = system(AppTheme::Dark, None);
    let mut window = window_on(fake, &[]);
    window.until("the dark theme", |window| window.theme() == Some(AppTheme::Dark));
    // Later the system turns light, and the choice stays
    window.fake.theme.set(AppTheme::Light);
    window.app.run_steps(5);
    assert_eq!(window.theme(), Some(AppTheme::Dark));
    // It is in the file, for the next launch
    let saved = window.fake.platform().store.get("settings.json").unwrap();
    assert!(saved.contains("\"appTheme\":\"dark\""), "{saved}");
}

// Ported: "[F-UI-12] a saved theme wins over the system and is not rewritten; a file from the Auto days counts as not chosen"
#[test]
fn a_saved_theme_wins_over_the_system() {
    let fake = system(AppTheme::Dark, Some(r#"{"view":{"appTheme":"light"}}"#));
    let mut window = window_on(fake, &[]);
    window.until("the light theme", |window| window.theme() == Some(AppTheme::Light));
    // Not asked at all, and nothing written over it
    window.app.run_steps(5);
    assert_eq!((window.theme(), window.fake.theme.reads()), (Some(AppTheme::Light), 0));
}

// Ported: "[F-UI-12] settings saved while Auto existed (\"system\") get the system's theme once and are then saved as a real choice"
#[test]
fn settings_of_the_auto_days_get_the_theme_of_the_system() {
    let fake = system(AppTheme::Dark, Some(r#"{"view":{"appTheme":"system"}}"#));
    let mut window = window_on(fake, &[]);
    window.until("the dark theme", |window| window.theme() == Some(AppTheme::Dark));
}

// Ported: "[F-UI-12] dropped files are resolved by the host and opened"
#[test]
fn a_dropped_file_opens() {
    let mut window = window(&["text"]);
    window.drop_files(&["/Notes.txt"]);
    window.wait_text("file-chip", NOTES);
}

// Ported: "[F-UI-14] every open document is a tab; clicking switches, x closes, and + opens the file picker"
#[test]
fn a_tab_shows_its_document_and_plus_asks_for_another() {
    let mut window = window(&["text", "budget"]);
    window.show(&[NOTES, BUDGET]);
    assert_eq!(window.texts("doc-tab-select"), [NOTES, BUDGET]);
    window.click("doc-tab-select");
    window.wait_text("file-chip", NOTES);
    // Asked once and cancelled
    window.click("tab-add");
    window.until("the picker", |window| window.fake.dialogs.calls().len() == 1);
    // The one that is left takes over
    window.click("doc-tab-close");
    window.wait_text("file-chip", BUDGET);
    assert_eq!(window.texts("doc-tab-select"), [BUDGET]);
}

// Ported: "[F-UI-14] Ctrl+Tab cycles the tabs and Ctrl+W closes the active one"
#[test]
fn the_keys_of_the_tabs_work_in_the_whole_window() {
    let mut window = window(&["text", "report"]);
    window.show(&[NOTES, REPORT]);
    // From the last one round to the first
    window.press(Modifiers::CTRL, Key::Tab);
    window.wait_text("file-chip", NOTES);
    // The other one takes over
    window.press(Modifiers::COMMAND, Key::W);
    window.wait_text("file-chip", REPORT);
    assert_eq!(window.texts("doc-tab-select"), [REPORT]);
}

// Ported: "[F-UI-15] a failed open next to an open document is an error notification with a Try again action"
#[test]
fn a_file_that_fails_beside_a_document_is_told_in_a_card() {
    let mut window = window(&["text", "broken"]);
    window.show(&[NOTES]);
    window.open(&["Broken.docx"]);
    window.wait_for("toast");
    // The document stays on screen
    assert_eq!((window.count("error-state"), window.text("file-chip").as_str()), (0, NOTES));
    assert_eq!(window.text("toast-title"), "This file can't be opened.");
    assert_eq!(window.text("toast-action"), "Try again");
    // The button opens the same file: mended, it is a second document
    let good = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    window.fake.files.add("/Broken.docx", "Broken.docx", &good);
    window.click("toast-action");
    window.wait_text("file-chip", "Broken.docx");
    assert_eq!((window.count("toast"), window.texts("doc-tab-select").len()), (0, 2));
}

// Ported: "[F-DESK-194] after an engine restart the window says so once, and a normal start says nothing"
#[test]
fn a_new_engine_is_told_once_and_the_first_one_is_not() {
    let mut window = window(&[]);
    // The engine has started, for the first time
    window.app.run_steps(5);
    assert_eq!(window.count("toast"), 0);
    // It dies, and another one starts
    window.kill_engine();
    window.wait_for("toast");
    window.app.run_steps(5);
    assert_eq!((window.count("toast"), window.text("toast-message").as_str()), (1, "The viewer restarted."));
}

#[test]
fn an_engine_that_cannot_stay_leaves_one_button_that_starts_the_app_again() {
    let mut window = window(&["text"]);
    window.show(&[NOTES]);
    // Four times within a minute
    for _ in 0..4 {
        window.until("an engine", |window| window.slice::<EngineStatus>() == Some(EngineStatus::Ready));
        window.kill_engine();
        window.until("its end", |window| window.slice::<EngineStatus>() != Some(EngineStatus::Ready));
    }
    window.wait_for("engine-stopped");
    // Nothing of the old document, and no key does anything
    window.press(Modifiers::COMMAND, Key::O);
    window.press(Modifiers::COMMAND, Key::K);
    assert_eq!(["file-chip", "page-canvas", "doc-tab", "palette"].map(|id| window.count(id)), [0; 4]);
    assert!(window.fake.dialogs.calls().is_empty());
    // The run ends; the case of F-DESK-194 follows it into the next one
    window.app.get(by().predicate(|node| node.author_id() == Some("engine-restart"))).click();
    window.until("the window closes", |window| {
        let root = window.app.output().viewport_output.get(&ViewportId::ROOT);
        root.is_some_and(|root| root.commands.contains(&ViewportCommand::Close))
    });
}
