//! IconButton and its tooltip (design "IconButton"): the only toolbar control. Port of `$SRC`
//! `components/icon-button.tsx` and of the `.vd-tip` rules.

use eframe::egui::{Align2, Area, Id, Order, Rect, Response, Sense, Ui, Vec2, accesskit};

use super::paint::{self, corners, fill, ink, px};
use super::{Look, TestId};
use crate::icons::{self, IconName};
use crate::style::{
    Decl, Len, VD_ICONBTN, VD_ICONBTN_ACTIVE, VD_ICONBTN_DISABLED, VD_ICONBTN_HOVER, VD_ICONBTN_IS_ACTIVE, VD_TIP,
    VD_TIP_KBD, VD_TIPWRAP_HOVER_TIP,
};
use crate::theme;

/// What an icon button shows. `label` is the accessible name and the tooltip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconButton<'a> {
    pub icon: IconName,
    pub label: &'a str,
    pub shortcut: Option<&'a str>,
    /// Toggle tools only: pressed or not.
    pub active: Option<bool>,
    pub disabled: bool,
    /// A button that opens a menu: whether the menu is open.
    pub menu_open: Option<bool>,
}

impl<'a> IconButton<'a> {
    /// A plain action.
    pub const fn new(icon: IconName, label: &'a str) -> Self {
        // Interface only: the body comes with the implementation
        todo!()
    }
}

/// Draws an icon button with its tooltip.
pub fn icon_button(ui: &mut Ui, look: Look, test_id: impl Into<TestId>, props: IconButton<'_>) -> Response {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The delay and the fade of the tooltip, in seconds.
fn tip_timing() -> (f64, f64) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Shows `name` (and the shortcut) under a widget once the pointer or the focus has stayed on it for 500 ms.
pub fn tooltip(ui: &Ui, look: Look, response: &Response, name: &str, shortcut: Option<&str>) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The dark bubble centred below the anchor.
fn render_tip(ui: &Ui, look: Look, id: Id, anchor: Rect, (name, shortcut): (&str, Option<&str>), opacity: f32) {
    // Interface only: the body comes with the implementation
    todo!()
}
