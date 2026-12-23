//! What the widgets share: colours of a style entry, text, boxes, shadows, the focus ring and the AccessKit node.

use std::sync::Arc;

use eframe::egui::{
    Color32, CornerRadius, FontFamily, FontId, Galley, Id, Painter, Rect, Response, Sense, Shadow, Stroke, StrokeKind,
    TextFormat, Ui, WidgetInfo, accesskit, text::LayoutJob,
};

use super::{Look, TestId};
use crate::fonts;
use crate::style::{Decl, Paint, Rule};
use crate::theme::{self, FOCUS_RING_COLOR, FOCUS_RING_OFFSET, FOCUS_RING_WIDTH, ShadowLayer};

/// The colour of a paint; a paint the widget has to decide itself shows nothing.
pub fn color(look: Look, paint: Option<Paint>) -> Color32 {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The fill of a rule.
pub fn fill(look: Look, rule: &Rule) -> Color32 {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The text colour of a rule.
pub fn ink(look: Look, rule: &Rule) -> Color32 {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The 1 px border of a rule: its width and colour.
pub fn border(look: Look, rule: &Rule) -> Stroke {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The `filter: brightness()` of a rule applied to a colour.
pub fn brightened(base: Color32, rule: &Rule) -> Color32 {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The `gap` of a rule.
pub fn gap(rule: &Rule) -> f32 {
    // Interface only: the body comes with the implementation
    todo!()
}

/// A length of a rule in CSS px; a length that is not plain px gives 0.
pub fn px(length: Option<crate::style::Len>) -> f32 {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The corner radius of a rule for a box of this height (a pill radius is half the height).
pub fn corners(radius: f32, height: f32) -> CornerRadius {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The first radius of a rule.
pub fn radius(rule: &Rule) -> f32 {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Size, line height and weight of a text.
#[derive(Debug, Clone, Copy)]
pub struct Type {
    pub size: f32,
    pub line: f32,
    pub weight: u16,
    pub mono: bool,
}

/// The type of a rule's `font`.
pub fn font_of(rule: &Rule) -> Type {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The `egui` font of a type; the 500 family only when the app has installed it.
fn font_id(ui: &Ui, style: Type) -> FontId {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Text as a browser shows it with `white-space: normal`: runs of blanks and line breaks are one space.
pub fn collapsed(text: &str) -> String {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Lays text out. `max_rows` of 1 cuts it with an ellipsis; otherwise it wraps inside `width`.
pub fn text(ui: &Ui, value: &str, style: Type, color: Color32, width: f32, max_rows: usize) -> Arc<Galley> {
    // Interface only: the body comes with the implementation
    todo!()
}

/// One line of its natural width.
pub fn line(ui: &Ui, value: &str, style: Type, color: Color32) -> Arc<Galley> {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The shadow layers of a box, drawn before the box.
pub fn shadow(painter: &Painter, rect: Rect, corner: CornerRadius, layers: &[ShadowLayer]) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// A box of a rule: its shadow, fill and border.
pub fn card(painter: &Painter, look: Look, rect: Rect, rule: &Rule) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The `:focus-visible` ring around a box that has the keyboard focus.
pub fn focus_ring(ui: &Ui, look: Look, response: &Response, corner: f32) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The ring itself.
pub fn ring(ui: &Ui, look: Look, around: Rect, corner: f32) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Writes role, name and test id of a widget into its AccessKit node; `state` adds the rest.
pub fn describe(
    response: &Response,
    test_id: &TestId,
    role: accesskit::Role,
    name: &str,
    state: impl FnOnce(&mut accesskit::Node),
) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// A node for a box that takes no input: a card, a list, a text.
pub fn mark(ui: &Ui, rect: Rect, id: Id, test_id: &TestId, role: accesskit::Role, name: &str) -> Response {
    // Interface only: the body comes with the implementation
    todo!()
}
