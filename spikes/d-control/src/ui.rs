//! The fake UI: the parts of the viewer that `[F-DESK-01]`, `[F-DESK-02]` and `[F-DESK-24]` look at, with the `$SRC` test ids.

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, Key, Modifiers, Sense, vec2};

/// The fake document length; `$SRC` 02-word jumps to page 5 of an 8-page report.
const PAGES: u32 = 8;
/// `$SRC`: a wrong page number flags the field for 150 ms.
const SHAKE: Duration = Duration::from_millis(150);
/// A colour nothing else paints, so a pixel read can be checked against it.
pub const SWATCH: Color32 = Color32::from_rgb(210, 40, 120);

#[derive(Default)]
pub struct FakeViewer {
    /// The open files; empty shows the home screen.
    pub files: Vec<String>,
    page: u32,
    goto: Option<String>,
    goto_focus: bool,
    shake_until: Option<Instant>,
}

/// Gives the widget or scope behind `id` its `$SRC` test id.
fn test_id(ui: &egui::Ui, id: egui::Id, name: &str) {
    ui.ctx().accesskit_node_builder(id, |node| node.set_author_id(name));
}

/// A named group: its labels are what `textContent` is in `$SRC`.
fn group<R>(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        test_id(ui, ui.unique_id(), name);
        add(ui)
    })
    .inner
}

impl FakeViewer {
    /// Opens a file: the fake shows its first page.
    pub fn open(&mut self, path: &str) {
        self.files.push(path.to_owned());
        self.page = 1;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        // Files dropped by the OS (or by the control channel) open like picked ones
        let dropped: Vec<_> =
            ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().display().to_string()).collect());
        for path in dropped {
            self.open(&path);
        }
        group(ui, "app", |ui| {
            if self.files.is_empty() {
                self.render_home(ui);
            } else {
                self.render_document(ui);
            }
        });
    }

    fn render_home(&mut self, ui: &mut egui::Ui) {
        group(ui, "empty-state", |ui| {
            ui.label("ViewDocs");
            // Only a drag that carries files highlights the zone
            let over = ui.input(|i| !i.raw.hovered_files.is_empty());
            group(ui, "drop-zone", |ui| {
                ui.label(if over { "Release to open" } else { "Drop a file to view it" });
            });
            group(ui, "formats", |ui| {
                ui.label("Word Excel PowerPoint");
            });
            let open = ui.button("Open file");
            test_id(ui, open.id, "open-file-button");
            let (rect, swatch) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
            ui.painter().rect_filled(rect, 0.0, SWATCH);
            swatch.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "swatch"));
            test_id(ui, swatch.id, "swatch");
        });
    }

    fn render_document(&mut self, ui: &mut egui::Ui) {
        for file in &self.files {
            let chip = ui.button(file.as_str());
            test_id(ui, chip.id, "file-chip");
        }
        let mut shown = self.page.to_string();
        let pager = ui.add(egui::TextEdit::singleline(&mut shown).desired_width(40.0));
        test_id(ui, pager.id, "pager-input");
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::G)) {
            self.goto = Some(String::new());
            self.goto_focus = true;
        }
        self.render_goto(ui);
    }

    fn render_goto(&mut self, ui: &mut egui::Ui) {
        let Some(mut text) = self.goto.take() else { return };
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            return;
        }
        let keep = group(ui, "goto-popover", |ui| {
            let input = ui.add(egui::TextEdit::singleline(&mut text).hint_text("Page number"));
            test_id(ui, input.id, "goto-input");
            ui.ctx().accesskit_node_builder(input.id, |node| node.set_placeholder("Page number"));
            if std::mem::take(&mut self.goto_focus) {
                input.request_focus();
            }
            if !(input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
                return true;
            }
            // A page that exists closes the popover; anything else clears the field, flags it and stays
            match text.parse::<u32>() {
                Ok(page) if (1..=PAGES).contains(&page) => {
                    self.page = page;
                    false
                }
                _ => {
                    text.clear();
                    self.shake_until = Some(Instant::now() + SHAKE);
                    input.request_focus();
                    true
                }
            }
        });
        // The flag ends by a deadline repaint, never by polling
        if let Some(until) = self.shake_until {
            match until.checked_duration_since(Instant::now()) {
                Some(left) => ui.ctx().request_repaint_after(left),
                None => self.shake_until = None,
            }
        }
        if keep {
            self.goto = Some(text);
        }
    }
}
