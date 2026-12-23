//! The search field (design "SearchBar") and the check box beside it. Port of the field and the "match case" label of
//! `$SRC` `components/bars.tsx` `SearchBar`; the bar around them is P5-03.

use eframe::egui::{Align, Key, Modifiers, Pos2, Rect, Sense, Stroke, Ui, Vec2, accesskit};
use vd_kernel::i18n::t;

use super::page_input::{Field, take_enter};
use super::paint::{self, border, corners, fill, font_of, ink, px};
use super::{Look, TestId};
use crate::icons::{self, IconName};
use crate::style::{Flex, VD_CHECK, VD_CHECK_INPUT, VD_SEARCH_FIELD, VD_SEARCH_FIELD_FOCUS};
use crate::theme::{ColorToken, RADIUS_XS};

/// What the field asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchEvent {
    Query(String),
    Next,
    Previous,
    Close,
}

/// Whether the field has taken the focus it takes when the bar opens.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchFieldState {
    opened: bool,
}

/// The pill-shaped field: Enter steps to the next hit, Shift+Enter back, Escape closes.
pub fn search_field(ui: &mut Ui, look: Look, state: &mut SearchFieldState, query: &str) -> Vec<SearchEvent> {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The keys of the field. Escape is kept from closing the focus, so it reaches the field.
fn keys(ui: &Ui, id: eframe::egui::Id, events: &mut Vec<SearchEvent>) {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Takes the focus and selects all of the text; true once the field has the focus.
pub(super) fn focus_and_select(ui: &Ui, response: &eframe::egui::Response, text: &str) -> bool {
    // Interface only: the body comes with the implementation
    todo!()
}

/// A check box with its label; returns the new value when it is switched.
pub fn check(ui: &mut Ui, look: Look, test_id: impl Into<TestId>, label: &str, checked: bool) -> Option<bool> {
    // Interface only: the body comes with the implementation
    todo!()
}
