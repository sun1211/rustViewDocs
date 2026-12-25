//! The frame loop (ARCHITECTURE §9.6): wake up on input, a message, a due timer or a repaint request; run the commands,
//! draw one state, run what the screen asked for, and sleep. An idle app draws no frame.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui::{Context, Frame, Theme, Ui, ViewportCommand};
use serde_json::json;
use vd_contracts::{DocId, DocumentKind, EngineStatus, OpenDocuments, Origin, ViewSettings};
use vd_feature_notifications::{Act, Dismiss, Hold, HoldParams, Notifications};
use vd_kernel::{CommandRequest, Kernel, ReadView};
use vd_platform::Platform;
use vd_ui_kit::Intents;
use vd_ui_kit::repaint::{Reason, repaint};
use vd_ui_kit::theme::{AppTheme, Breakpoint, ColorToken, resolve_theme};
use vd_ui_kit::widgets::{
    Look, NotificationEvent, follow_input, follow_motion, give_focus_back, prepare_context, render_notifications,
};
use vd_viewer_model::keys::Command;
use vd_viewer_model::tabs::step_tab;

use crate::keys::{Field, Pressed, pressed};
use crate::menu::{self, Entry, MenuBar};
use crate::modals;

/// The longest a frame is held back for an answer that is about to come: half a frame of a common screen.
const HOLD: Duration = Duration::from_millis(8);

/// Everything in the window. It draws `view` and puts what the user asked for in `out`; it changes no state (I7).
pub trait Root {
    fn render_root(&mut self, ui: &mut Ui, look: Look, size: Breakpoint, view: &ReadView, out: &mut Intents);

    /// A key or a menu entry with a command that is not one of the window itself.
    fn run(&mut self, _command: Command, _view: &ReadView, _out: &mut Intents) {}

    /// Commands that were chosen on the screen: each is run as if its key had been pressed.
    fn take_commands(&mut self) -> Vec<Command> {
        Vec::new()
    }

    /// Whether answers come so quickly now that a frame should wait for them. To open a file takes several short jobs, one
    /// after the other, and each of them would else wait for a frame that shows nothing new.
    fn is_hurried(&self, _view: &ReadView) -> bool {
        false
    }

    /// Called after the frame is drawn, for what may keep the user waiting (the file picker).
    fn after_frame(&mut self, _out: &mut Intents) {}
}

/// What the kernel calls from any thread when there is something to do.
#[must_use]
pub fn waker(ctx: &Context) -> Arc<dyn Fn() + Send + Sync> {
    let ctx = ctx.clone();
    Arc::new(move || repaint(&ctx, Reason::Message))
}

pub struct ShellParts<R> {
    pub kernel: Kernel,
    /// That of the kernel, whose timers count by its clock.
    pub platform: Platform,
    pub root: R,
    /// Runs once the engine is ready: the files of this launch and of later ones (§9.1 step 9). Whoever sends wakes
    /// the app.
    pub when_ready: Receiver<(CommandRequest, Origin)>,
}

/// The app as `eframe` runs it.
pub struct Shell<R> {
    parts: ShellParts<R>,
    /// Told to the features when it changes.
    is_hidden: bool,
    /// Files that wait for the engine, in the order they came.
    waiting: VecDeque<(CommandRequest, Origin)>,
    bar: MenuBar,
}

impl<R: Root> Shell<R> {
    /// `ctx` is the context of the window, before its first frame.
    #[must_use]
    pub fn new(ctx: &Context, parts: ShellParts<R>) -> Self {
        prepare_context(ctx);
        Self { parts, is_hidden: false, waiting: VecDeque::new(), bar: MenuBar::new() }
    }

    /// The state now.
    #[must_use]
    pub fn read(&self) -> ReadView {
        self.parts.kernel.read()
    }

    /// For a test that drives the app; the screens only read.
    pub fn kernel_mut(&mut self) -> &mut Kernel {
        &mut self.parts.kernel
    }

    /// Nobody can see the window, or can again: pictures are given back after a while (P4-11).
    fn tell_hidden(&mut self, ctx: &Context) {
        // Minimised, or fully behind other windows where the system tells
        let is_hidden = ctx.input(|input| {
            let window = input.viewport();
            window.minimized == Some(true) || window.occluded == Some(true)
        });
        // Once per change, not in every frame
        if is_hidden != self.is_hidden {
            self.is_hidden = is_hidden;
            self.dispatch(CommandRequest::named("render.window", json!(!is_hidden)), Origin::Ui);
        }
    }

    fn dispatch(&mut self, request: CommandRequest, origin: Origin) {
        // The kernel logs how it ended; a refused command has changed nothing
        self.parts.kernel.dispatch(request, origin).ok();
    }

    /// Runs what waits, and what is about to come.
    fn run_commands(&mut self, ctx: &Context) {
        // Counted from here, however many answers come
        let end = Instant::now() + HOLD;
        self.run_waiting(ctx);
        // Each answer can start the next job
        while Instant::now() < end
            && self.parts.root.is_hurried(&self.read())
            && self.parts.kernel.wait(end.saturating_duration_since(Instant::now()))
        {
            self.run_waiting(ctx);
        }
    }

    /// Everything that waits: messages, due timers and what they cause.
    fn run_waiting(&mut self, ctx: &Context) {
        // A failed command has changed nothing, and the kernel has logged it
        let report = self.parts.kernel.pump();
        // The slide show takes the whole screen and gives it back
        report.full_screen.into_iter().for_each(|is_on| ctx.send_viewport_cmd(ViewportCommand::Fullscreen(is_on)));
        let is_ready = self.is_engine_ready();
        self.waiting.extend(self.parts.when_ready.try_iter());
        // Files that were asked for before the engine could open them, one by one
        while is_ready && let Some((request, origin)) = self.waiting.pop_front() {
            self.dispatch(request, origin);
            repaint(ctx, Reason::Changed);
        }
    }

    fn is_engine_ready(&self) -> bool {
        self.read().slice::<EngineStatus>() == Some(&EngineStatus::Ready)
    }

    /// What was chosen on the home screen. A file that is chosen before the engine is ready waits like one of the launch.
    fn take_chosen(&mut self, out: &mut Intents) {
        let mut chosen = Intents::default();
        // The file picker is shown here, so the frame is already drawn
        self.parts.root.after_frame(&mut chosen);
        // An engine that has not started could only refuse the file
        if self.is_engine_ready() {
            out.append(&mut chosen);
        } else {
            self.waiting.extend(chosen.into_iter().map(|request| (request, Origin::Ui)));
        }
    }

    /// Sleeps until the next timer, when nothing else wakes the app.
    fn sleep(&self, ctx: &Context) {
        let Some(due) = self.parts.kernel.next_timer() else { return };
        // Asked for again in every frame: a frame forgets the time that was asked for before it
        ctx.request_repaint_after(due.saturating_sub(self.parts.platform.clock.monotonic()));
    }

    /// Files dropped on the window. `documents` leaves out what is no document, and keeps 64.
    fn take_drops(&mut self, ctx: &Context) {
        // A command takes text; a name that is none cannot be opened
        let to_text = |path: &Path| path.to_str().map(str::to_owned);
        let paths: Vec<String> =
            ctx.input(|input| input.raw.dropped_files.iter().filter_map(|file| to_text(file.path())).collect());
        if paths.is_empty() {
            return;
        }
        self.waiting.push_back((CommandRequest::named("documents.open", json!({ "paths": paths })), Origin::Drop));
        // They open before the next frame, or once the engine is ready
        repaint(ctx, Reason::Changed);
    }

    fn answer_keys(&mut self, ctx: &Context, field: Field, view: &ReadView, out: &mut Intents) {
        // Some keys mean something only in slides
        let documents = view.slice::<OpenDocuments>();
        let active = documents.and_then(|documents| documents.get(documents.active?));
        // In order; each is about the state that was drawn, so a second Escape cannot close what nobody has seen
        for press in pressed(ctx, field, active.map(|document| document.kind), modals::is_open(view)) {
            match press {
                Pressed::Command(command) => self.answer_command(ctx, command, view, out),
                Pressed::Minimize => self.answer_menu(ctx, Entry::Minimize, view, out),
            }
        }
    }

    fn answer_command(&mut self, ctx: &Context, command: Command, view: &ReadView, out: &mut Intents) {
        // What belongs to the window; the rest is for the screen that is showing
        match command {
            Command::CloseTab | Command::NextTab | Command::PreviousTab => out.extend(tab_request(command, view)),
            // Slides fill the screen with their show, which their own screen starts
            Command::Fullscreen if !is_slides(view) => toggle_full_screen(ctx),
            Command::Escape if modals::is_open(view) => out.extend(modals::close_top(view)),
            _ => self.parts.root.run(command, view, out),
        }
    }

    fn answer_menu(&mut self, ctx: &Context, entry: Entry, view: &ReadView, out: &mut Intents) {
        match entry {
            // The same as its key
            Entry::Open => self.parts.root.run(Command::Open, view, out),
            Entry::FullScreen => toggle_full_screen(ctx),
            Entry::Close => ctx.send_viewport_cmd(ViewportCommand::Close),
            Entry::Minimize => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
            // The Edit menu has typed its key already, and Zoom does nothing outside macOS, as in Electron
            _ => {}
        }
    }

    /// Runs what the frame asked for: first the screen, then the keys and the menu.
    fn run_asked(&mut self, ctx: &Context, asked: Asked) {
        // Nothing asked for: no other frame, and the app sleeps
        let Asked { by_screen, by_key, by_menu } = asked;
        if by_screen.is_empty() && by_key.is_empty() && by_menu.is_empty() {
            return;
        }
        // The drawn state is old now
        for (requests, origin) in [(by_screen, Origin::Ui), (by_key, Origin::Shortcut), (by_menu, Origin::Menu)] {
            requests.into_iter().for_each(|request| self.dispatch(request, origin));
        }
        repaint(ctx, Reason::Changed);
    }

    /// The theme the user chose, else that of the system; animations as the system has them now.
    fn look(&self, ctx: &Context) -> Look {
        let preference = self.read().slice::<ViewSettings>().and_then(|settings| settings.app_theme);
        let theme = resolve_theme(preference, ctx.system_theme() == Some(Theme::Dark));
        // A system that cannot tell has them on
        let reduced_motion = self.parts.platform.theme.is_motion_reduced().unwrap_or(false);
        Look { theme, reduced_motion }
    }
}

/// Whether the document in front is a presentation.
fn is_slides(view: &ReadView) -> bool {
    let documents = view.slice::<OpenDocuments>();
    let active = documents.and_then(|documents| documents.get(documents.active?));
    active.is_some_and(|document| document.kind == DocumentKind::Slides)
}

/// Full screen, or back to the window.
pub fn toggle_full_screen(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!menu::is_full_screen(ctx)));
}

/// The colours of what `egui` draws itself: the text cursor and scroll bars.
fn theme_of(look: Look) -> Theme {
    // Its two themes are the two of the app
    match look.theme {
        AppTheme::Light => Theme::Light,
        AppTheme::Dark => Theme::Dark,
    }
}

impl<R: Root> eframe::App for Shell<R> {
    /// Before every frame, and also while the window is hidden and draws none. The input is not read here: that of a hidden
    /// window comes again with the next frame.
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.tell_hidden(ctx);
        self.run_commands(ctx);
        self.sleep(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        follow_input(&ctx);
        self.bar.follow(&ctx, &self.parts.platform);
        let clicked = self.bar.clicked(&ctx);
        // A click of the Edit menu is for the field that is about to be drawn
        clicked.iter().for_each(|entry| menu::edit_as_typed(&ctx, *entry));
        self.take_drops(&ctx);
        // One state for the whole frame
        let (view, look) = (self.read(), self.look(&ctx));
        let field = Field::focused(&ctx);
        ctx.set_theme(theme_of(look));
        follow_motion(&ctx, look);
        let mut asked = Asked::default();
        // The canvas behind every screen
        let canvas = Frame::new().fill(ColorToken::Canvas.color32(look.theme));
        canvas.show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            // The screens get what is left under it
            self.bar.render_bar(ui, look);
            let size = Breakpoint::of(ui.available_width());
            self.parts.root.render_root(ui, look, size, &view, &mut asked.by_screen);
        });
        render_notices(&ctx, look, &view, &mut asked.by_screen);
        give_focus_back(&ctx);
        // The widgets had the keys first
        self.answer_keys(&ctx, field, &view, &mut asked.by_key);
        for command in self.parts.root.take_commands() {
            self.answer_command(&ctx, command, &view, &mut asked.by_screen);
        }
        for entry in clicked {
            self.answer_menu(&ctx, entry, &view, &mut asked.by_menu);
        }
        self.take_chosen(&mut asked.by_screen);
        self.run_asked(&ctx, asked);
    }
}

/// What one frame asked for, by who asked.
#[derive(Default)]
struct Asked {
    by_screen: Intents,
    by_key: Intents,
    by_menu: Intents,
}

/// The cards in the corner of the window, over everything else.
fn render_notices(ctx: &Context, look: Look, view: &ReadView, out: &mut Intents) {
    // A shell without the feature has no cards
    let Some(notices) = view.slice::<Notifications>() else { return };
    let mut events = Vec::new();
    render_notifications(ctx, look, ctx.content_rect(), &notices.items, &mut events);
    out.extend(events.into_iter().map(answer_notice));
}

fn answer_notice(event: NotificationEvent) -> CommandRequest {
    // The feature keeps the cards and their clocks
    match event {
        NotificationEvent::Dismiss(id) => CommandRequest::of::<Dismiss>(id),
        NotificationEvent::Action(id) => CommandRequest::of::<Act>(id),
        NotificationEvent::Held { id, held } => CommandRequest::of::<Hold>(HoldParams { id, held }),
    }
}

/// The command for a key of the tab strip. With no document there is no tab to act on.
fn tab_request(command: Command, view: &ReadView) -> Option<CommandRequest> {
    let documents = view.slice::<OpenDocuments>()?;
    let active = documents.active?;
    // The document that is shown; `documents` decides which one takes over
    if command == Command::CloseTab {
        return Some(CommandRequest::named("documents.close", json!(active)));
    }
    // Next and previous wrap around
    let ids: Vec<String> = documents.list.iter().map(|document| document.id.0.to_string()).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let delta = if command == Command::NextTab { 1 } else { -1 };
    let target = step_tab(&ids, Some(&active.0.to_string()), delta)?.parse().ok()?;
    Some(CommandRequest::named("documents.activate", json!(DocId(target))))
}
