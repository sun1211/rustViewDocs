//! The frame loop with a real kernel, a small feature and a clock that the test moves. What `egui` is asked for is what
//! `eframe` sleeps by, so it is checked here; `apps/viewdocs/tests/idle.rs` counts the frames of a real window.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui::{Theme, Ui, ViewportId, ViewportInfo};
use eframe::egui_wgpu::WgpuSetup;
use eframe::wgpu::PowerPreference;
use egui_kittest::Harness;
use serde_json::Value;
use vd_contracts::{AppTheme, EngineStatus, Origin, ViewSettings};
use vd_kernel::{
    Command, CommandError, CommandRequest, Ctx, Feature, Inbox, InstallError, Installer, Kernel, KernelParts, ReadView,
};
use vd_platform::fake::FakePlatform;
use vd_shell::{Root, Shell, ShellParts, waker, window_options};
use vd_test_support::kernel::FakeEngine;
use vd_ui_kit::Intents;
use vd_ui_kit::theme::Breakpoint;
use vd_ui_kit::widgets::Look;
use vd_viewer_model::view_settings::DEFAULT_VIEW_SETTINGS;

/// What ran, in order, with who asked for it.
#[derive(Clone, Default)]
struct Ran(Vec<(String, Origin)>);

/// Stands for all features.
struct Stub;

/// Writes its text into the list.
struct Note;

impl Command for Note {
    const ID: &'static str = "stub.note";
    type Params = String;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, text: String) -> Result<(), CommandError> {
        let origin = ctx.origin();
        ctx.slice_mut::<Ran>()?.0.push((text, origin));
        Ok(())
    }
}

/// Notes "timer" after so many milliseconds.
struct Later;

impl Command for Later {
    const ID: &'static str = "stub.later";
    type Params = u64;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, ms: u64) -> Result<(), CommandError> {
        ctx.schedule("stub", Duration::from_millis(ms), CommandRequest::of::<Note>("timer".into()));
        Ok(())
    }
}

struct Ready;

impl Command for Ready {
    const ID: &'static str = "stub.ready";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        *ctx.slice_mut::<EngineStatus>()? = EngineStatus::Ready;
        Ok(())
    }
}

struct Theming;

impl Command for Theming {
    const ID: &'static str = "stub.theme";
    type Params = Option<AppTheme>;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, theme: Option<AppTheme>) -> Result<(), CommandError> {
        ctx.slice_mut::<ViewSettings>()?.app_theme = theme;
        Ok(())
    }
}

/// The command of the `render` feature that the shell sends by its name.
struct Window;

impl Command for Window {
    const ID: &'static str = "render.window";
    type Params = bool;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, is_visible: bool) -> Result<(), CommandError> {
        let origin = ctx.origin();
        ctx.slice_mut::<Ran>()?.0.push((format!("visible {is_visible}"), origin));
        Ok(())
    }
}

impl Feature for Stub {
    fn id(&self) -> &'static str {
        "stub"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // The slices that the shell reads belong to other features in the app
        installer.slice(Ran::default())?;
        installer.slice(EngineStatus::default())?;
        installer.slice(DEFAULT_VIEW_SETTINGS)?;
        // What the tests send
        installer.command::<Note>()?;
        installer.command::<Later>()?;
        installer.command::<Ready>()?;
        installer.command::<Theming>()?;
        installer.command::<Window>()
    }
}

/// What the screen saw in each frame, and what it asks for in the next one.
#[derive(Default)]
struct Script {
    drawn: Vec<(Vec<String>, Look)>,
    ask: Vec<CommandRequest>,
    ask_after: Vec<CommandRequest>,
}

struct Screen(Arc<Mutex<Script>>);

impl Root for Screen {
    fn render_root(&mut self, _ui: &mut Ui, look: Look, _size: Breakpoint, view: &ReadView, out: &mut Intents) {
        let mut script = self.0.lock().unwrap();
        // What is on the screen is what the state holds
        let texts = view.slice::<Ran>().unwrap().0.iter().map(|(text, _)| text.clone()).collect();
        script.drawn.push((texts, look));
        out.append(&mut script.ask);
    }

    fn after_frame(&mut self, out: &mut Intents) {
        out.append(&mut self.0.lock().unwrap().ask_after);
    }
}

struct App {
    window: Harness<'static, Shell<Screen>>,
    inbox: Inbox,
    platform: FakePlatform,
    script: Arc<Mutex<Script>>,
}

impl App {
    fn new(when_ready: Vec<CommandRequest>) -> Self {
        let (send, waiting) = channel();
        when_ready.into_iter().for_each(|request| send.send((request, Origin::Launch)).unwrap());
        Self::with_launches(waiting)
    }

    fn with_launches(when_ready: Receiver<(CommandRequest, Origin)>) -> Self {
        let (platform, script) = (FakePlatform::default(), Arc::new(Mutex::new(Script::default())));
        let (services, screen) = (platform.platform(), Screen(script.clone()));
        let mut inbox = None;
        // As the composition root does it, with one feature
        // No window: a frame is drawn when the test asks for it
        let window = Harness::builder().with_step_dt(0.02).build_eframe(|cc| {
            let kernel = Kernel::new(KernelParts {
                platform: services.clone(),
                engine: Arc::new(FakeEngine::default()),
                features: vec![Box::new(Stub)],
                wake: waker(&cc.egui_ctx),
            })
            .unwrap();
            inbox = Some(kernel.inbox());
            Shell::new(&cc.egui_ctx, ShellParts { kernel, platform: services, root: screen, when_ready })
        });
        // The first frames settle the layout
        let mut app = Self { window, inbox: inbox.unwrap(), platform, script };
        app.rest();
        app
    }

    /// Draws frames as long as they are asked for right away.
    fn rest(&mut self) {
        // A loop that never ends must fail, not hang
        for _ in 0..20 {
            self.window.step();
            // A timer that waits is rest, a frame right away is not
            if self.sleeps_for() > Duration::ZERO {
                return;
            }
        }
        panic!("the app never rests");
    }

    /// How long `eframe` would sleep now.
    fn sleeps_for(&self) -> Duration {
        self.window.output().viewport_output[&ViewportId::ROOT].repaint_delay
    }

    fn post(&self, request: CommandRequest) {
        self.inbox.post(request, Origin::Watcher);
    }

    fn ran(&self) -> Vec<(String, Origin)> {
        self.window.state().read().slice::<Ran>().unwrap().0.clone()
    }

    fn frames(&self) -> usize {
        self.script.lock().unwrap().drawn.len()
    }

    /// What the last frame showed.
    fn shown(&self) -> (Vec<String>, Look) {
        self.script.lock().unwrap().drawn.last().unwrap().clone()
    }
}

fn note(text: &str) -> CommandRequest {
    CommandRequest::of::<Note>(text.into())
}

#[test]
fn an_app_at_rest_asks_for_no_frame_at_all() {
    let app = App::new(Vec::new());
    assert_eq!(app.sleeps_for(), Duration::MAX);
}

#[test]
fn a_message_from_another_thread_wakes_the_app_and_is_drawn_in_that_frame() {
    let mut app = App::new(Vec::new());
    assert!(!app.window.ctx.has_requested_repaint());
    // As a watcher or a finished job does it
    let inbox = app.inbox.clone();
    std::thread::spawn(move || inbox.post(note("hello"), Origin::Watcher)).join().unwrap();
    assert!(app.window.ctx.has_requested_repaint());
    // Commands run before the drawing, so one frame is enough
    app.window.step();
    assert_eq!(app.shown().0, ["hello"]);
    assert_eq!(app.ran(), [("hello".to_owned(), Origin::Watcher)]);
}

#[test]
fn the_app_sleeps_until_its_timer_is_due_and_no_frame_comes_too_early() {
    let mut app = App::new(Vec::new());
    app.post(CommandRequest::of::<Later>(5000));
    app.window.step();
    app.rest();
    assert_eq!(app.sleeps_for(), Duration::from_secs(5));
    // Half way it goes on sleeping for the rest
    app.platform.clock.advance(Duration::from_secs(3));
    app.window.step();
    assert!(app.ran().is_empty());
    assert_eq!(app.sleeps_for(), Duration::from_secs(2));
    // Now it is due
    app.platform.clock.advance(Duration::from_secs(2));
    app.window.step();
    assert_eq!(app.shown().0, ["timer"]);
    app.rest();
    assert_eq!(app.sleeps_for(), Duration::MAX);
}

#[test]
fn what_the_screen_asks_for_runs_after_the_frame_and_is_drawn_in_the_next_one() {
    let mut app = App::new(Vec::new());
    // What is chosen before that waits
    app.post(CommandRequest::of::<Ready>(()));
    app.window.step();
    app.rest();
    {
        let mut script = app.script.lock().unwrap();
        script.ask = vec![note("click"), CommandRequest::named("no.such", Value::Null), note("second")];
        script.ask_after = vec![note("picked")];
    }
    app.window.step();
    // The frame shows the state it began with
    assert_eq!(app.shown().0, Vec::<String>::new());
    let ui = |text: &str| (text.to_owned(), Origin::Ui);
    // One that is refused does not stop the others
    assert_eq!(app.ran(), [ui("click"), ui("second"), ui("picked")]);
    assert_eq!(app.sleeps_for(), Duration::ZERO);
    let before = app.frames();
    app.rest();
    assert_eq!(app.shown().0, ["click", "second", "picked"]);
    // `egui` answers each request with two frames; after them none comes
    assert_eq!((app.frames() - before, app.sleeps_for()), (2, Duration::MAX));
}

#[test]
fn files_of_the_command_line_wait_until_the_engine_is_ready_and_open_once() {
    let mut app = App::new(vec![note("a.docx"), note("b.docx")]);
    // The engine is still starting; everything else runs
    app.post(note("other"));
    app.window.step();
    assert_eq!(app.ran(), [("other".to_owned(), Origin::Watcher)]);
    app.post(CommandRequest::of::<Ready>(()));
    app.window.step();
    app.rest();
    let expected = [("a.docx".to_owned(), Origin::Launch), ("b.docx".to_owned(), Origin::Launch)];
    assert_eq!(app.ran()[1..], expected);
    // A restarted engine does not open them again
    app.post(CommandRequest::of::<Ready>(()));
    app.window.step();
    app.rest();
    assert_eq!(app.ran().len(), 3);
}

#[test]
fn a_file_chosen_before_the_engine_is_ready_waits_for_it() {
    let mut app = App::new(Vec::new());
    app.script.lock().unwrap().ask_after.push(note("picked.docx"));
    app.window.step();
    app.rest();
    // An engine that has not started could only refuse it
    assert_eq!(app.ran(), []);
    // Now it can be read
    app.post(CommandRequest::of::<Ready>(()));
    app.window.step();
    app.rest();
    assert_eq!(app.ran(), [("picked.docx".to_owned(), Origin::Ui)]);
}

#[test]
fn files_of_a_later_launch_open_in_the_running_app() {
    let (send, waiting) = channel();
    let mut app = App::with_launches(waiting);
    // One comes before the engine is ready, and one long after
    send.send((note("early.docx"), Origin::Launch)).unwrap();
    app.window.step();
    assert_eq!(app.ran(), []);
    app.post(CommandRequest::of::<Ready>(()));
    app.window.step();
    send.send((note("late.docx"), Origin::SecondInstance)).unwrap();
    app.window.step();
    let expected = [("early.docx".to_owned(), Origin::Launch), ("late.docx".to_owned(), Origin::SecondInstance)];
    assert_eq!(app.ran(), expected);
    // What it changed is drawn, and then the app sleeps
    app.rest();
    assert_eq!((app.shown().0.last().map(String::as_str), app.sleeps_for()), (Some("late.docx"), Duration::MAX));
}

#[test]
fn the_features_are_told_once_when_the_window_is_hidden_and_when_it_is_back() {
    let mut app = App::new(Vec::new());
    let mut expected = Vec::new();
    // Both ways of not being seen
    let ways: [fn(&mut ViewportInfo, bool); 2] =
        [|window, on| window.minimized = Some(on), |window, on| window.occluded = Some(on)];
    for set in ways {
        for is_hidden in [true, false] {
            set(app.window.input_mut().viewports.get_mut(&ViewportId::ROOT).unwrap(), is_hidden);
            // Several frames, one message
            app.window.run_steps(3);
            expected.push((format!("visible {}", !is_hidden), Origin::Ui));
            assert_eq!(app.ran(), expected);
        }
    }
}

#[test]
fn the_theme_is_the_chosen_one_and_without_a_choice_that_of_the_system() {
    let mut app = App::new(Vec::new());
    // The system says dark, then the user chooses, then the choice is gone
    app.window.input_mut().system_theme = Some(Theme::Dark);
    for (choice, theme) in [
        (None, AppTheme::Dark),
        (Some(AppTheme::Light), AppTheme::Light),
        (Some(AppTheme::Dark), AppTheme::Dark),
        (None, AppTheme::Dark),
    ] {
        app.post(CommandRequest::of::<Theming>(choice));
        app.window.run_steps(2);
        assert_eq!(app.shown().1.theme, theme, "{choice:?}");
        // The parts that `egui` draws follow
        assert_eq!(app.window.ctx.theme() == Theme::Dark, theme == AppTheme::Dark);
    }
    // The system changes while the app runs
    app.window.input_mut().system_theme = Some(Theme::Light);
    app.window.run_steps(2);
    assert_eq!(app.shown().1.theme, AppTheme::Light);
}

// From `$SRC` viewdocs.css: `@media (prefers-reduced-motion:reduce)` switches every transition off
#[test]
fn animations_go_and_come_with_the_wish_of_the_system() {
    let mut app = App::new(Vec::new());
    let usual = eframe::egui::Style::default().animation_time;
    // The wish changes while the app runs, and back
    for (is_reduced, time) in [(false, usual), (true, 0.0), (false, usual)] {
        app.platform.theme.reduce_motion(is_reduced);
        app.window.run_steps(2);
        // What the screens draw with, and what `egui` fades by itself
        assert_eq!(app.shown().1.reduced_motion, is_reduced);
        let style = app.window.ctx.global_style().animation_time;
        assert!((style - time).abs() < f32::EPSILON, "{style} for {is_reduced}");
    }
}

#[test]
fn the_keys_of_egui_do_not_enlarge_the_window() {
    let app = App::new(Vec::new());
    app.window.ctx.options(|options| {
        assert!(!options.zoom_with_keyboard);
        // Ctrl and one notch of the wheel: `exp(0.0025 * 100)` in `$SRC`, 40 points of travel here
        assert!((options.input_options.scroll_zoom_speed * 40.0 - 0.25).abs() < 1e-6);
    });
}

#[test]
fn the_window_has_the_size_and_the_graphics_settings_of_the_plan() {
    let options = window_options();
    // Title and sizes
    let window = &options.viewport;
    assert_eq!(window.title.as_deref(), Some("ViewDocs"));
    assert_eq!(window.inner_size.map(Into::into), Some([1280.0_f32, 860.0]));
    assert_eq!(window.min_inner_size.map(Into::into), Some([480.0_f32, 360.0]));
    // RS7
    assert!(options.renderer == eframe::Renderer::Wgpu && !options.dithering);
    assert_eq!(options.wgpu_options.surface.desired_maximum_frame_latency, Some(1));
    let WgpuSetup::CreateNew(setup) = &options.wgpu_options.wgpu_setup else { panic!("not a new device") };
    assert_eq!(setup.power_preference, PowerPreference::LowPower);
}
