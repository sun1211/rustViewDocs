//! The confirmation dialog (design "ConfirmModal") and the two questions that use it. Port of `$SRC`
//! `components/dialogs.tsx`: `Modal`, `ConfirmModal`, `LinkConfirmModal`, `LargeFileModal`. Escape is the shell's.

use eframe::egui::{Context, Frame, Id, Layout, Margin, Modal, Pos2, Rect, Sense, StrokeKind, Ui, Vec2, accesskit};
use vd_kernel::i18n::{Param, t};
use vd_viewer_model::format::format_bytes;

use super::paint::{self, border, corners, fill, font_of, ink, px};
use super::{Button, Look, TestId, button};
use crate::icons::{self, IconName};
use crate::style::{
    Decl, Rule, VD_MODAL, VD_MODAL_ACTIONS, VD_MODAL_BADGE, VD_MODAL_BADGE_ICON, VD_MODAL_BADGE_IS_DANGER,
    VD_MODAL_BADGE_IS_WARNING, VD_MODAL_DETAIL, VD_MODAL_DETAIL_ICON, VD_MODAL_DETAIL_MODAL_URL, VD_MODAL_DETAIL_SMALL,
    VD_MODAL_FILE, VD_MODAL_H3, VD_MODAL_HEAD, VD_MODAL_HINT, VD_MODAL_P, VD_SCRIM,
};
use crate::theme;

/// What a dialog is about, which sets the badge colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmTone {
    Info,
    Warning,
    Danger,
}

/// Which button takes the focus when the dialog opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmFocus {
    Confirm,
    Cancel,
}

/// What the question is about, shown in a quiet box so it is checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detail {
    Url(String),
    File {
        name: String,
        size: String,
    },
    /// The box is there but says nothing (a large file without a name).
    Empty,
}

/// A confirmation: what will happen, what it concerns, two clearly named buttons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    pub title: String,
    pub icon: IconName,
    pub tone: ConfirmTone,
    pub message: String,
    pub detail: Option<Detail>,
    pub hint: Option<String>,
    pub confirm_label: String,
    pub cancel_label: String,
    pub focus: ConfirmFocus,
    pub test_id: &'static str,
    pub cancel_id: &'static str,
    pub confirm_id: &'static str,
}

/// "Open this link?": the URL in full; Cancel has the focus because opening is the risky choice.
pub fn link_confirm(url: &str) -> Confirm {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Asks before opening a file above the soft size limit; opening is only slow, so it keeps the focus.
pub fn large_file(bytes: u64, file_name: Option<&str>) -> Confirm {
    // Interface only: the body comes with the implementation
    todo!()
}

/// What the open dialog remembers: who had the focus, and whether the safe button has taken it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModalState {
    opened: bool,
    focused: bool,
    previous: Option<Id>,
}

impl ModalState {
    /// Gives the focus back to the control that had it, and forgets the dialog.
    pub fn close(&mut self, ctx: &Context) {
        // Interface only: the body comes with the implementation
        todo!()
    }
}

/// The margin below a part, from its rule.
fn below(rule: &Rule) -> f32 {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Shows the dialog over a scrim. Returns the answer, `true` for the primary button, when one is pressed.
pub fn confirm_dialog(ctx: &Context, look: Look, state: &mut ModalState, confirm: &Confirm) -> Option<bool> {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The round badge and the title.
fn head(ui: &mut Ui, look: Look, confirm: &Confirm, width: f32) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// A block of muted text with its bottom margin.
fn paragraph(ui: &mut Ui, look: Look, value: &str, rule: &Rule, test_id: &'static str, width: f32) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The small consequence line under the box.
fn hint(ui: &mut Ui, look: Look, confirm: &Confirm, width: f32) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The quiet box with what the question is about.
fn detail(ui: &mut Ui, look: Look, confirm: &Confirm, width: f32) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Cancel, then the primary button, at the right; the chosen one gets the focus when the dialog opens.
fn actions(ui: &mut Ui, look: Look, state: &mut ModalState, confirm: &Confirm) -> Option<bool> {
    // Interface only: the body comes with the implementation
    todo!()
}
