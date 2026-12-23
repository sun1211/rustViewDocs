//! The notification stack and its cards (design "Toast", "NotificationStack"). Port of `$SRC`
//! `components/notifications.tsx` and `bars.tsx` `Toast`. The countdown of a card belongs to the notifications
//! feature (`vd-feature-notifications`); the stack tells it when the pointer or the focus holds a card.

use std::collections::BTreeSet;

use eframe::egui::{Align2, Area, Context, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, accesskit};
use vd_kernel::i18n::{Param, t};
use vd_viewer_model::notifications::{NotificationItem, NotificationLevel, Politeness, get_notification_politeness};

use super::paint::{self, border, corners, fill, font_of, ink, px};
use super::{Look, TestId, tooltip};
use crate::icons::{self, IconName};
use crate::style::{
    Decl, Len, Rule, VD_TOAST, VD_TOAST_ACTION, VD_TOAST_ACTION_HOVER, VD_TOAST_CLOSE, VD_TOAST_CLOSE_HOVER,
    VD_TOAST_CLOSE_ICON, VD_TOAST_COUNT, VD_TOAST_ICON, VD_TOAST_ICON_ICON, VD_TOAST_IS_ERROR, VD_TOAST_IS_SUCCESS,
    VD_TOAST_IS_WARNING, VD_TOAST_MESSAGE, VD_TOAST_TITLE, VD_TOAST_TITLE_THEN_TOAST_MESSAGE, VD_TOASTZONE,
};

/// What one card shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Toast<'a> {
    pub level: NotificationLevel,
    pub title: Option<&'a str>,
    pub message: &'a str,
    /// Identical notifications the card stands for; shown from 2.
    pub count: u32,
    /// The text of the one action button.
    pub action: Option<&'a str>,
    pub dismissable: bool,
}

/// A button of a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastClick {
    Action,
    Dismiss,
}

/// What the stack asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationEvent {
    Dismiss(String),
    Action(String),
    /// The pointer or the focus came to the card (`held`) or left it: its countdown waits or goes on.
    Held {
        id: String,
        held: bool,
    },
}

/// The cards held at the last frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StackState {
    held: BTreeSet<String>,
}

/// The rule of a level, when the level changes the colours.
fn level_rule(level: NotificationLevel) -> Option<&'static Rule> {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The `--tone` and `--tone-ink` of a level: the level's own, else those of `.vd-toast`.
fn tones(look: Look, level: NotificationLevel) -> (eframe::egui::Color32, eframe::egui::Color32) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The icon of a level.
const fn level_icon(level: NotificationLevel) -> IconName {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The word of a level, as its `$SRC` class.
const fn level_word(level: NotificationLevel) -> &'static str {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Draws one card, `width` wide. Returns the button clicked, the card's rectangle and whether it has the focus.
pub fn toast(ui: &mut Ui, look: Look, id: Id, width: f32, card: Toast<'_>) -> (Option<ToastClick>, Rect, bool) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The cross at the top right.
fn close_button(ui: &mut Ui, look: Look, id: Id, rect: Rect) -> eframe::egui::Response {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The pill button of the one action.
fn action_button(
    ui: &mut Ui,
    look: Look,
    id: Id,
    rect: Rect,
    label: std::sync::Arc<eframe::egui::Galley>,
    name: &str,
) -> eframe::egui::Response {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The width of the stack in a window: 380 px, but never more than the window less its margins.
fn zone_width(window: f32) -> f32 {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The stack in the bottom-right corner above the status bar; nothing is drawn while there is nothing to say.
pub fn notification_stack(
    ctx: &Context,
    look: Look,
    state: &mut StackState,
    items: &[NotificationItem],
) -> Vec<NotificationEvent> {
    // Interface only: the body comes with the implementation
    todo!()
}

/// One card of the stack with its live region and its hold.
fn card_of(
    ui: &mut Ui,
    look: Look,
    state: &mut StackState,
    item: &NotificationItem,
    width: f32,
    events: &mut Vec<NotificationEvent>,
) {
    // Interface only: the body comes with the implementation
    todo!()
}
