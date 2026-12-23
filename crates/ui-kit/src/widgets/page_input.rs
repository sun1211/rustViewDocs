//! PageInput (design "PageInput"): previous, editable number, "/ total", next. Invalid input shakes and resets.
//! Port of `$SRC` `components/page-input.tsx`.

use eframe::egui::{
    Align, Frame, Id, Key, Modifiers, Rect, Response, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2,
    accesskit,
};
use vd_kernel::i18n::{Param, t};

use super::paint::{self, border, corners, fill, font_of, ink, px};
use super::{IconButton, Look, TestId, icon_button};
use crate::icons::IconName;
use crate::style::{VD_PAGEINPUT, VD_PAGEINPUT_IS_INVALID, VD_PAGER, VD_PAGER_TOTAL};
use crate::theme::{SHAKE_MS, SHAKE_PX};

/// What the box counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Noun {
    Page,
    Slide,
    Cell,
}

impl Noun {
    /// The `$SRC` word used in message keys.
    pub const fn word(self) -> &'static str {
        // Interface only: the body comes with the implementation
        todo!()
    }
}

/// An arrow of the pager.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagerStep {
    Previous,
    Next,
}

/// What the box holds between frames.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageInputState {
    /// The typed text.
    text: String,
    /// The number the text was last taken from.
    shown: Option<u64>,
    /// When the last rejected number was entered, in `egui` time.
    rejected_at: Option<f64>,
}

impl PageInputState {
    pub fn text(&self) -> &str {
        // Interface only: the body comes with the implementation
        todo!()
    }
}

/// The length of the shake in seconds.
fn shake_seconds() -> f64 {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The horizontal offset of a rejected box: 0, to the left at a quarter, to the right at three quarters, 0.
pub fn shake_offset(elapsed: f64, reduced_motion: bool) -> f32 {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Whether the box is still in its invalid state, and its offset; asks for the frames of the animation.
pub(super) fn rejection(ui: &Ui, look: Look, rejected_at: &mut Option<f64>) -> (bool, f32) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Takes the Enter of this frame, if any, so that nothing else acts on it.
pub(super) fn take_enter(ui: &Ui) -> bool {
    // Interface only: the body comes with the implementation
    todo!()
}

/// A one-line text box of a style entry, at `rect`. The text is edited in place.
pub(super) struct Field<'a> {
    pub look: Look,
    pub test_id: TestId,
    pub name: &'a str,
    pub placeholder: &'a str,
    pub style: paint::Type,
    pub align: Align,
    pub padding: f32,
    pub radius: f32,
    pub fill: eframe::egui::Color32,
    pub ink: eframe::egui::Color32,
    pub stroke: Stroke,
    pub invalid: bool,
}

impl Field<'_> {
    /// Draws the box and the editor inside it.
    pub(super) fn show(self, ui: &mut Ui, rect: Rect, id: Id, text: &mut String) -> Response {
        // Interface only: the body comes with the implementation
        todo!()
    }
}

/// The page or slide box of the top bar. `submit` gets the typed text on Enter and says whether it was a valid number.
/// Returns the arrow pressed.
pub fn page_input(
    ui: &mut Ui,
    look: Look,
    state: &mut PageInputState,
    (value, total): (u64, u64),
    noun: Noun,
    submit: &mut dyn FnMut(&str) -> bool,
) -> Option<PagerStep> {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The number box.
fn page_box(
    ui: &mut Ui,
    look: Look,
    state: &mut PageInputState,
    value: u64,
    noun: Noun,
    submit: &mut dyn FnMut(&str) -> bool,
) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// "/ 24"
fn total_label(ui: &mut Ui, look: Look, total: u64) {
    // Interface only: the body comes with the implementation
    todo!()
}
