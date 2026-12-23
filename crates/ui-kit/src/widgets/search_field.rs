//! The search field (design "SearchBar") and the check box beside it. Port of the field and the "match case" label of
//! `$SRC` `components/bars.tsx` `SearchBar`; the bar around them is P5-03.

use eframe::egui::{Align, Key, Modifiers, Pos2, Rect, Sense, Ui, Vec2, accesskit};
use vd_kernel::i18n::t;

use super::page_input::{Field, take_enter};
use super::paint::{self, border, corners, fill, font_of, ink, px};
use super::{Look, TestId};
use crate::icons::{self, IconName};
use crate::style::{Flex, VD_CHECK, VD_CHECK_BOX, VD_CHECK_INPUT, VD_SEARCH_FIELD, VD_SEARCH_FIELD_FOCUS};
use crate::theme::ColorToken;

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
    // 320 px, less when the row is narrower
    let basis = VD_SEARCH_FIELD.decls.iter().find_map(|decl| match decl {
        crate::style::Decl::Flex(Flex::Basis { px, .. }) => Some(*px),
        _ => None,
    });
    let width = basis.unwrap_or(0.0).min(ui.available_width()).max(0.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, px(VD_SEARCH_FIELD.height())), Sense::hover());
    let id = ui.scope_id().with("search-input");
    let focused = ui.memory(|memory| memory.has_focus(id));
    // A focused field has the accent border and the 2 px outline
    let mut stroke = border(look, &VD_SEARCH_FIELD);
    if focused {
        stroke.color = paint::color(look, VD_SEARCH_FIELD_FOCUS.border_color());
    }
    let placeholder = t("ui.search.placeholder", &[]);
    let [_, _, _, padding] = VD_SEARCH_FIELD.padding().unwrap_or_default();
    let field = Field {
        look,
        test_id: TestId::from("search-input"),
        name: &placeholder,
        placeholder: &placeholder,
        style: font_of(&VD_SEARCH_FIELD),
        align: Align::Min,
        padding,
        radius: paint::radius(&VD_SEARCH_FIELD),
        fill: fill(look, &VD_SEARCH_FIELD),
        ink: ink(look, &VD_SEARCH_FIELD),
        stroke,
        invalid: false,
    };
    // The caller owns the query: the box edits a copy
    let mut text = query.to_owned();
    let response = field.show(ui, rect, id, &mut text);
    let mut events = Vec::new();
    // Focus and select the field when the bar opens, like every find bar
    if !state.opened && ui.is_enabled() {
        state.opened = focus_and_select(ui, &response, &text);
    }
    // Keys act only while the field has the focus
    if response.has_focus() {
        keys(ui, id, &mut events);
    }
    if response.changed() {
        events.push(SearchEvent::Query(text));
    }
    events
}

/// The keys of the field. Escape is kept from closing the focus, so it reaches the field.
fn keys(ui: &Ui, id: eframe::egui::Id, events: &mut Vec<SearchEvent>) {
    let filter = eframe::egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, escape: true, tab: false };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
    // Shift+Enter is asked first: plain Enter would also match it
    if ui.input_mut(|input| input.consume_key(Modifiers::SHIFT, Key::Enter)) {
        events.push(SearchEvent::Previous);
    }
    // Enter alone steps forward
    if take_enter(ui) {
        events.push(SearchEvent::Next);
    }
    if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
        events.push(SearchEvent::Close);
    }
}

/// Takes the focus and selects all of the text; true once the field has the focus.
pub(super) fn focus_and_select(ui: &Ui, response: &eframe::egui::Response, text: &str) -> bool {
    // The memory, not `has_focus`, which stays false while the window is in the background
    if !ui.memory(|memory| memory.has_focus(response.id)) {
        response.request_focus();
        ui.ctx().request_repaint();
        return false;
    }
    // The selection is the whole text
    let mut state = eframe::egui::TextEdit::load_state(ui.ctx(), response.id).unwrap_or_default();
    // Offsets are in characters
    let all = eframe::egui::text::CCursorRange::two(
        eframe::egui::text::CCursor::new(0),
        eframe::egui::text::CCursor::new(text.chars().count()),
    );
    state.cursor.set_char_range(Some(all));
    state.store(ui.ctx(), response.id);
    true
}

/// A check box with its label; returns the new value when it is switched.
pub fn check(ui: &mut Ui, look: Look, test_id: impl Into<TestId>, label: &str, checked: bool) -> Option<bool> {
    // Square, gap, label
    let color = ink(look, &VD_CHECK);
    let text = paint::line(ui, label, font_of(&VD_CHECK), color);
    let side = px(VD_CHECK_INPUT.width());
    let size = Vec2::new(side + paint::gap(&VD_CHECK) + text.size().x, text.size().y.max(side));
    let sense = if ui.is_enabled() { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    // The square is centred on the line
    let square = Rect::from_min_size(Pos2::new(rect.min.x, rect.center().y - side / 2.0), Vec2::splat(side));
    let corner = corners(paint::radius(&VD_CHECK_BOX), side);
    // Ticked: filled with the accent; empty: a strong border
    if checked {
        let accent = paint::color(
            look,
            VD_CHECK_INPUT.decls.iter().find_map(|decl| match decl {
                crate::style::Decl::AccentColor(paint) => Some(*paint),
                _ => None,
            }),
        );
        ui.painter().rect_filled(square, corner, accent);
        icons::paint(ui.painter(), square, side, ColorToken::OnAccent.color32(look.theme), IconName::Check);
    } else {
        let stroke = border(look, &VD_CHECK_BOX);
        ui.painter().rect(square, corner, fill(look, &VD_CHECK_BOX), stroke, eframe::egui::StrokeKind::Inside);
    }
    // The label follows the square
    let at = Pos2::new(square.max.x + paint::gap(&VD_CHECK), rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, color);
    paint::focus_ring(ui, look, &response, paint::radius(&VD_CHECK_BOX));
    paint::describe(&response, &test_id.into(), accesskit::Role::CheckBox, label, |node| {
        node.set_toggled(if checked { accesskit::Toggled::True } else { accesskit::Toggled::False });
    });
    // The caller keeps the value
    response.clicked().then_some(!checked)
}
