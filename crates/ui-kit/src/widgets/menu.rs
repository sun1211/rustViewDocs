//! Popovers and menus (port of `$SRC` `components/popover.tsx`, `more-menu.tsx` and the choice menu of
//! `zoom-controls.tsx`). `egui` keeps one open popover, so opening one closes the other.

use eframe::egui::accesskit::{HasPopup, Role, Toggled};
use eframe::egui::{
    Context, Frame, Id, Layout, Popup, PopupCloseBehavior, Rect, RectAlign, Response, Sense, SetOpenCommand, Ui,
    UiBuilder, vec2,
};
use vd_viewer_model::more_items::{MAX_MORE_ITEMS, MoreAction, MoreItem};

use super::css::{Css, px};
use super::draw::{control, describe, in_row, layout_line, paint_box, paint_focus_ring, paint_text, panel, row};
use super::{Look, TestId};
use crate::icons::{IconName, paint};
use crate::style::app::{VD_MENU_ITEM_CHECKED_DOT, VD_MENU_SELECT, VD_POP, VD_SELECT_EXPANDED};
use crate::style::{
    VD_ICON, VD_MENU, VD_MENU_DIV, VD_MENU_HINT, VD_MENU_ITEM, VD_MENU_ITEM_HOVER, VD_MENU_ITEM_ICON, VD_MENU_ITEM_KBD,
    VD_SELECT, VD_SELECT_HOVER, VD_SELECT_ICON,
};

/// The popover that belongs to a trigger.
fn popover_id(trigger: &TestId) -> Id {
    Id::unique("popover").with(trigger.as_str())
}

/// Whether the popover of this trigger is open.
pub fn popover_is_open(ctx: &Context, trigger: &TestId) -> bool {
    Popup::is_id_open(ctx, popover_id(trigger))
}

/// Closes the popover of this trigger, for example after a choice.
pub fn close_popover(ctx: &Context, trigger: &TestId) {
    Popup::close_id(ctx, popover_id(trigger));
}

/// Which edge of the trigger the panel lines up with.
fn panel_align(left: bool) -> RectAlign {
    if left { RectAlign::BOTTOM_START } else { RectAlign::BOTTOM_END }
}

/// A press that is neither in the panel nor on its trigger closes the popover, wherever it is released.
fn close_on_press_outside(trigger: &Response, panel: Rect, test_id: &TestId) {
    // The press counts and not the release, as in a native menu
    let outside = trigger.ctx.input(|input| {
        let press = input.pointer.any_pressed().then(|| input.pointer.interact_pos()).flatten();
        press.is_some_and(|at| !panel.contains(at) && !trigger.rect.contains(at))
    });
    // The trigger toggles by its own click
    if outside {
        close_popover(&trigger.ctx, test_id);
    }
}

/// The panel under a trigger. A click on the trigger opens and closes it; a press outside or Escape closes it.
/// It lines up with the right edge of the trigger, or with the left one.
pub fn render_popover<R>(
    trigger: &Response,
    test_id: &TestId,
    align_left: bool,
    content: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    // The trigger counts as inside: its own click toggles instead of closing twice
    let toggle = trigger.clicked().then_some(SetOpenCommand::Toggle);
    let popup = Popup::from_response(trigger)
        .id(popover_id(test_id))
        .open_memory(toggle)
        .close_behavior(PopupCloseBehavior::IgnoreClicks)
        .align(panel_align(align_left))
        .gap(px(VD_POP.top()))
        .frame(Frame::NONE);
    // None while it is closed
    let shown = popup.show(content)?;
    close_on_press_outside(trigger, shown.response.rect, test_id);
    Some(shown.inner)
}

/// The text button that opens a menu of values: its label and a chevron.
pub(super) fn render_select(ui: &mut Ui, look: Look, test_id: &TestId, label: &str, name: &str) -> Response {
    let open = popover_is_open(ui.ctx(), test_id);
    let resting = Css::new(&[&VD_SELECT]);
    let icon = Css::new(&[&VD_SELECT, &VD_SELECT_ICON]);
    let text = layout_line(ui, &resting, look, label);
    let inset = resting.inset();
    // As wide as its label and the chevron need
    let width = text.size().x + resting.gap() + icon.width() + inset.sum().x;
    let (rect, _) = ui.allocate_exact_size(vec2(width, resting.height()), Sense::hover());
    let response = control(ui, rect, test_id, Role::Button, name, true);
    // The value on the button is not its name, so it is told as the value
    describe(ui, response.id, |node| {
        node.set_value(label);
        node.set_has_popup(HasPopup::Menu);
        node.set_expanded(open);
    });
    let css = resting.when(response.hovered(), &VD_SELECT_HOVER).when(open, &VD_SELECT_EXPANDED);
    paint_box(ui.painter(), rect, &css, look);
    let row = rect - inset;
    let size = text.size();
    paint_text(ui.painter(), in_row(row, row.left(), size).min, text);
    // The chevron stands at the right edge
    let chevron = in_row(row, row.right() - icon.width(), icon.size());
    paint(ui.painter(), chevron, icon.width(), icon.ink(look), IconName::Down);
    paint_focus_ring(ui, &response, &css, look);
    response
}

/// What stands at the right edge of a menu row.
enum Tail<'a> {
    None,
    /// The present value of the setting
    Hint(&'a str),
    Shortcut(&'a str),
    /// The dot of the chosen value
    Dot,
}

impl Tail<'_> {
    fn dot(chosen: bool) -> Self {
        if chosen { Tail::Dot } else { Tail::None }
    }
}

/// One row of a menu.
struct Row<'a> {
    test_id: TestId,
    role: Role,
    icon: Option<IconName>,
    label: &'a str,
    /// Some for a value: whether it is the chosen one
    checked: Option<bool>,
    tail: Tail<'a>,
    /// Whether a line separates it from the row above
    line_above: bool,
}

/// Tells whether a value is the chosen one; a row that only acts has no such state.
fn describe_checked(ui: &Ui, response: &Response, checked: Option<bool>) {
    if let Some(checked) = checked {
        describe(ui, response.id, |node| node.set_toggled(Toggled::from(checked)));
    }
}

/// Tells the present value of a setting, which is only drawn otherwise.
fn describe_value(ui: &Ui, response: &Response, tail: &Tail<'_>) {
    if let Tail::Hint(value) = tail {
        describe(ui, response.id, |node| node.set_value(*value));
    }
}

/// Draws a row over the whole width of the menu.
fn render_row(ui: &mut Ui, look: Look, item: &Row<'_>) -> Response {
    let resting = Css::new(&[&VD_MENU_ITEM]);
    let size = vec2(ui.available_width(), resting.height());
    // The whole row is the target, not only its text
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let response = control(ui, rect, &item.test_id, item.role, item.label, true);
    describe_checked(ui, &response, item.checked);
    describe_value(ui, &response, &item.tail);
    let css = resting.when(response.hovered(), &VD_MENU_ITEM_HOVER);
    paint_box(ui.painter(), rect, &css, look);
    let row = rect - css.inset();
    let icon = Css::new(&[&VD_ICON, &VD_MENU_ITEM_ICON]);
    // A menu of values has no icons, and its text starts at the edge
    let left = row.left() + item.icon.map_or(0.0, |_| icon.width() + css.gap());
    if let Some(name) = item.icon {
        render_row_icon(ui, look, row, &icon, name);
    }
    // Label, then what stands at the right edge
    let text = layout_line(ui, &css, look, item.label);
    let size = text.size();
    paint_text(ui.painter(), in_row(row, left, size).min, text);
    render_tail(ui, look, row, &item.tail);
    paint_focus_ring(ui, &response, &css, look);
    response
}

fn render_lined_row(ui: &mut Ui, look: Look, item: &Row<'_>) -> Response {
    // The line is no row: it cannot be clicked
    if item.line_above {
        render_line(ui, look);
    }
    render_row(ui, look, item)
}

/// The thin line between two groups of rows.
fn render_line(ui: &mut Ui, look: Look) {
    let css = Css::new(&[&VD_MENU_DIV]);
    let [top, right, bottom, left] = css.margin();
    // The margins are part of its place and stay empty
    let size = vec2(ui.available_width(), top + css.height() + bottom);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let line = Rect::from_min_max(rect.min + vec2(left, top), rect.max - vec2(right, bottom));
    paint_box(ui.painter(), line, &css, look);
}

fn render_row_icon(ui: &Ui, look: Look, row: Rect, css: &Css, name: IconName) {
    paint(ui.painter(), in_row(row, row.left(), css.size()), css.width(), css.ink(look), name);
}

fn render_tail(ui: &Ui, look: Look, row: Rect, tail: &Tail<'_>) {
    // Each kind has its own rule in the stylesheet
    match tail {
        Tail::None => {}
        Tail::Hint(text) => render_tail_text(ui, look, row, &Css::new(&[&VD_MENU_HINT]), text),
        Tail::Shortcut(text) => render_tail_text(ui, look, row, &Css::new(&[&VD_MENU_ITEM_KBD]), text),
        Tail::Dot => render_dot(ui, look, row),
    }
}

fn render_tail_text(ui: &Ui, look: Look, row: Rect, css: &Css, text: &str) {
    let galley = layout_line(ui, css, look, text);
    let size = galley.size();
    paint_text(ui.painter(), in_row(row, row.right() - size.x, size).min, galley);
}

fn render_dot(ui: &Ui, look: Look, row: Rect) {
    let css = Css::new(&[&VD_MENU_ITEM_CHECKED_DOT]);
    paint_box(ui.painter(), in_row(row, row.right() - css.width(), css.size()), &css, look);
}

/// The width a menu needs: its minimum, or its widest row.
fn menu_width(ui: &Ui, look: Look, css: &Css, rows: &[Row<'_>]) -> f32 {
    let item = Css::new(&[&VD_MENU_ITEM]);
    let icon = Css::new(&[&VD_ICON, &VD_MENU_ITEM_ICON]);
    let line = |css: &Css, text: &str| layout_line(ui, css, look, text).size().x + item.gap();
    let width = |row: &Row<'_>| {
        // Icon, label and tail with a gap between them
        let icon = row.icon.map_or(0.0, |_| icon.width() + item.gap());
        let tail = match row.tail {
            Tail::None => 0.0,
            Tail::Hint(text) => line(&Css::new(&[&VD_MENU_HINT]), text),
            Tail::Shortcut(text) => line(&Css::new(&[&VD_MENU_ITEM_KBD]), text),
            Tail::Dot => Css::new(&[&VD_MENU_ITEM_CHECKED_DOT]).width() + item.gap(),
        };
        icon + layout_line(ui, &item, look, row.label).size().x + tail
    };
    // The insets of row and menu come on top
    let widest = rows.iter().map(width).fold(0.0, f32::max);
    css.min_width().max(widest + item.inset().sum().x + css.inset().sum().x)
}

/// The panel of a menu with its rows; the answer is the index of the row that was chosen.
fn render_menu(ui: &mut Ui, look: Look, css: &Css, test_id: &TestId, rows: &[Row<'_>]) -> Option<usize> {
    let width = menu_width(ui, look, css, rows);
    let id = super::draw::id_of(ui, test_id);
    // The rows belong to one node with the role of a menu
    let space = Rect::from_min_size(ui.cursor().min, vec2(width, f32::INFINITY));
    let menu = UiBuilder::new().scope_id(id).max_rect(space).layout(Layout::default()).accessibility_role(Role::Menu);
    let shown = ui.scope_builder(menu, |ui| {
        let chosen = panel(ui, css, look, width, |ui| {
            // Every row is drawn, whichever was clicked
            let clicks: Vec<bool> = rows.iter().map(|row| render_lined_row(ui, look, row).clicked()).collect();
            clicks.into_iter().position(|clicked| clicked)
        });
        let node = ui.unique_id();
        describe(ui, node, |node| node.set_author_id(test_id.as_str()));
        chosen.inner
    });
    shown.inner
}

/// The overflow menu of the top bar.
pub fn render_more_menu(ui: &mut Ui, look: Look, items: &[MoreItem], out: &mut Vec<MoreAction>) {
    // The builder of the items keeps to eight rows; this keeps a bad caller honest
    let items = &items[..items.len().min(MAX_MORE_ITEMS)];
    let rows: Vec<Row<'_>> = items.iter().map(more_row).collect();
    let chosen = render_menu(ui, look, &Css::new(&[&VD_MENU]), &TestId::from("more-menu"), &rows);
    out.extend(chosen.and_then(|index| items.get(index)).map(|item| item.action));
}

/// Icon, label and, at the right, the present value or the shortcut.
fn more_row(item: &MoreItem) -> Row<'_> {
    // The value wins: a setting shows what it is now
    let tail = match (&item.value, item.shortcut) {
        (Some(value), _) => Tail::Hint(value),
        (None, Some(shortcut)) => Tail::Shortcut(shortcut),
        (None, None) => Tail::None,
    };
    // An icon that is not in the set leaves its place empty
    Row {
        test_id: TestId::from(format!("more-{}", item.id)),
        role: Role::MenuItem,
        icon: IconName::ALL.into_iter().find(|icon| icon.name() == item.icon),
        label: &item.label,
        checked: None,
        tail,
        line_above: false,
    }
}

/// One value of a menu in which one is chosen.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice<T> {
    /// `zoom-1.5`; the test id is `choice-zoom-1.5`
    pub id: String,
    pub label: String,
    pub checked: bool,
    pub value: T,
}

/// A menu of values; the answer is the one that was chosen.
pub fn render_choice_menu<T: Clone>(ui: &mut Ui, look: Look, test_id: &TestId, choices: &[Choice<T>]) -> Option<T> {
    let rows: Vec<Row<'_>> = choices
        .iter()
        // A radio item: one of the values holds
        .map(|choice| Row {
            test_id: TestId::from(format!("choice-{}", choice.id)),
            role: Role::MenuItemRadio,
            icon: None,
            label: &choice.label,
            checked: Some(choice.checked),
            tail: Tail::dot(choice.checked),
            line_above: false,
        })
        .collect();
    // The index tells which value was clicked
    let chosen = render_menu(ui, look, &Css::new(&[&VD_MENU, &VD_MENU_SELECT]), test_id, &rows);
    chosen.and_then(|index| choices.get(index)).map(|choice| choice.value.clone())
}

/// An entry of the menu bar that is drawn in the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarItem<'a> {
    /// The test id is `menu-` and this
    pub id: &'a str,
    pub label: &'a str,
    pub shortcut: Option<String>,
    /// Whether a line separates it from the entry above
    pub line_above: bool,
}

/// A menu of the bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarMenu<'a> {
    pub label: &'a str,
    pub items: Vec<BarItem<'a>>,
}

impl BarMenu<'_> {
    fn test_id(&self) -> TestId {
        TestId::from(format!("menubar-{}", self.label.to_lowercase()))
    }
}

/// Whether one of these menus is open.
pub fn menu_bar_is_open(ctx: &Context, menus: &[BarMenu<'_>]) -> bool {
    menus.iter().any(|menu| popover_is_open(ctx, &menu.test_id()))
}

/// The menu bar of a system that gives a window none; the answer is the id of the entry that was chosen.
pub fn render_menu_bar(ui: &mut Ui, look: Look, menus: &[BarMenu<'_>]) -> Option<String> {
    let css = Css::new(&[&VD_SELECT]);
    // The words belong to one node with the role of a bar
    let place = UiBuilder::new().accessibility_role(Role::MenuBar);
    let shown = ui.scope_builder(place, |ui| {
        let node = ui.unique_id();
        describe(ui, node, |node| node.set_author_id("menu-bar"));
        // Every menu is drawn, whichever was used
        let bar = row(ui, css.height(), 0.0, |ui| {
            let chosen: Vec<Option<String>> = menus.iter().map(|menu| render_bar_menu(ui, look, menu)).collect();
            chosen.into_iter().flatten().next()
        });
        bar.inner
    });
    shown.inner
}

/// The word in the bar and, while it is open, the menu under it.
fn render_bar_menu(ui: &mut Ui, look: Look, menu: &BarMenu<'_>) -> Option<String> {
    let test_id = menu.test_id();
    let trigger = render_bar_button(ui, look, &test_id, menu.label);
    let rows: Vec<Row<'_>> = menu.items.iter().map(bar_row).collect();
    // The panel has a name of its own, next to that of the word
    let panel = TestId::from(format!("{}-menu", test_id.as_str()));
    let chosen =
        render_popover(&trigger, &test_id, true, |ui| render_menu(ui, look, &Css::new(&[&VD_MENU]), &panel, &rows));
    let item = chosen.flatten().and_then(|index| menu.items.get(index))?;
    // A choice closes the menu
    close_popover(ui.ctx(), &test_id);
    Some(item.id.to_owned())
}

/// Looks like the other words that open a menu, but without the chevron.
fn render_bar_button(ui: &mut Ui, look: Look, test_id: &TestId, label: &str) -> Response {
    let open = popover_is_open(ui.ctx(), test_id);
    let resting = Css::new(&[&VD_SELECT]);
    let text = layout_line(ui, &resting, look, label);
    let size = text.size();
    // The same space on both sides: no chevron stands at the right
    let width = size.x + 2.0 * resting.inset().leftf();
    let (rect, _) = ui.allocate_exact_size(vec2(width, resting.height()), Sense::hover());
    let response = control(ui, rect, test_id, Role::MenuItem, label, true);
    // A screen reader says that a menu belongs to it
    describe(ui, response.id, |node| {
        node.set_has_popup(HasPopup::Menu);
        node.set_expanded(open);
    });
    let css = resting.when(response.hovered(), &VD_SELECT_HOVER).when(open, &VD_SELECT_EXPANDED);
    paint_box(ui.painter(), rect, &css, look);
    // Centred in the word's box
    paint_text(ui.painter(), in_row(rect, rect.center().x - size.x / 2.0, size).min, text);
    paint_focus_ring(ui, &response, &css, look);
    response
}

/// Label and key; the bar has no icons.
fn bar_row<'a>(item: &'a BarItem<'a>) -> Row<'a> {
    Row {
        test_id: TestId::from(format!("menu-{}", item.id)),
        role: Role::MenuItem,
        icon: None,
        label: item.label,
        // An entry acts, and has no state to show
        checked: None,
        // Right-aligned, as in the other menus
        tail: item.shortcut.as_deref().map_or(Tail::None, Tail::Shortcut),
        line_above: item.line_above,
    }
}
