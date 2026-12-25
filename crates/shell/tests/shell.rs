//! The window with the features it talks to: keys, menu, questions, notices, dropped files, full screen and sizes.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::accesskit::Role;
use eframe::egui::os::OperatingSystem;
use eframe::egui::{
    DroppedFile, Event, Id, Key, Modifiers, OutputCommand, PointerButton, Shape, TextEdit, Ui, ViewportCommand,
    ViewportId, pos2, vec2,
};
use egui_kittest::kittest::{NodeT, Queryable, by};
use egui_kittest::{Harness, Node};
use serde_json::json;
use vd_contracts::{EngineCapabilities, EngineError, EngineStatus, KindCapabilities, OpenDocuments, Origin};
use vd_feature_documents::{DocumentsFeature, OpenState};
use vd_feature_interaction::{Dialogs, InteractionFeature, Panel};
use vd_feature_notifications::{Notifications, NotificationsFeature};
use vd_feature_recents::RecentsFeature;
use vd_feature_settings::SettingsFeature;
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::{
    Command as KernelCommand, CommandError, CommandRequest, Ctx, Effect, Feature, Inbox, InstallError, Installer,
    Kernel, KernelParts, ReadView,
};
use vd_platform::fake::FakePlatform;
use vd_platform::{MenuItem, MenuListener, MenuModel, NativeMenu, Platform};
use vd_shell::{Root, Shell, ShellParts, waker};
use vd_test_support::documents::{FakePaged, FakeSlides};
use vd_test_support::fixtures;
use vd_test_support::kernel::FakeEngine;
use vd_ui_kit::theme::Breakpoint;
use vd_ui_kit::widgets::Look;
use vd_ui_kit::{Intents, fonts};
use vd_viewer_model::keys::{Command, Only, Shift, VIEWER_KEYS};

const DEADLINE: Duration = Duration::from_secs(20);
const FIELD: &str = "field";

/// What the engine feature of the app provides.
struct Engine;

struct Ready;

impl KernelCommand for Ready {
    const ID: &'static str = "engine.ready";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        *ctx.slice_mut::<EngineStatus>()? = EngineStatus::Ready;
        Ok(())
    }
}

/// Asks for the screen, as the slide show does.
struct Wish;

impl KernelCommand for Wish {
    const ID: &'static str = "test.wish";
    type Params = bool;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, is_on: bool) -> Result<(), CommandError> {
        ctx.effect(Effect::FullScreen(is_on));
        Ok(())
    }
}

/// What the button of a notice runs.
struct Noted;

#[derive(Clone, Default)]
struct Notes(Vec<Origin>);

impl KernelCommand for Noted {
    const ID: &'static str = "test.noted";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        let origin = ctx.origin();
        ctx.slice_mut::<Notes>()?.0.push(origin);
        Ok(())
    }
}

impl Feature for Engine {
    fn id(&self) -> &'static str {
        "engine"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // Whether it runs, and what the tests look at
        installer.slice(EngineStatus::default())?;
        installer.slice(Notes::default())?;
        installer.command::<Noted>()?;
        installer.command::<Wish>()?;
        installer.command::<Ready>()
    }
}

/// A screen with one text field. It notes what the window hands on to it.
#[derive(Default)]
struct Script {
    text: String,
    ran: Vec<Command>,
    size: Option<Breakpoint>,
    /// Whether every command asks for a note.
    asks: bool,
    /// Closes the field on Enter, as the go-to field does.
    is_closed: bool,
}

struct Screen(Arc<Mutex<Script>>);

fn render_field(ui: &mut Ui, script: &mut Script) {
    let field = ui.add(TextEdit::singleline(&mut script.text).id(Id::unique(FIELD)));
    ui.ctx().accesskit_node_builder(field.id, |node| node.set_label(FIELD));
    // Enter closes it, as it does the go-to field
    script.is_closed = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
}

impl Root for Screen {
    fn render_root(&mut self, ui: &mut Ui, _look: Look, size: Breakpoint, _view: &ReadView, _out: &mut Intents) {
        let mut script = self.0.lock().unwrap();
        // What the window hands over with every frame
        script.size = Some(size);
        // Only the field takes keys; everything else is the window's
        if !script.is_closed {
            render_field(ui, &mut script);
        }
    }

    fn run(&mut self, command: Command, _view: &ReadView, out: &mut Intents) {
        let mut script = self.0.lock().unwrap();
        script.ran.push(command);
        out.extend(script.asks.then(|| CommandRequest::of::<Noted>(())));
    }
}

/// A file as the system hands it over.
#[derive(Debug)]
struct Dropped(PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("the window never reads a file".into())
    }
}

/// A computer without menu bars.
struct NoMenu;

impl NativeMenu for NoMenu {
    fn install(&self, _menu: &MenuModel, _on_click: MenuListener) -> vd_platform::Result<()> {
        Err(EngineError::UnsupportedOnPlatform { feature: "menu".into() })
    }
}

struct App {
    window: Harness<'static, Shell<Screen>>,
    inbox: Inbox,
    platform: FakePlatform,
    engine: Arc<FakeEngine>,
    script: Arc<Mutex<Script>>,
}

/// Opens what the names of the tests say.
fn engine() -> FakeEngine {
    let kind = |format: &str| KindCapabilities { formats: vec![format.to_owned()], ..KindCapabilities::default() };
    let capabilities = EngineCapabilities { word: kind("docx"), slides: kind("pptx"), ..EngineCapabilities::default() };
    // Three pages, or three slides
    FakeEngine::default().with_capabilities(capabilities).with_open(|request, _| {
        let is_slides = request.name.ends_with(".pptx");
        Ok(if is_slides { FakeSlides::new(3, &[], &[]).open() } else { FakePaged::word(3).open() })
    })
}

/// Puts a real file there: its kind is read from its bytes.
fn add(platform: &FakePlatform, path: &str) {
    let real = if path.ends_with(".pptx") { "slides/a-af2757ae.pptx" } else { "word/a-ab5c44b9.docx" };
    let bytes = std::fs::read(fixtures().join("corpus").join(real)).unwrap();
    platform.files.add(path, path.rsplit('/').next().unwrap(), &bytes);
}

impl App {
    fn new() -> Self {
        Self::with(OperatingSystem::Windows, |platform| platform)
    }

    fn with(os: OperatingSystem, change: impl FnOnce(Platform) -> Platform) -> Self {
        let (platform, script) = (FakePlatform::default(), Arc::new(Mutex::new(Script::default())));
        let (services, screen, engine) = (change(platform.platform()), Screen(script.clone()), Arc::new(engine()));
        // The kernel is made inside the window, and the tests keep its inbox
        let (mut inbox, for_kernel) = (None, engine.clone());
        // As the composition root does it, with the features that the window knows
        let window =
            Harness::builder().with_os(os).with_step_dt(0.02).with_size(vec2(1300.0, 800.0)).build_eframe(|cc| {
                cc.egui_ctx.set_fonts(fonts::definitions(fonts::bundled_inter()));
                let kernel = Kernel::new(KernelParts {
                    platform: services.clone(),
                    engine: for_kernel,
                    features: vec![
                        Box::new(SettingsFeature),
                        Box::new(RecentsFeature),
                        Box::new(InteractionFeature),
                        Box::new(NotificationsFeature),
                        Box::new(Engine),
                        Box::new(DocumentsFeature::new(limits_for(LimitsProfile::Desktop))),
                    ],
                    wake: waker(&cc.egui_ctx),
                })
                .unwrap();
                inbox = Some(kernel.inbox());
                // No file of a command line: nothing ever comes through this
                let when_ready = channel().1;
                Shell::new(&cc.egui_ctx, ShellParts { kernel, platform: services, root: screen, when_ready })
            });
        // The first frames settle the layout
        let mut app = Self { window, inbox: inbox.unwrap(), platform, engine, script };
        app.window.run_steps(3);
        app
    }

    fn read(&self) -> ReadView {
        self.window.state().read()
    }

    fn post(&mut self, request: CommandRequest) {
        self.inbox.post(request, Origin::Watcher);
        self.window.run_steps(2);
    }

    /// Draws frames until `is_so`, because files are opened by other threads.
    fn wait(&mut self, what: &str, is_so: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + DEADLINE;
        while !is_so(self) {
            assert!(Instant::now() < deadline, "never: {what}");
            // Lets the others work; the condition ends the wait
            std::thread::sleep(Duration::from_millis(1));
            self.window.step();
        }
    }

    /// Opens documents by dropping them, and waits until they are there.
    fn open(&mut self, paths: &[&str]) {
        self.post(CommandRequest::of::<Ready>(()));
        // The files first: a drop only names them
        for path in paths {
            add(&self.platform, path);
        }
        self.drop_files(paths.iter().map(PathBuf::from).collect());
        // Other threads read them
        let count = paths.len();
        self.wait("documents open", |app| app.tabs().len() == count);
    }

    fn drop_files(&mut self, paths: Vec<PathBuf>) {
        let files = paths.into_iter().map(|path| Arc::new(Dropped(path)) as _);
        self.window.input_mut().dropped_files = files.collect();
        self.window.step();
    }

    /// The names of the tabs, the active one marked.
    fn tabs(&self) -> Vec<String> {
        let read = self.read();
        let documents = read.slice::<OpenDocuments>().unwrap();
        // A star, as a tab strip would mark it
        let mark = |is_active| if is_active { "*" } else { "" };
        documents.list.iter().map(|d| format!("{}{}", d.name, mark(documents.active == Some(d.id)))).collect()
    }

    fn press(&mut self, modifiers: Modifiers, key: Key) {
        self.window.key_press_modifiers(modifiers, key);
        self.window.run_steps(2);
    }

    /// One frame with all of these keys; the harness itself draws a frame for every event.
    fn frame_with(&mut self, keys: &[(Modifiers, Key)]) {
        let event = |&(modifiers, key)| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        self.window.input_mut().events.extend(keys.iter().map(event));
        self.window.step();
    }

    /// What reached the screen since the last question.
    fn ran(&self) -> Vec<Command> {
        std::mem::take(&mut self.script.lock().unwrap().ran)
    }

    fn focus_field(&mut self) {
        self.window.ctx.memory_mut(|memory| memory.request_focus(Id::unique(FIELD)));
        self.window.run_steps(2);
    }

    fn text(&self) -> String {
        self.script.lock().unwrap().text.clone()
    }

    fn click_menu(&mut self, id: &str) -> Vec<ViewportCommand> {
        self.platform.menu.click(id);
        self.window.step();
        self.told()
    }

    /// What the last frame told the window to do.
    fn told(&self) -> Vec<ViewportCommand> {
        let commands = &self.window.output().viewport_output[&ViewportId::ROOT].commands;
        // The size of the content is told in every frame
        commands.iter().filter(|c| !matches!(c, ViewportCommand::IMERect(_))).cloned().collect()
    }

    fn set_full_screen(&mut self, is_on: bool) {
        self.window.input_mut().viewports.get_mut(&ViewportId::ROOT).unwrap().fullscreen = Some(is_on);
        self.window.step();
    }

    fn ask(&mut self, url: &str) {
        // One of the four questions of the app
        self.post(CommandRequest::named(
            "interaction.ask",
            json!({ "dialog": { "kind": "external-link", "url": url } }),
        ));
    }

    /// The questions that wait, and whether a panel is open.
    fn modals(&self) -> (bool, Option<Panel>) {
        let read = self.read();
        let dialogs = read.slice::<Dialogs>().unwrap();
        (dialogs.current().is_some(), dialogs.panel)
    }

    fn notices(&self) -> usize {
        self.read().slice::<Notifications>().unwrap().items.len()
    }

    fn has(&self, id: &str) -> bool {
        self.window.query_all(by().predicate(|node| node.author_id() == Some(id))).next().is_some()
    }

    fn click(&mut self, id: &str) {
        let at = self.by_id(id).rect().center();
        // Pressed and released in frames of their own, as by a hand
        self.window.hover_at(at);
        self.window.step();
        // Down, then up
        for pressed in [true, false] {
            let modifiers = Modifiers::NONE;
            self.window.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers });
            self.window.step();
        }
        self.window.step();
    }

    /// Takes an entry of the drawn menu; the answer is what the window was told then.
    fn choose(&mut self, menu: &str, entry: &str) -> Vec<ViewportCommand> {
        self.click(&format!("menubar-{menu}"));
        // The menu is open now
        let at = self.by_id(&format!("menu-{entry}")).rect().center();
        self.window.hover_at(at);
        self.window.step();
        // What is told in between belongs to the answer too
        let mut told = Vec::new();
        for pressed in [true, false] {
            let modifiers = Modifiers::NONE;
            self.window.input_mut().events.push(Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            });
            self.window.step();
            told.extend(self.told());
        }
        // The frame after the click answers it, and the next one shows it
        for _ in 0..3 {
            self.window.step();
            told.extend(self.told());
        }
        told
    }

    /// Every text that the last frame drew.
    fn drawn(&self) -> String {
        fn collect(shape: &Shape, out: &mut String) {
            // Shapes may hold others
            match shape {
                Shape::Text(text) => out.push_str(&format!("{}\n", text.galley.text())),
                Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, out)),
                _ => {}
            }
        }
        // One line for each text
        let mut out = String::new();
        self.window.output().shapes.iter().for_each(|clipped| collect(&clipped.shape, &mut out));
        out
    }

    fn by_id<'a>(&'a self, id: &'a str) -> Node<'a> {
        self.window.get(by().predicate(move |node| node.author_id() == Some(id)))
    }
}

/// How `egui` tells a key that the keymap knows by its name in a browser.
fn egui_key(name: &str) -> Key {
    let name = name.strip_prefix("Arrow").unwrap_or(name);
    // `pagedown` of a chord is `PageDown`
    Key::from_name(name).or_else(|| Key::ALL.iter().copied().find(|key| key.name().eq_ignore_ascii_case(name))).unwrap()
}

#[test]
fn every_shortcut_of_the_keymap_reaches_the_screen_or_the_window() {
    let mut app = App::new();
    app.open(&["/a/deck.pptx"]);
    // Enter belongs to the find bar; `_` is Shift and `-`, and Ctrl+C has an event of its own
    let is_elsewhere = |binding: &vd_viewer_model::keys::Binding| {
        binding.only == Only::SearchOpen || binding.key == "_" || binding.command == Command::Copy
    };
    let windows_own = [Command::CloseTab, Command::NextTab, Command::PreviousTab, Command::Fullscreen];
    let mut count = 0;
    for binding in VIEWER_KEYS.iter().filter(|b| !is_elsewhere(b) && !windows_own.contains(&b.command)) {
        // A capital letter without Ctrl is typed with Shift
        let is_capital = !binding.primary && binding.key.len() == 1 && binding.key.to_lowercase() != binding.key;
        let mut modifiers = if binding.primary { Modifiers::COMMAND } else { Modifiers::NONE };
        modifiers.shift = binding.shift == Shift::Down || is_capital;
        app.press(modifiers, egui_key(binding.key));
        assert_eq!(app.ran(), [binding.command], "{binding:?}");
        count += 1;
    }
    assert!(count > 25, "{count}");
    // As Windows tells Ctrl+C, and the minus with Shift
    app.window.event(Event::Copy);
    app.press(Modifiers::COMMAND | Modifiers::SHIFT, Key::Minus);
    assert_eq!(app.ran(), [Command::Copy, Command::ZoomOut]);
    // AltGr is Ctrl and Alt, and types a letter
    app.press(Modifiers::COMMAND | Modifiers::ALT, Key::F);
    assert_eq!(app.ran(), []);
}

#[test]
fn some_keys_mean_something_only_in_slides() {
    let mut app = App::new();
    app.open(&["/a/letter.docx"]);
    // Notes, grid, slide show, and the next slide
    for key in [Key::N, Key::G, Key::F5, Key::ArrowDown] {
        app.press(Modifiers::NONE, key);
    }
    assert_eq!(app.ran(), []);
}

#[test]
fn a_shortcut_typed_in_a_text_field_never_reaches_the_viewer() {
    let mut app = App::new();
    app.open(&["/a/deck.pptx"]);
    app.focus_field();
    // Every plain key that means something in the viewer
    for key in [Key::Num0, Key::Num1, Key::N, Key::G, Key::Home, Key::End, Key::PageDown, Key::ArrowLeft, Key::F4] {
        app.press(Modifiers::NONE, key);
    }
    app.window.event(Event::Text("0n".into()));
    app.window.run_steps(2);
    assert_eq!((app.ran(), app.text()), (Vec::new(), "0n".to_owned()));
    // The chords of the window work there too, as in `$SRC`
    app.press(Modifiers::COMMAND, Key::F);
    assert_eq!(app.ran(), [Command::Search]);
    // The same key outside the field
    app.window.ctx.memory_mut(|memory| memory.surrender_focus(Id::unique(FIELD)));
    app.window.step();
    app.press(Modifiers::NONE, Key::Num0);
    assert_eq!(app.ran(), [Command::ZoomActual]);
}

#[test]
fn a_key_that_closes_the_field_is_still_a_key_of_the_field() {
    let mut app = App::new();
    app.open(&["/a/deck.pptx"]);
    app.focus_field();
    // Enter closes the field in the frame that also has the next key
    app.frame_with(&[(Modifiers::NONE, Key::Enter), (Modifiers::NONE, Key::PageDown)]);
    assert!(app.script.lock().unwrap().is_closed);
    assert_eq!(app.ran(), []);
    // The field is gone, so the next press is for the viewer
    app.press(Modifiers::NONE, Key::PageDown);
    assert_eq!(app.ran(), [Command::NextPage]);
}

#[test]
fn copy_takes_the_text_selected_in_a_field_before_that_of_the_document() {
    let mut app = App::new();
    app.focus_field();
    app.window.event(Event::Text("formula".into()));
    app.window.run_steps(2);
    // Only a caret: the document is copied
    app.window.event(Event::Copy);
    app.window.step();
    assert_eq!(app.ran(), [Command::Copy]);
    // All of it is selected now
    app.press(Modifiers::COMMAND, Key::A);
    app.window.event(Event::Copy);
    app.window.step();
    assert_eq!(app.ran(), []);
}

#[test]
fn escape_with_two_modals_closes_one() {
    let mut app = App::new();
    app.post(CommandRequest::named("interaction.showPanel", json!("shortcuts")));
    app.ask("https://a.example/");
    app.ask("https://b.example/");
    assert_eq!(app.modals(), (true, Some(Panel::Shortcuts)));
    // The questions first, one by one, then the panel that was open before them
    for expected in [(true, Some(Panel::Shortcuts)), (false, Some(Panel::Shortcuts)), (false, None)] {
        app.press(Modifiers::NONE, Key::Escape);
        assert_eq!(app.modals(), expected);
        assert_eq!(app.ran(), []);
    }
    // Nothing is left to close, so the screen gets the key
    app.press(Modifiers::NONE, Key::Escape);
    assert_eq!(app.ran(), [Command::Escape]);
}

#[test]
fn behind_a_modal_the_keys_of_the_viewer_sleep() {
    let mut app = App::new();
    app.open(&["/a/a.docx", "/a/b.docx"]);
    let tabs = app.tabs();
    // A question, then a panel
    for request in [
        CommandRequest::named(
            "interaction.ask",
            json!({ "dialog": { "kind": "external-link", "url": "https://a.example/" } }),
        ),
        CommandRequest::named("interaction.showPanel", json!("properties")),
    ] {
        app.post(request);
        // Keys of the screen and of the window
        for (modifiers, key) in [
            (Modifiers::NONE, Key::PageDown),
            (Modifiers::COMMAND, Key::F),
            (Modifiers::COMMAND, Key::W),
            (Modifiers::COMMAND, Key::Tab),
        ] {
            app.press(modifiers, key);
        }
        assert_eq!((app.ran(), app.tabs()), (Vec::new(), tabs.clone()));
        // Closed, for the next round
        app.press(Modifiers::NONE, Key::Escape);
    }
    app.press(Modifiers::NONE, Key::PageDown);
    assert_eq!(app.ran(), [Command::NextPage]);
}

#[test]
fn the_tab_keys_walk_around_and_close() {
    let mut app = App::new();
    // Without a document there is no tab to act on
    app.press(Modifiers::COMMAND, Key::W);
    app.press(Modifiers::COMMAND, Key::Tab);
    app.open(&["/a/a.docx", "/a/b.docx", "/a/c.docx"]);
    let mut active = app.tabs().iter().position(|tab| tab.ends_with('*')).unwrap();
    // Twice around forward, then once back, by both pairs of keys
    let (next, back) = (Modifiers::COMMAND, Modifiers::COMMAND | Modifiers::SHIFT);
    let steps = [(next, Key::Tab, 1), (next, Key::PageDown, 1), (next, Key::Tab, 1), (back, Key::Tab, 2)];
    for (modifiers, key, by) in steps.into_iter().chain([(next, Key::PageUp, 2), (next, Key::PageUp, 2)]) {
        app.press(modifiers, key);
        active = (active + by) % 3;
        assert!(app.tabs()[active].ends_with('*'), "{key:?} {:?}", app.tabs());
    }
    // The active one closes, one by one
    app.press(Modifiers::COMMAND, Key::W);
    assert_eq!(app.tabs().len(), 2);
    app.press(Modifiers::COMMAND, Key::W);
    app.press(Modifiers::COMMAND, Key::W);
    assert_eq!((app.tabs(), app.ran()), (Vec::new(), Vec::new()));
}

#[test]
fn a_drop_of_65_files_keeps_64() {
    let mut app = App::new();
    app.post(CommandRequest::of::<Ready>(()));
    // The folders are never read, so that all of them stay on their way
    let paths: Vec<PathBuf> = (0..65).map(|i| PathBuf::from(format!("/a/{i}.docx"))).collect();
    app.drop_files(paths);
    app.wait("every file was looked at", |app| app.platform.files.calls().len() >= 64);
    // A 65th would have come by now
    app.window.run_steps(5);
    assert_eq!(app.platform.files.calls().len(), 64);
}

#[test]
fn a_drop_opens_documents_with_a_whole_path_and_waits_for_the_engine() {
    let mut app = App::new();
    add(&app.platform, "/a/first.docx");
    add(&app.platform, "/b/second.pptx");
    // Two drops before the engine can open anything; a program and a path without its folder are left out
    app.drop_files(vec!["/a/first.docx".into(), "/a/tool.exe".into(), "first.docx".into()]);
    app.drop_files(vec!["/b/second.pptx".into()]);
    app.window.run_steps(3);
    assert!(app.read().slice::<OpenState>().unwrap().opening.is_empty() && app.platform.files.calls().is_empty());
    app.post(CommandRequest::of::<Ready>(()));
    app.wait("both open", |app| app.tabs().len() == 2);
    // Once each, however many frames were drawn
    let mut opened = app.engine.opened();
    opened.sort_unstable();
    assert_eq!(opened, ["first.docx", "second.pptx"]);
    // A text dragged over the window is no file
    app.drop_files(Vec::new());
    assert_eq!(app.tabs().len(), 2);
}

/// The entries of a bar: menus by name, then label and key of each entry; a line is empty.
fn texts(menu: &MenuModel) -> Vec<(String, Vec<String>)> {
    // Label and key as they stand in the bar
    let text = |item: &MenuItem| match item {
        MenuItem::Command { label, accelerator: Some(keys), .. } => format!("{label} [{keys}]"),
        MenuItem::Command { label, .. } => label.clone(),
        MenuItem::Separator => String::new(),
    };
    menu.menus.iter().map(|menu| (menu.label.clone(), menu.items.iter().map(text).collect())).collect()
}

#[test]
fn the_menu_bar_is_the_one_of_src_on_every_system() {
    // `main/menu.ts`, and for its roles `electron_api_menu_roles.cc` of Electron
    let edit = |redo: &str| {
        let list = ["Undo [CmdOrCtrl+Z]", redo, "", "Cut [CmdOrCtrl+X]", "Copy [CmdOrCtrl+C]", "Paste [CmdOrCtrl+V]"];
        list.map(str::to_owned).to_vec()
    };
    let shift_z = "Redo [Shift+CmdOrCtrl+Z]";
    for (os, close, redo, full_screen) in [
        (OperatingSystem::Windows, "Exit", "Redo [Ctrl+Y]", "Toggle Full Screen [F11]"),
        (OperatingSystem::Nix, "Quit [CmdOrCtrl+Q]", shift_z, "Toggle Full Screen [F11]"),
        (OperatingSystem::Mac, "Close Window [Shift+CmdOrCtrl+W]", shift_z, "Toggle Full Screen [Control+Command+F]"),
    ] {
        // The entries that differ
        let app = App::with(os, |platform| platform);
        let mut edit = edit(redo);
        let rest: &[&str] = if os == OperatingSystem::Mac { &["Delete"] } else { &["Delete", ""] };
        edit.extend(rest.iter().chain(&["Select All [CmdOrCtrl+A]"]).map(|text| (*text).to_owned()));
        // Installed once, not in every frame
        let installed = app.platform.menu.installed();
        assert_eq!(installed.len(), 1);
        let expected = [
            ("File", vec!["Open… [CmdOrCtrl+O]".to_owned(), String::new(), close.to_owned()]),
            ("Edit", edit),
            ("View", vec![full_screen.to_owned()]),
            ("Window", vec!["Minimize [CmdOrCtrl+M]".to_owned(), "Zoom".to_owned()]),
        ];
        assert_eq!(texts(&installed[0]), expected.map(|(menu, items)| (menu.to_owned(), items)), "{os:?}");
    }
}

#[test]
fn a_click_in_the_menu_does_what_the_entry_says() {
    let mut app = App::new();
    app.click_menu("open");
    assert_eq!(app.ran(), [Command::Open]);
    // Without a field it is the document that is copied
    app.click_menu("edit.copy");
    assert_eq!(app.ran(), [Command::Copy]);
    assert_eq!(app.click_menu("window.close"), [ViewportCommand::Close]);
    assert_eq!(app.click_menu("window.minimize"), [ViewportCommand::Minimized(true)]);
    assert_eq!(app.click_menu("fullscreen"), [ViewportCommand::Fullscreen(true)]);
    // Does nothing outside macOS, as in Electron
    assert_eq!(app.click_menu("window.zoom"), []);
    assert_eq!(app.click_menu("edit.paste"), [ViewportCommand::RequestPaste]);
    // The menu shows this key, and it works over a dialog too
    app.ask("https://a.example/");
    app.frame_with(&[(Modifiers::COMMAND, Key::M)]);
    assert!(app.told().contains(&ViewportCommand::Minimized(true)), "{:?}", app.told());
    assert_eq!(app.ran(), []);
}

#[test]
fn a_click_wakes_the_sleeping_window() {
    let app = App::new();
    assert!(!app.window.ctx.has_requested_repaint());
    // As Windows does it, outside a frame
    app.platform.menu.click("open");
    assert!(app.window.ctx.has_requested_repaint());
}

#[test]
fn the_edit_menu_works_in_the_field_with_the_focus() {
    let mut app = App::new();
    app.focus_field();
    app.window.event(Event::Text("some text".into()));
    // `egui` keeps a step to undo once typing has paused
    app.window.run_steps(100);
    app.click_menu("edit.selectAll");
    app.click_menu("edit.copy");
    let copied = OutputCommand::CopyText("some text".to_owned());
    assert!(app.window.output().platform_output.commands.contains(&copied));
    // The copy of a field, not that of the document
    assert_eq!((app.ran(), app.text()), (Vec::new(), "some text".to_owned()));
    app.click_menu("edit.cut");
    assert_eq!(app.text(), "");
    app.window.run_steps(100);
    app.click_menu("edit.undo");
    assert_eq!(app.text(), "some text");
    app.click_menu("edit.redo");
    assert_eq!(app.text(), "");
    // Delete takes the letter after the caret
    app.window.event(Event::Text("abc".into()));
    app.press(Modifiers::NONE, Key::Home);
    app.click_menu("edit.delete");
    assert_eq!((app.text(), app.ran()), ("bc".to_owned(), Vec::new()));
}

#[test]
fn f11_toggles_full_screen_and_the_menu_bar_hides_meanwhile() {
    let mut app = App::new();
    let shown = app.platform.menu.installed()[0].clone();
    app.frame_with(&[(Modifiers::NONE, Key::F11)]);
    assert_eq!(app.told(), [ViewportCommand::Fullscreen(true)]);
    // The window is what the system says it is, not what was asked for
    assert_eq!(app.platform.menu.installed().len(), 1);
    app.set_full_screen(true);
    assert_eq!(app.platform.menu.installed()[1..], [MenuModel { menus: Vec::new() }]);
    app.frame_with(&[(Modifiers::NONE, Key::F11)]);
    assert_eq!(app.told(), [ViewportCommand::Fullscreen(false)]);
    // Back again: the whole bar, once
    app.set_full_screen(false);
    app.window.run_steps(3);
    assert_eq!(app.platform.menu.installed()[2..], [shown]);
}

/// A window on Linux, where the system gives it no menu bar.
fn without_a_bar() -> App {
    App::with(OperatingSystem::Nix, |platform| Platform { menu: Arc::new(NoMenu), ..platform })
}

#[test]
fn a_system_without_menu_bars_is_noted_once_and_the_keys_work() {
    let mut app = App::with(OperatingSystem::Windows, |platform| Platform { menu: Arc::new(NoMenu), ..platform });
    // The entry has a key too
    app.press(Modifiers::COMMAND, Key::O);
    assert_eq!(app.ran(), [Command::Open]);
    // Also after full screen, which takes the bar away for a while
    app.set_full_screen(true);
    app.set_full_screen(false);
    let lines = app.platform.log.lines();
    assert_eq!(lines.iter().filter(|(_, line)| line.contains("no menu bar")).count(), 1, "{lines:?}");
}

#[test]
fn a_window_without_a_system_bar_draws_the_same_menus_itself() {
    // What a system with a bar is told, entry by entry
    let native = App::with(OperatingSystem::Nix, |platform| platform);
    assert!(!native.has("menu-bar"));
    let model = native.platform.menu.installed()[0].clone();
    let mut app = without_a_bar();
    assert_eq!(app.by_id("menu-bar").accesskit_node().role(), Role::MenuBar);
    for menu in &model.menus {
        let id = format!("menubar-{}", menu.label.to_lowercase());
        assert_eq!(app.by_id(&id).accesskit_node().label().as_deref(), Some(menu.label.as_str()));
        app.click(&id);
        // Every entry of this menu under its name, one below the other
        let mut below = app.by_id(&id).rect().bottom();
        for item in &menu.items {
            let MenuItem::Command { id, label, .. } = item else { continue };
            let entry = app.by_id(&format!("menu-{id}")).rect();
            assert_eq!(app.by_id(&format!("menu-{id}")).accesskit_node().label().as_deref(), Some(label.as_str()));
            assert!(entry.top() >= below, "{id}: {entry} under {below}");
            below = entry.bottom();
        }
    }
    // Only one is open at a time
    assert!(app.has("menubar-window-menu") && !app.has("menubar-file-menu"));
}

#[test]
fn a_line_and_the_keys_stand_in_the_drawn_menu() {
    let mut app = without_a_bar();
    app.click("menubar-edit");
    // Undo and Redo are one group, Cut starts the next one
    let top = |app: &App, id: &str| app.by_id(id).rect().top();
    let bottom = |app: &App, id: &str| app.by_id(id).rect().bottom();
    assert_eq!(top(&app, "menu-edit.redo"), bottom(&app, "menu-edit.undo"));
    // 1 px of line with 6 px above and below it (`.vd-menu__div`)
    assert_eq!(top(&app, "menu-edit.cut") - bottom(&app, "menu-edit.redo"), 13.0);
    let drawn = app.drawn();
    assert!(drawn.contains("Ctrl+X") && drawn.contains("Shift+Ctrl+Z") && !drawn.contains("CmdOrCtrl"), "{drawn}");
}

#[test]
fn a_click_in_the_drawn_menu_does_what_the_entry_says() {
    let mut app = without_a_bar();
    assert_eq!(app.choose("file", "open"), []);
    assert_eq!(app.ran(), [Command::Open]);
    // The menu is gone after a choice
    assert!(!app.has("menubar-file-menu"));
    assert_eq!(app.choose("view", "fullscreen"), [ViewportCommand::Fullscreen(true)]);
    assert_eq!(app.choose("window", "window.minimize"), [ViewportCommand::Minimized(true)]);
    assert_eq!(app.choose("window", "window.zoom"), []);
    assert_eq!(app.choose("edit", "edit.paste"), [ViewportCommand::RequestPaste]);
    assert_eq!(app.choose("file", "window.close"), [ViewportCommand::Close]);
    // Without a field it is the document that is copied
    app.choose("edit", "edit.copy");
    assert_eq!(app.ran(), [Command::Copy]);
}

#[test]
fn the_drawn_edit_menu_works_in_the_field_that_had_the_focus() {
    let mut app = without_a_bar();
    app.focus_field();
    app.window.event(Event::Text("some text".into()));
    app.window.run_steps(100);
    // Opening a menu takes the focus from the field; a choice gives it back
    app.choose("edit", "edit.selectAll");
    app.choose("edit", "edit.cut");
    assert_eq!((app.text(), app.ran()), (String::new(), Vec::new()));
    app.window.run_steps(100);
    app.choose("edit", "edit.undo");
    assert_eq!(app.text(), "some text");
    // And the user can go on typing in it
    app.press(Modifiers::NONE, Key::End);
    app.window.event(Event::Text("!".into()));
    app.window.run_steps(2);
    assert_eq!(app.text(), "some text!");
}

#[test]
fn the_drawn_bar_leaves_the_screen_its_room_and_hides_in_full_screen() {
    let mut app = without_a_bar();
    let bar = app.by_id("menubar-file").rect();
    assert_eq!(bar.min, pos2(0.0, 0.0));
    let field = |app: &App| app.window.get_by_label(FIELD).rect().top();
    assert!(field(&app) >= bar.bottom());
    // Full screen gives the screen everything
    app.set_full_screen(true);
    app.window.run_steps(2);
    assert!(!app.has("menu-bar") && field(&app) < bar.bottom());
    app.set_full_screen(false);
    app.window.run_steps(2);
    // And back, at the same place
    assert_eq!(app.by_id("menubar-file").rect(), bar);
}

#[test]
fn ctrl_q_quits_as_the_menu_of_linux_says() {
    let mut app = without_a_bar();
    app.frame_with(&[(Modifiers::COMMAND, Key::Q)]);
    assert_eq!(app.told(), [ViewportCommand::Close]);
}

#[test]
fn a_notice_shows_runs_its_action_and_closes() {
    let mut app = App::new();
    let action = json!({ "label": "Again", "command": "test.noted", "params": null });
    app.post(CommandRequest::named("notifications.show", json!({ "message": "It failed", "action": action })));
    // In the corner of the window
    let card = app.by_id("toast").rect();
    assert!(card.right() > 1200.0 && card.bottom() > 700.0, "{card:?}");
    app.by_id("toast-action").click();
    app.window.run_steps(3);
    assert_eq!((app.notices(), app.read().slice::<Notes>().unwrap().0.len()), (0, 1));
    // The cross only closes
    app.post(CommandRequest::named("notifications.show", json!({ "message": "It failed" })));
    app.by_id("toast-close").click();
    app.window.run_steps(3);
    assert_eq!((app.notices(), app.read().slice::<Notes>().unwrap().0.len()), (0, 1));
}

#[test]
fn a_notice_stays_while_the_pointer_is_on_it() {
    let mut app = App::new();
    app.post(CommandRequest::named("notifications.show", json!({ "message": "Saved nothing" })));
    let card = app.by_id("toast").rect().center();
    app.window.hover_at(card);
    app.window.run_steps(3);
    // Longer than any notice stays by itself
    app.platform.clock.advance(Duration::from_secs(60));
    app.window.run_steps(3);
    assert_eq!(app.notices(), 1);
    // It leaves, and the time runs again
    app.window.hover_at(eframe::egui::pos2(5.0, 5.0));
    app.window.run_steps(3);
    app.platform.clock.advance(Duration::from_secs(60));
    app.window.run_steps(3);
    assert_eq!(app.notices(), 0);
}

#[test]
fn the_width_of_the_window_chooses_the_layout() {
    let mut app = App::new();
    // Both sides of both borders
    for (width, expected) in [
        (1200.0, Breakpoint::Desktop),
        (1199.0, Breakpoint::Tablet),
        (768.0, Breakpoint::Tablet),
        (767.0, Breakpoint::Phone),
    ] {
        app.window.set_size(vec2(width, 600.0));
        app.window.run_steps(2);
        // The screen lays itself out by this
        assert_eq!(app.script.lock().unwrap().size, Some(expected), "{width}");
    }
}

#[test]
fn what_a_key_and_a_click_ask_for_names_who_asked() {
    let mut app = App::new();
    // The kernel gives the command the origin of whoever asked
    app.script.lock().unwrap().asks = true;
    app.press(Modifiers::COMMAND, Key::F);
    app.click_menu("open");
    app.window.step();
    assert_eq!(app.read().slice::<Notes>().unwrap().0, [Origin::Shortcut, Origin::Menu]);
}

#[test]
fn a_command_can_take_the_whole_screen_and_give_it_back() {
    let mut app = App::new();
    // The start and the end of a show
    for is_on in [true, false] {
        app.inbox.post(CommandRequest::of::<Wish>(is_on), Origin::Watcher);
        app.window.step();
        assert_eq!(app.told(), [ViewportCommand::Fullscreen(is_on)]);
        // Once
        app.window.step();
        assert_eq!(app.told(), []);
    }
}

#[test]
fn f11_is_for_the_screen_of_slides_and_for_the_window_otherwise() {
    let mut app = App::new();
    app.open(&["/a/deck.pptx"]);
    app.window.run_steps(3);
    app.frame_with(&[(Modifiers::NONE, Key::F11)]);
    // The screen starts the show, which then asks for the window
    assert_eq!((app.ran(), app.told()), (vec![Command::Fullscreen], vec![]));
    // Pages leave it to the window
    let mut app = App::new();
    app.open(&["/a/text.docx"]);
    app.window.run_steps(3);
    app.frame_with(&[(Modifiers::NONE, Key::F11)]);
    assert_eq!((app.ran(), app.told()), (vec![], vec![ViewportCommand::Fullscreen(true)]));
}
