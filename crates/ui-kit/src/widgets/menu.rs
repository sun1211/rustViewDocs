//! Menus (design "MoreMenu" and the zoom and fit choices). Port of `$SRC` `components/more-menu.tsx` and of
//! `ChoiceMenu` in `components/zoom-controls.tsx`.

use std::sync::Arc;

use eframe::egui::{Galley, Id, Pos2, Rect, Sense, Ui, Vec2, accesskit};
use vd_viewer_model::more_items::{MAX_MORE_ITEMS, MoreAction, MoreItem};

use super::paint::{self, corners, fill, font_of, ink, px};
use super::{Look, TestId};
use crate::icons::{self, IconName};
use crate::style::{
    Rule, VD_MENU, VD_MENU_HINT, VD_MENU_ITEM, VD_MENU_ITEM_HOVER, VD_MENU_ITEM_ICON, VD_MENU_ITEM_IS_CHECKED_AFTER,
    VD_MENU_ITEM_KBD, VD_MENU_SELECT,
};

/// One entry of a choice menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub checked: bool,
}

/// What a row holds, already laid out.
struct Row {
    test_id: TestId,
    icon: Option<IconName>,
    label: Arc<Galley>,
    tail: Option<Arc<Galley>>,
    name: String,
    checked: Option<bool>,
}

impl Row {
    /// The width the row needs to show all of it.
    fn width(&self) -> f32 {
        // Interface only: the body comes with the implementation
        todo!()
    }
}

/// The box with its rows; returns the index of the row clicked.
fn menu(ui: &mut Ui, look: Look, test_id: TestId, min_width: &Rule, rows: Vec<Row>) -> Option<usize> {
    // Interface only: the body comes with the implementation
    todo!()
}

/// One row: icon, label and, at the right, the value, the shortcut or the dot of the checked choice.
fn menu_row(ui: &mut Ui, look: Look, id: Id, rect: Rect, row: Row) -> bool {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The overflow menu, 8 rows at most; returns what the clicked row does.
pub fn more_menu(ui: &mut Ui, look: Look, items: &[MoreItem]) -> Option<MoreAction> {
    // Interface only: the body comes with the implementation
    todo!()
}

/// A menu where one entry is checked; returns the index of the entry clicked.
pub fn choice_menu(ui: &mut Ui, look: Look, choices: &[Choice<'_>]) -> Option<usize> {
    // Interface only: the body comes with the implementation
    todo!()
}
