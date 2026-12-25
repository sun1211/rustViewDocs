//! The thin parts around a document (port of `$SRC` `components/bars.tsx`): status bar, speaker notes, page chip and the
//! strip that tells of a file changed on disk.

use eframe::egui::accesskit::Role;
use eframe::egui::{Margin, ScrollArea, Sense, Ui, vec2};
use vd_kernel::i18n::{Param, t};

use super::button::render_button_as;
use super::css::Css;
use super::draw::{
    control, describe, in_row, layout_line, layout_text, note, paint_box, paint_focus_ring, paint_text, panel,
    render_text,
};
use super::layout::{BarNode, bar, split};
use super::{Button, IconButton, Look, TestId, render_icon_button};
use crate::icons::{IconName, paint};
use crate::style::app::{ICON_INLINE, VD_BANNER, VD_BANNER_BTN, VD_BAR_PHONE};
use crate::style::{
    VD_ICON, VD_ICONBTN, VD_NOTES, VD_NOTES_BODY, VD_NOTES_HEAD, VD_NOTES_HEAD_ICON, VD_PAGEIND, VD_STATUSBAR,
};
use crate::theme::PERCENT;

/// Where the reader is, and how the document is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StatusBar<'a> {
    pub left: &'a str,
    /// Left out where it does not apply
    pub mode: Option<&'a str>,
    /// 1 for the actual size
    pub zoom: Option<f64>,
}

/// "125%"
fn zoom_text(zoom: f64) -> String {
    let percent = (zoom * f64::from(PERCENT)).round() as i64;
    t("ui.status.zoom", &[("zoom", Param::Int(percent))])
}

/// The strip under everything else.
pub fn render_status_bar(ui: &mut Ui, look: Look, status: &StatusBar<'_>) {
    let css = Css::new(&[&VD_STATUSBAR]);
    let node = BarNode { test_id: "status-bar", role: Role::ContentInfo, name: "" };
    bar(ui, &css, look, &node, css.height(), |ui| {
        let left = |ui: &mut Ui| render_status_text(ui, look, "status-left", status.left);
        // What does not apply to the format is left out
        let right = |ui: &mut Ui| {
            let zoom = status.zoom.map(zoom_text);
            let parts = [("status-mode", status.mode), ("status-zoom", zoom.as_deref())];
            for (id, text) in parts.into_iter().filter_map(|(id, text)| Some((id, text?))) {
                render_status_text(ui, look, id, text);
            }
        };
        // The place keeps to the left edge
        split(ui, "right", left, right)
    });
}

/// The place at the left is cut where the room ends. At the right the row is measured by the text, so it is never cut.
fn text_room(ui: &Ui, test_id: &str) -> f32 {
    if test_id == "status-left" { ui.available_width() } else { f32::INFINITY }
}

/// One line, cut where the room ends.
fn render_status_text(ui: &mut Ui, look: Look, test_id: &'static str, text: &str) {
    let css = Css::new(&[&VD_STATUSBAR]);
    let galley = layout_text(ui, &css, look, text, text_room(ui, test_id), Some(1));
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    paint_text(ui.painter(), rect.min, galley);
    // Each text is a node of its own
    note(ui, rect, &TestId::from(test_id), Role::Label, text);
}

/// The speaker notes of a slide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotesPanel<'a> {
    pub open: bool,
    pub text: &'a str,
}

/// The notes, or that there are none.
fn notes_text(text: &str) -> String {
    if text.is_empty() { t("ui.notes.empty", &[]) } else { text.to_owned() }
}

/// The heading, which opens and closes the notes, and the text. True when the heading was clicked.
pub fn render_notes(ui: &mut Ui, look: Look, notes: &NotesPanel<'_>) -> bool {
    let css = Css::new(&[&VD_NOTES]);
    let width = ui.available_width();
    let shown = panel(ui, &css, look, width, |ui| {
        // The line on top is not a part of the heading
        ui.add_space(css.edges()[0].map_or(0.0, |line| line.width));
        let toggled = render_notes_head(ui, look, notes.open);
        // Closed, only the heading is left
        if notes.open {
            render_notes_body(ui, look, &notes_text(notes.text));
        }
        toggled
    });
    // Heading and text are one group
    note(ui, shown.response.rect, &TestId::from("notes-panel"), Role::Group, "");
    shown.inner
}

fn notes_icon(open: bool) -> IconName {
    if open { IconName::Down } else { IconName::Right }
}

fn render_notes_head(ui: &mut Ui, look: Look, open: bool) -> bool {
    let css = Css::new(&[&VD_NOTES_HEAD]);
    let icon = Css::new(&[&VD_ICON, &VD_NOTES_HEAD_ICON]);
    let label = t("ui.notes.label", &[]);
    // The whole row is the target
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), css.height()), Sense::hover());
    let response = control(ui, rect, &TestId::from("notes-toggle"), Role::Button, &label, true);
    describe(ui, response.id, |node| node.set_expanded(open));
    let row = rect - css.inset();
    paint(ui.painter(), in_row(row, row.left(), icon.size()), icon.width(), css.ink(look), notes_icon(open));
    // The heading beside its chevron
    let galley = layout_line(ui, &css, look, &label);
    paint_text(ui.painter(), in_row(row, row.left() + icon.width() + css.gap(), galley.size()).min, galley);
    paint_focus_ring(ui, &response, &css, look);
    response.clicked()
}

/// Long notes scroll in a few lines, so the slide keeps its place.
fn render_notes_body(ui: &mut Ui, look: Look, text: &str) {
    let css = Css::new(&[&VD_NOTES_BODY]);
    let inset = css.inset();
    // The greatest height counts the space around the text too
    let height = css.max_height() - inset.sum().y;
    let area = ScrollArea::vertical().id_salt("notes-body").auto_shrink([false, true]).content_margin(Margin::ZERO);
    // The space above the text does not scroll
    ui.add_space(f32::from(inset.top));
    area.max_height(height).show(ui, |ui| {
        // Wrapped between the side edges
        let width = ui.available_width() - inset.sum().x;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(f32::from(inset.left));
            ui.vertical(|ui| {
                ui.set_width(width);
                render_text(ui, &css, look, text, &TestId::from("notes-body"));
            });
        });
    });
    ui.add_space(f32::from(inset.bottom));
}

/// The floating "3 / 24" of the phone layout.
pub fn render_page_indicator(ui: &mut Ui, look: Look, page: u32, total: u32) {
    let css = Css::new(&[&VD_PAGEIND]);
    let text = format!("{page} / {total}");
    let galley = layout_line(ui, &css, look, &text);
    // A chip as large as its text
    let (rect, _) = ui.allocate_exact_size(galley.size() + css.inset().sum(), Sense::hover());
    // Dark in both themes, over any page
    paint_box(ui.painter(), rect, &css, look);
    paint_text(ui.painter(), (rect - css.inset()).min, galley);
    note(ui, rect, &TestId::from("page-indicator"), Role::Label, &text);
}

/// A message about the open document with one action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Banner<'a> {
    pub text: &'a str,
    pub action: &'a str,
    /// Below 768 px: full width and flat
    pub phone: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerEvent {
    Action,
    Dismiss,
}

/// The strip under the top bar. It never blocks: the document can be read on, and the strip can be put away.
pub fn render_banner(ui: &mut Ui, look: Look, banner: &Banner<'_>) -> Option<BannerEvent> {
    let css = Css::new(&[&VD_BANNER]).when(banner.phone, &VD_BAR_PHONE);
    // As high as its highest part, the closing button
    let height = Css::new(&[&VD_ICONBTN]).height() + css.inset().sum().y;
    let node = BarNode { test_id: "banner", role: Role::Status, name: banner.text };
    let ((action, dismiss), _) = bar(ui, &css, look, &node, height, |ui| {
        let close = IconButton::new("banner-dismiss", IconName::Close, t("ui.dismiss", &[]));
        split(
            ui,
            "close",
            |ui| render_message(ui, look, banner, &css),
            |ui| render_icon_button(ui, look, &close).clicked(),
        )
    });
    // One click at most is of this frame
    let events = [(action, BannerEvent::Action), (dismiss, BannerEvent::Dismiss)];
    events.into_iter().find(|(clicked, _)| *clicked).map(|(_, event)| event)
}

/// Icon, text and the action right after it.
fn render_message(ui: &mut Ui, look: Look, banner: &Banner<'_>, css: &Css) -> bool {
    let (icon, _) = ui.allocate_exact_size(vec2(ICON_INLINE, ICON_INLINE), Sense::hover());
    paint(ui.painter(), icon, ICON_INLINE, css.ink(look), IconName::Info);
    let button = Button {
        test_id: TestId::from("banner-action"),
        label: banner.action.to_owned(),
        primary: false,
        enabled: true,
    };
    // The text gives way to the button
    // One line, cut with "…"
    let text = |ui: &mut Ui, width: f32| {
        let galley = layout_text(ui, css, look, banner.text, width, Some(1));
        let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
        paint_text(ui.painter(), rect.min, galley);
    };
    // Lower than a usual button
    let height = Css::new(&[&VD_BANNER_BTN]).height();
    let action = |ui: &mut Ui| render_button_as(ui, look, &button, None, height).clicked();
    super::layout::give_way(ui, "action", f32::INFINITY, text, action).1
}
