//! The frame loop (ARCHITECTURE §9.6): wake up on input, a message, a due timer or a repaint request; run the commands,
//! draw one state, run what the screen asked for, and sleep. An idle app draws no frame.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use eframe::egui::{Context, Frame, Theme, Ui};
use serde_json::json;
use vd_contracts::{EngineStatus, Origin, ViewSettings};
use vd_kernel::{CommandRequest, Kernel, ReadView};
use vd_platform::Clock;
use vd_ui_kit::Intents;
use vd_ui_kit::repaint::{Reason, repaint};
use vd_ui_kit::theme::{AppTheme, ColorToken, resolve_theme};
use vd_ui_kit::widgets::{Look, give_focus_back, prepare_context};

/// Everything in the window. It draws `view` and puts what the user asked for in `out`; it changes no state (I7).
pub trait Root {
    fn render_root(&mut self, ui: &mut Ui, look: Look, view: &ReadView, out: &mut Intents);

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
    /// The clock of the kernel, which its timers count by.
    pub clock: Arc<dyn Clock>,
    pub root: R,
    /// Runs once the engine is ready: the files of this launch and of later ones (§9.1 step 9). Whoever sends wakes
    /// the app.
    pub when_ready: Receiver<CommandRequest>,
}

/// The app as `eframe` runs it.
pub struct Shell<R> {
    parts: ShellParts<R>,
    /// Told to the features when it changes.
    is_hidden: bool,
}

impl<R: Root> Shell<R> {
    /// `ctx` is the context of the window, before its first frame.
    #[must_use]
    pub fn new(ctx: &Context, parts: ShellParts<R>) -> Self {
        prepare_context(ctx);
        Self { parts, is_hidden: false }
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

    /// Everything that waits: messages, due timers and what they cause.
    fn run_commands(&mut self, ctx: &Context) {
        // A failed command has changed nothing, and the kernel has logged it
        self.parts.kernel.pump();
        let is_ready = self.read().slice::<EngineStatus>() == Some(&EngineStatus::Ready);
        // Files that were asked for before the engine could open them, one by one
        while is_ready && let Ok(request) = self.parts.when_ready.try_recv() {
            self.dispatch(request, Origin::Launch);
            repaint(ctx, Reason::Changed);
        }
    }

    /// Sleeps until the next timer, when nothing else wakes the app.
    fn sleep(&self, ctx: &Context) {
        let Some(due) = self.parts.kernel.next_timer() else { return };
        // Asked for again in every frame: a frame forgets the time that was asked for before it
        ctx.request_repaint_after(due.saturating_sub(self.parts.clock.monotonic()));
    }

    /// The theme the user chose, else that of the system.
    fn look(&self, ctx: &Context) -> Look {
        let preference = self.read().slice::<ViewSettings>().and_then(|settings| settings.app_theme);
        let theme = resolve_theme(preference, ctx.system_theme() == Some(Theme::Dark));
        Look { theme, reduced_motion: false }
    }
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
    /// Before every frame, and also while the window is hidden and draws none.
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.tell_hidden(ctx);
        self.run_commands(ctx);
        self.sleep(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        // One state for the whole frame
        let (view, look) = (self.read(), self.look(ui.ctx()));
        ui.ctx().set_theme(theme_of(look));
        let mut out = Intents::new();
        // The canvas behind every screen
        let canvas = Frame::new().fill(ColorToken::Canvas.color32(look.theme));
        canvas.show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            self.parts.root.render_root(ui, look, &view, &mut out);
        });
        give_focus_back(ui.ctx());
        self.parts.root.after_frame(&mut out);
        if out.is_empty() {
            return;
        }
        // The drawn state is old now
        for request in out {
            self.dispatch(request, Origin::Ui);
        }
        repaint(ui.ctx(), Reason::Changed);
    }
}
