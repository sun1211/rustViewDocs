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
    // Interface only: the body comes with the implementation
    todo!()
}
