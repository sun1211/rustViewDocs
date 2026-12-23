//! Button (design "Button"): the text button of dialogs and empty states. Port of `$SRC` `components/button.tsx`.

use eframe::egui::{Align2, Response, Sense, StrokeKind, Ui, Vec2, accesskit};

use super::paint::{self, border, corners, fill, font_of, ink};
use super::{Look, TestId};
use crate::style::{VD_BTN, VD_BTN_DISABLED, VD_BTN_HOVER, VD_BTN_IS_PRIMARY, VD_BTN_IS_PRIMARY_HOVER};

/// What a button shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Button<'a> {
    pub label: &'a str,
    /// The one filled button of a view.
    pub primary: bool,
    pub disabled: bool,
}

/// Draws a button; `clicked()` of the response is the click (never true while disabled).
pub fn button(ui: &mut Ui, look: Look, test_id: impl Into<TestId>, props: Button<'_>) -> Response {
    let enabled = ui.is_enabled() && !props.disabled;
    let rule = if props.primary { &VD_BTN_IS_PRIMARY } else { &VD_BTN };
    let label = paint::line(ui, props.label, font_of(&VD_BTN), ink(look, rule));
    // Width from the text, the padding and the border, as an inline box
    let [_, right, _, left] = VD_BTN.padding().unwrap_or_default();
    let edge = border(look, &VD_BTN).width;
    // The height is fixed by the rule
    let height = paint::px(VD_BTN.height());
    let size = Vec2::new(left + label.size().x + right + 2.0 * edge, height);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut response) = ui.allocate_exact_size(size, sense);
    // A click of a screen reader must not act on a disabled button
    response.flags.set(eframe::egui::response::Flags::ENABLED, enabled);
    // Hover changes the fill; the primary button keeps its colour and gets darker
    let hovered = ui.rect_contains_pointer(rect);
    let base = fill(look, rule);
    let body = match (props.primary, hovered) {
        (true, true) => paint::brightened(base, &VD_BTN_IS_PRIMARY_HOVER),
        (false, true) => fill(look, &VD_BTN_HOVER),
        (_, false) => base,
    };
    let mut painter = ui.painter().clone();
    if !enabled {
        painter.set_opacity(paint::opacity(&VD_BTN_DISABLED));
    }
    // The primary border takes the fill colour
    let line =
        if props.primary { paint::color(look, VD_BTN_IS_PRIMARY.border_color()) } else { border(look, &VD_BTN).color };
    let corner = corners(paint::radius(&VD_BTN), height);
    painter.rect(rect, corner, body, eframe::egui::Stroke::new(edge, line), StrokeKind::Inside);
    // The label is centred in the box
    let at = Align2::CENTER_CENTER.align_size_within_rect(label.size(), rect);
    painter.galley(at.min, label, ink(look, rule));
    paint::focus_ring(ui, look, &response, paint::radius(&VD_BTN));
    paint::describe(&response, &test_id.into(), accesskit::Role::Button, props.label, |_| {});
    response
}
