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
        // Padding, icon, label, then what sits at the right
        let [_, right, _, left] = VD_MENU_ITEM.padding().unwrap_or_default();
        let between = paint::gap(&VD_MENU_ITEM);
        let glyph = self.icon.map_or(0.0, |_| px(VD_MENU_ITEM_ICON.width()) + between);
        let tail = self.tail.as_ref().map_or(0.0, |t| between + t.size().x);
        // Only the checked row has the `::after` dot, so only it needs room for one
        let checked = self.checked.filter(|checked| *checked);
        let dot = checked.map_or(0.0, |_| between + px(VD_MENU_ITEM_IS_CHECKED_AFTER.width()));
        left + glyph + self.label.size().x + tail + dot + right
    }
}

/// The box with its rows; returns the index of the row clicked.
fn menu(ui: &mut Ui, look: Look, test_id: TestId, min_width: &Rule, rows: Vec<Row>) -> Option<usize> {
    let [top, right, bottom, left] = VD_MENU.padding().unwrap_or_default();
    let edge = paint::border(look, &VD_MENU).width;
    let frame = Vec2::new(left + right + 2.0 * edge, top + bottom + 2.0 * edge);
    // The box grows with its longest row, from its minimum width
    let widest = rows.iter().map(Row::width).fold(px(min_width.min_width()) - frame.x, f32::max);
    // Rows of one height stacked inside the padding
    let height = px(VD_MENU_ITEM.height());
    let size = Vec2::new(widest, height * rows.len() as f32) + frame;
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    paint::card(ui.painter(), look, rect, &VD_MENU);
    let id = ui.scope_id().with(test_id.as_str());
    paint::mark(ui, rect, id, &test_id, accesskit::Role::Menu, "");
    let first = rect.min + Vec2::new(left + edge, top + edge);
    let mut clicked = None;
    for (index, row) in rows.into_iter().enumerate() {
        let at = Rect::from_min_size(first + Vec2::new(0.0, height * index as f32), Vec2::new(widest, height));
        // Each row is its own button; the last one clicked wins
        if menu_row(ui, look, id.with(index), at, row) {
            clicked = Some(index);
        }
    }
    clicked
}

/// One row: icon, label and, at the right, the value, the shortcut or the dot of the checked choice.
fn menu_row(ui: &mut Ui, look: Look, id: Id, rect: Rect, row: Row) -> bool {
    let enabled = ui.is_enabled();
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, id, sense);
    // Hover fills the row
    let corner = paint::radius(&VD_MENU_ITEM);
    if response.hovered() && enabled {
        ui.painter().rect_filled(rect, corners(corner, rect.height()), fill(look, &VD_MENU_ITEM_HOVER));
    }
    let [_, right, _, left] = VD_MENU_ITEM.padding().unwrap_or_default();
    // Left to right: icon, label
    let mut x = rect.min.x + left;
    if let Some(icon) = row.icon {
        let glyph = px(VD_MENU_ITEM_ICON.width());
        let place = Rect::from_min_size(Pos2::new(x, rect.center().y - glyph / 2.0), Vec2::splat(glyph));
        icons::paint(ui.painter(), place, glyph, ink(look, &VD_MENU_ITEM_ICON), icon);
        x = place.max.x + paint::gap(&VD_MENU_ITEM);
    }
    // Text is centred in the row
    let middle = |height: f32| rect.center().y - height / 2.0;
    let color = ink(look, &VD_MENU_ITEM);
    ui.painter().galley(Pos2::new(x, middle(row.label.size().y)), row.label, color);
    // `margin-left: auto` puts the tail and the dot at the right edge
    if let Some(tail) = row.tail {
        let at = Pos2::new(rect.max.x - right - tail.size().x, middle(tail.size().y));
        ui.painter().galley(at, tail, ink(look, &VD_MENU_HINT));
    }
    if row.checked == Some(true) {
        let dot = px(VD_MENU_ITEM_IS_CHECKED_AFTER.width()) / 2.0;
        let center = Pos2::new(rect.max.x - right - dot, rect.center().y);
        ui.painter().circle_filled(center, dot, fill(look, &VD_MENU_ITEM_IS_CHECKED_AFTER));
    }
    paint::focus_ring(ui, look, &response, corner);
    let role = if row.checked.is_some() { accesskit::Role::MenuItemRadio } else { accesskit::Role::MenuItem };
    paint::describe(&response, &row.test_id, role, &row.name, |node| {
        // Radio semantics: the node says whether it is the checked one
        if let Some(checked) = row.checked {
            node.set_toggled(if checked { accesskit::Toggled::True } else { accesskit::Toggled::False });
        }
    });
    enabled && response.clicked()
}

/// The overflow menu, 8 rows at most; returns what the clicked row does.
pub fn more_menu(ui: &mut Ui, look: Look, items: &[MoreItem]) -> Option<MoreAction> {
    // The builder already caps the list; this keeps another caller honest
    let shown = items.iter().take(MAX_MORE_ITEMS);
    let rows = shown.clone().map(|item| {
        // The current value wins over the shortcut
        let tail = item.value.as_deref().or(item.shortcut);
        let rule = if item.value.is_some() { &VD_MENU_HINT } else { &VD_MENU_ITEM_KBD };
        let name = tail.map_or_else(|| item.label.clone(), |t| format!("{} {t}", item.label));
        Row {
            test_id: TestId::from(format!("more-{}", item.id)),
            icon: IconName::ALL.into_iter().find(|icon| icon.name() == item.icon),
            label: paint::line(ui, &item.label, font_of(&VD_MENU_ITEM), ink(look, &VD_MENU_ITEM)),
            tail: tail.map(|t| paint::line(ui, t, font_of(rule), ink(look, rule))),
            name,
            checked: None,
        }
    });
    let rows: Vec<Row> = rows.collect();
    // The panel returns a position, the item says what it does
    let index = menu(ui, look, TestId::from("more-menu"), &VD_MENU, rows)?;
    items.get(index).map(|item| item.action)
}

/// A menu where one entry is checked; returns the index of the entry clicked.
pub fn choice_menu(ui: &mut Ui, look: Look, choices: &[Choice<'_>]) -> Option<usize> {
    // A choice has no icon and no tail
    let rows = choices.iter().map(|choice| Row {
        test_id: TestId::from(format!("choice-{}", choice.id)),
        icon: None,
        label: paint::line(ui, choice.label, font_of(&VD_MENU_ITEM), ink(look, &VD_MENU_ITEM)),
        tail: None,
        name: choice.label.to_owned(),
        checked: Some(choice.checked),
    });
    let rows: Vec<Row> = rows.collect();
    // The select menu is narrower than the More menu
    menu(ui, look, TestId::from("choice-menu"), &VD_MENU_SELECT, rows)
}
