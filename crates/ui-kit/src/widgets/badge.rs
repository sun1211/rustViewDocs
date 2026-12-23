//! "View only" badge and file chip (port of `$SRC` `components/view-only-badge.tsx`).

use eframe::egui::accesskit::Role;
use eframe::egui::{Rect, Response, Sense, Ui, vec2};
use vd_contracts::DocumentKind;
use vd_kernel::i18n::t;

use super::button::{render_tooltip, tooltip_is_due};
use super::css::Css;
use super::draw::{control, in_row, layout_line, layout_text, note, paint_box, paint_focus_ring, paint_text};
use super::{Look, TestId};
use crate::icons::{IconName, kind_icon, paint};
use crate::style::{VD_BADGE, VD_FILE, VD_FILE_HOVER, VD_ICON};
use crate::theme::UI_SMALL;

/// The eye in the badge is as high as its text (`$SRC` passes 12).
const EYE: f32 = UI_SMALL.size;

/// How wide the badge is.
fn badge_width(ui: &Ui, look: Look) -> f32 {
    let css = Css::new(&[&VD_BADGE]);
    let text = layout_line(ui, &css, look, &t("ui.view-only", &[]));
    EYE + css.gap() + text.size().x + css.inset().sum().x
}

/// A grey pill with an eye; the tooltip says that the app cannot edit or save.
pub fn render_view_only_badge(ui: &mut Ui, look: Look) -> Response {
    let size = vec2(badge_width(ui, look), Css::new(&[&VD_BADGE]).height());
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    render_badge_at(ui, look, rect)
}

fn render_badge_at(ui: &Ui, look: Look, rect: Rect) -> Response {
    let css = Css::new(&[&VD_BADGE]);
    let label = t("ui.view-only", &[]);
    paint_box(ui.painter(), rect, &css, look);
    // The eye at the left end, the words at the right one
    let row = rect - css.inset();
    paint(ui.painter(), in_row(row, row.left(), vec2(EYE, EYE)), EYE, css.ink(look), IconName::Eye);
    let text = layout_line(ui, &css, look, &label);
    let size = text.size();
    paint_text(ui.painter(), in_row(row, row.right() - size.x, size).min, text);
    let response = note(ui, rect, &TestId::from("view-only-badge"), Role::Label, &label);
    // The words are short, so the tooltip says what they mean
    if tooltip_is_due(ui, &response) {
        render_tooltip(look, &response, &t("ui.view-only-hint", &[]), None);
    }
    response
}

/// The open document in the top bar.
#[derive(Debug, Clone)]
pub struct FileChip {
    pub kind: DocumentKind,
    pub name: String,
    /// Phone layouts leave the badge out.
    pub compact: bool,
}

/// The width the badge takes in the chip, with its gap.
fn badge_room(ui: &Ui, look: Look, chip: &FileChip, css: &Css) -> f32 {
    if chip.compact { 0.0 } else { badge_width(ui, look) + css.gap() }
}

/// Format icon, file name and badge, at most `width` wide; a click opens the document properties.
pub fn render_file_chip(ui: &mut Ui, look: Look, chip: &FileChip, width: f32) -> Response {
    let resting = Css::new(&[&VD_FILE]);
    let icon = Css::new(&[&VD_ICON]);
    // The name gets what the other parts leave
    let fixed = resting.inset().sum().x + icon.width() + resting.gap() + badge_room(ui, look, chip, &resting);
    let name = layout_text(ui, &resting, look, &chip.name, (width - fixed).max(0.0), Some(1));
    let cut = name.elided;
    let size = vec2(fixed + name.size().x, resting.height());
    // As narrow as its content allows
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let response = control(ui, rect, &TestId::from("file-chip"), Role::Button, &chip.name, true);
    let css = resting.when(response.hovered(), &VD_FILE_HOVER);
    paint_box(ui.painter(), rect, &css, look);
    let row = rect - css.inset();
    paint(ui.painter(), in_row(row, row.left(), icon.size()), icon.width(), css.ink(look), kind_icon(chip.kind));
    let size = name.size();
    paint_text(ui.painter(), in_row(row, row.left() + icon.width() + css.gap(), size).min, name);
    paint_focus_ring(ui, &response, &css, look);
    if !chip.compact {
        render_chip_badge(ui, look, row);
    }
    // A name that fits needs no tooltip
    if cut && tooltip_is_due(ui, &response) {
        render_tooltip(look, &response, &chip.name, None);
    }
    response
}

/// The badge at the right end of the chip.
fn render_chip_badge(ui: &Ui, look: Look, row: Rect) {
    let size = vec2(badge_width(ui, look), Css::new(&[&VD_BADGE]).height());
    render_badge_at(ui, look, in_row(row, row.right() - size.x, size));
}
