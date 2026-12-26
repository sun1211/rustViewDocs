//! What the channel does to a frame: input before it, and what it left behind after it.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Event, FullOutput, HoveredFile, OutputCommand, Pos2, RawInput, Rect, Shape, Theme, ViewportCommand,
    ViewportId, accesskit,
};

/// How much input is remembered.
const RECEIVED: usize = 64;

/// Shared by the frame, the app's loop and the server thread.
#[derive(Default)]
pub(crate) struct State {
    /// For the next frame.
    pub events: Vec<Event>,
    pub dropped: Vec<PathBuf>,
    /// Files held over the window: there in every frame, as the system reports them.
    pub hovered: Vec<PathBuf>,
    /// What the system says about light and dark.
    pub system_theme: Option<Theme>,
    /// What the last frame left.
    pub nodes: Vec<(accesskit::NodeId, accesskit::Node)>,
    pub focus: Option<accesskit::NodeId>,
    pub frames: u64,
    pub repaint_delay: Duration,
    pub pixels_per_point: f32,
    /// The size of the window's content, in points.
    pub size: [f32; 2],
    /// The bitmaps that the last frame drew whole.
    pub pictures: Vec<Drawn>,
    pub title: String,
    /// The input that the last frames gave to the app, newest last: proof that it arrived.
    pub received: VecDeque<String>,
    /// When a timer of the app wants the next frame. `None` when nothing is due.
    pub due: Option<Instant>,
    /// How often the real mouse, keyboard or focus did something at the window. What it was is not kept.
    pub real_input: u64,
    /// Files held over the window, as the app sees them.
    pub hovering: usize,
    /// What `egui` itself wanted to put on the clipboard.
    pub copied: Vec<String>,
    /// What the app asked of the window: full screen, or back.
    pub full_screen: Vec<bool>,
    /// The kernel has nothing to do, as of the last turn of the loop.
    pub is_kernel_settled: bool,
}

impl State {
    /// No input waits, and the last frame did not ask for the next one.
    pub fn is_frame_settled(&self) -> bool {
        self.frames > 0 && self.events.is_empty() && self.dropped.is_empty() && !self.repaint_delay.is_zero()
    }
}

#[derive(Default)]
pub(crate) struct Shared {
    state: Mutex<State>,
    /// Signalled after every frame and every turn of the loop.
    pub changed: Condvar,
}

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, State> {
        crate::lock(&self.state)
    }
}

/// What a frame wanted to give to the system.
#[derive(Clone)]
pub struct Recorded(pub(crate) Arc<Shared>);

impl Recorded {
    /// The text `egui` put on the clipboard (a field with a selection), once.
    #[must_use]
    pub fn take_copied(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().copied)
    }

    /// Every wish for full screen (`true`) and back since the start.
    #[must_use]
    pub fn full_screen(&self) -> Vec<bool> {
        self.0.lock().full_screen.clone()
    }

    /// What the system says about light and dark from the next frame on.
    pub fn set_system_theme(&self, theme: Theme) {
        self.0.lock().system_theme = Some(theme);
    }
}

pub(crate) struct Plugin(pub Arc<Shared>);

impl egui::Plugin for Plugin {
    fn debug_name(&self) -> &'static str {
        "vd-control"
    }

    fn input_hook(&mut self, _ctx: &egui::Context, input: &mut RawInput) {
        let mut state = self.0.lock();
        // The real mouse and keyboard belong to whoever uses the computer, not to the test
        // It is counted, because it still causes frames
        state.real_input += input.events.len() as u64;
        input.events = std::mem::take(&mut state.events);
        // The window never has the focus in a test run, and the app must behave as if it had
        input.focused = true;
        input.system_theme = state.system_theme.or(input.system_theme);
        let dropped = std::mem::take(&mut state.dropped);
        input.dropped_files = dropped.into_iter().map(|path| Arc::new(Dropped(path)) as _).collect();
        let hovered = state.hovered.iter();
        input.hovered_files =
            hovered.map(|path| HoveredFile { path: Some(path.clone()), mime: String::new() }).collect();
        // The window as it is now
        if let Some(window) = input.viewports.get_mut(&ViewportId::ROOT) {
            window.focused = Some(true);
            // The app believes that it got what it asked for
            window.fullscreen = state.full_screen.last().copied().or(window.fullscreen);
            // On Linux a window cannot tell its title; there it is the one that the app asked for last
            if let Some(title) = window.title.clone().filter(|title| !title.is_empty()) {
                state.title = title;
            }
        }
        if let Some(rect) = input.screen_rect {
            state.size = rect.size().into();
        }
    }

    fn on_begin_pass(&mut self, ui: &mut egui::Ui) {
        // Read as a widget reads it
        let (events, files) = ui.input(|input| {
            let files = input.raw.dropped_files.iter().map(|file| format!("Dropped {}", file.path().display()));
            (input.events.iter().map(|event| format!("{event:?}")).collect::<Vec<_>>(), files.collect::<Vec<_>>())
        });
        let hovering = ui.input(|input| input.raw.hovered_files.len());
        let mut state = self.0.lock();
        state.hovering = hovering;
        state.received.extend(events.into_iter().chain(files));
        // Only the newest
        let extra = state.received.len().saturating_sub(RECEIVED);
        state.received.drain(..extra);
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut FullOutput) {
        let mut state = self.0.lock();
        for viewport in output.viewport_output.values_mut() {
            viewport.commands.retain(|command| match command {
                // Would take the keyboard from whoever uses the computer
                ViewportCommand::Focus => false,
                // Would take the screen, and change the size that a test has set
                ViewportCommand::Fullscreen(is_on) => {
                    state.full_screen.push(*is_on);
                    false
                }
                // Also goes to the window, whose own answer wins with the next frame
                ViewportCommand::Title(title) => {
                    state.title.clone_from(title);
                    true
                }
                _ => true,
            });
        }
        // The real clipboard stays as it is
        output.platform_output.commands.retain(|command| match command {
            OutputCommand::CopyText(text) => {
                state.copied.push(text.clone());
                false
            }
            _ => true,
        });
        // A pass that is laid out again is never on the screen, and `egui` leaves most of the window out of it. What it asks of
        // the system still counts, so only the rest is passed over
        let last_pass = ctx.options(|options| options.max_passes.get());
        let passes = &output.platform_output;
        if passes.requested_discard() && passes.num_completed_passes < last_pass {
            return;
        }
        // What the frame has shown
        if let Some(update) = &output.platform_output.accesskit_update {
            state.nodes = update.nodes.clone();
            state.focus = Some(update.focus);
        }
        let root = output.viewport_output.get(&ViewportId::ROOT);
        state.repaint_delay = root.map_or(Duration::MAX, |viewport| viewport.repaint_delay);
        // From now on, because it is asked for later
        state.due = Instant::now().checked_add(state.repaint_delay);
        state.pixels_per_point = ctx.pixels_per_point();
        state.pictures.clear();
        output.shapes.iter().for_each(|clipped| find_pictures(ctx, &clipped.shape, &mut state.pictures));
        state.frames += 1;
        drop(state);
        self.0.changed.notify_all();
    }
}

/// A bitmap on the screen: its own size in pixels, and its place in points.
pub(crate) struct Drawn {
    pub size: [usize; 2],
    pub place: Rect,
}

/// Collects the bitmaps of a shape. A part of one, such as the text under a mark, is left out: it lies on the whole.
fn find_pictures(ctx: &egui::Context, shape: &Shape, found: &mut Vec<Drawn>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|shape| find_pictures(ctx, shape, found)),
        Shape::Rect(rect) => {
            let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            let brush = rect.brush.as_ref().filter(|brush| brush.uv == whole);
            // The size of a texture that is gone is not known
            let size = brush.and_then(|brush| Some(ctx.tex_manager().read().meta(brush.fill_texture_id)?.size));
            found.extend(size.map(|size| Drawn { size, place: rect.rect }));
        }
        // Text and lines
        _ => {}
    }
}

/// A file as the system hands it over.
#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        // The app opens files by their path, like the picker does
        Err("not read here".to_owned())
    }
}
