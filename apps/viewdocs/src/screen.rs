//! What fills the window: the active document, or the home screen while none is open.

use eframe::egui::{Ui, ViewportCommand};
use vd_feature_documents::ui::{HomeEvent, Times, answer, home_vm, render_home};
use vd_feature_render::ui::{PageAsk, ShownPages};
use vd_feature_view::ui::{PageSlot, PagedScreenVm, paged_screen_vm, render_paged_screen};
use vd_kernel::ReadView;
use vd_platform::{LogLevel, Platform};
use vd_shell::Root;
use vd_ui_kit::Intents;
use vd_ui_kit::theme::Breakpoint;
use vd_ui_kit::widgets::{EmptyStateEvent, Look};
use vd_viewer_model::keys::Command;

/// Joins the screens of the features.
pub struct Screen {
    platform: Platform,
    smoke_exit: bool,
    pages: ShownPages,
    /// Clicks on the home screen, answered after the frame.
    clicked: Vec<HomeEvent>,
}

impl Screen {
    pub(crate) fn new(platform: Platform, smoke_exit: bool) -> Self {
        Self { platform, smoke_exit, pages: ShownPages::default(), clicked: Vec::new() }
    }

    /// The pages come from `view`, their pixels from `render`; neither knows the other.
    fn render_document(&mut self, ui: &mut Ui, look: Look, view: &ReadView, vm: &PagedScreenVm, out: &mut Intents) {
        let pages = &mut self.pages;
        // Called for each page that is on screen or near it
        let mut page = |ui: &mut Ui, slot: &PageSlot<'_>| {
            let PageSlot { doc, at, noun, css_per_pt, ref pictures } = *slot;
            pages.render_shown_page(ui, look, view, &PageAsk { doc, at, noun, css_per_pt, items: pictures });
        };
        render_paged_screen(ui, look, vm, &mut page, out);
    }

    fn render_home_screen(&mut self, ui: &mut Ui, look: Look, view: &ReadView) {
        let clock = &self.platform.clock;
        // Recent files say "Today" or "Yesterday"
        let times = Times { now: clock.local(), to_local: &|at_ms| clock.local_at(at_ms) };
        render_home(ui, look, &home_vm(view), times, &mut self.clicked);
    }
}

impl Root for Screen {
    fn render_root(&mut self, ui: &mut Ui, look: Look, _size: Breakpoint, view: &ReadView, out: &mut Intents) {
        match paged_screen_vm(view) {
            Some(vm) => self.render_document(ui, look, view, &vm, out),
            None => self.render_home_screen(ui, look, view),
        }
        // Pages that scrolled away are let go
        self.pages.end_frame(ui.ctx().cumulative_frame_nr());
        // Asked for inside a frame, so a frame has really been built
        let close = self.smoke_exit.then_some(ViewportCommand::Close);
        close.into_iter().for_each(|command| ui.ctx().send_viewport_cmd(command));
    }

    fn run(&mut self, command: Command, _view: &ReadView, _out: &mut Intents) {
        // The file picker keeps the frame waiting, so it is answered after it. The other commands come with their screens
        if command == Command::Open {
            self.clicked.push(HomeEvent::Home(EmptyStateEvent::Open));
        }
    }

    fn after_frame(&mut self, out: &mut Intents) {
        for event in std::mem::take(&mut self.clicked) {
            // The kind only: an error can name a file
            if let Err(error) = answer(event, &*self.platform.dialogs, out) {
                self.platform.log.write(LogLevel::Warn, &format!("no file picker: {}", error.kind()));
            }
        }
    }
}
