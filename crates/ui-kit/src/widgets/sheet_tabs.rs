//! The sheets of a workbook (port of `SheetTabs` in `$SRC` `components/bars.tsx` and `SheetList` in `sidebar.tsx`).

use eframe::egui::accesskit::Role;
use eframe::egui::scroll_area::ScrollBarVisibility;
use eframe::egui::style::ScrollAnimation;
use eframe::egui::{Margin, Rect, ScrollArea, Sense, Ui, vec2};
use vd_contracts::{SheetSummary, SheetVisibility};
use vd_kernel::i18n::t;

use super::css::Css;
use super::draw::{control, describe, in_row, layout_line, layout_text, note, paint_box, paint_focus_ring, paint_text};
use super::layout::{BarNode, bar, row_in, split};
use super::pill::render_text_button;
use super::{IconButton, Look, TestId, render_icon_button};
use crate::icons::{IconName, paint};
use crate::style::app::SHEET_TABS_STEP;
use crate::style::{
    VD_ICON, VD_ICONBTN, VD_MENU_HINT, VD_SHEETROW, VD_SHEETROW_ICON, VD_SHEETROW_IS_ACTIVE, VD_SHEETROW_IS_HIDDEN,
    VD_SHEETTAB, VD_SHEETTAB_HOVER, VD_SHEETTAB_IS_ACTIVE, VD_SHEETTAB_IS_HIDDEN, VD_SHEETTABS, VD_SHEETTABS_LIST,
    VD_STATS, VD_STATS_B,
};

/// Figures of the selected cells, already written out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetStats {
    pub sum: String,
    pub average: String,
    pub count: String,
}

/// The strip under a sheet.
#[derive(Debug, Clone, Copy)]
pub struct SheetTabs<'a> {
    pub sheets: &'a [SheetSummary],
    pub active: u32,
    /// None without a selection
    pub stats: Option<&'a SheetStats>,
}

fn is_hidden(sheet: &SheetSummary) -> bool {
    sheet.visibility != SheetVisibility::Visible
}

/// The sheets with their index as the contracts count it.
fn numbered(sheets: &[SheetSummary]) -> impl Iterator<Item = (u32, &SheetSummary)> {
    (0u32..).zip(sheets)
}

/// Scroll buttons, tabs and figures; the answer is the sheet that was chosen.
pub fn render_sheet_tabs(ui: &mut Ui, look: Look, tabs: &SheetTabs<'_>) -> Option<u32> {
    let css = Css::new(&[&VD_SHEETTABS]);
    let node = BarNode { test_id: "sheet-tabs", role: Role::Group, name: "" };
    // The figures keep their place at the right; the tabs scroll in what is left
    let ((chosen, ()), _) = bar(ui, &css, look, &node, css.height(), |ui| {
        split(ui, "stats", |ui| render_tabs(ui, look, tabs), |ui| render_stats(ui, look, tabs.stats))
    });
    chosen
}

/// How the tabs move under the scroll buttons.
fn scroll_animation(ui: &Ui, look: Look) -> ScrollAnimation {
    if look.reduced_motion { ScrollAnimation::none() } else { ui.style().scroll_animation }
}

/// Told in words as well, not only by the slant of the letters.
fn describe_sheet_tab(node: &mut eframe::egui::accesskit::Node, sheet: &SheetSummary, active: bool) {
    node.set_role(Role::Tab);
    node.set_selected(active);
    // A visible sheet needs no words
    if is_hidden(sheet) {
        node.set_description(t("ui.sheet.hidden", &[]));
    }
}

/// A scroll button. It is higher than the bar, so it stands over the middle of the row and does not push the row down.
fn render_scroll_button(ui: &mut Ui, look: Look, button: &IconButton) -> bool {
    let row = ui.available_rect_before_wrap();
    let rect = in_row(row, row.left(), Css::new(&[&VD_ICONBTN]).size());
    ui.advance_cursor_after_rect(rect.intersect(row));
    // Its own child, so the row keeps its height
    render_icon_button(&mut ui.new_child(row_in(rect)), look, button).clicked()
}

fn render_tabs(ui: &mut Ui, look: Look, tabs: &SheetTabs<'_>) -> Option<u32> {
    let left = IconButton::new("sheet-tabs-left", IconName::Left, t("ui.sheet.scroll-left", &[]));
    let right = IconButton::new("sheet-tabs-right", IconName::Right, t("ui.sheet.scroll-right", &[]));
    let back = render_scroll_button(ui, look, &left);
    let on = render_scroll_button(ui, look, &right);
    // Each button moves the tabs a step to its side
    let step = SHEET_TABS_STEP * (f32::from(u8::from(back)) - f32::from(u8::from(on)));
    let animation = scroll_animation(ui, look);
    // No bar: it would cover the tabs
    let area = ScrollArea::horizontal()
        .id_salt("sheet-tabs-list")
        .auto_shrink(false)
        .content_margin(Margin::ZERO)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden);
    let shown = area.show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = Css::new(&[&VD_SHEETTABS_LIST]).gap();
        ui.horizontal_centered(|ui| {
            ui.scroll_with_delta_animation(vec2(step, 0.0), animation);
            // Every tab is drawn, whichever was clicked
            let clicks: Vec<u32> = numbered(tabs.sheets)
                .filter(|(index, sheet)| render_sheet_tab(ui, look, *index, sheet, *index == tabs.active))
                .map(|(index, _)| index)
                .collect();
            clicks.first().copied()
        })
        .inner
    });
    // The visible part is the list
    note(ui, shown.inner_rect, &TestId::from("sheet-tabs-list"), Role::TabList, "");
    shown.inner
}

fn render_sheet_tab(ui: &mut Ui, look: Look, index: u32, sheet: &SheetSummary, active: bool) -> bool {
    let css =
        Css::new(&[&VD_SHEETTAB]).when(active, &VD_SHEETTAB_IS_ACTIVE).when(is_hidden(sheet), &VD_SHEETTAB_IS_HIDDEN);
    // The tint of the active tab stays under the pointer
    let hover = Css::default().when(!active, &VD_SHEETTAB_HOVER);
    let tab =
        ui.push_id(index, |ui| render_text_button(ui, look, "sheet-tab", &sheet.name, &[css.clone(), hover])).inner;
    // A tab, although it is drawn as a text button
    describe(ui, tab.id, |node| describe_sheet_tab(node, sheet, active));
    tab.clicked()
}

/// "Sum: 10,140", "Average: 2,535", "Count: 4", or nothing.
fn render_stats(ui: &mut Ui, look: Look, stats: Option<&SheetStats>) {
    let Some(stats) = stats else { return };
    let (css, bold) = (Css::new(&[&VD_STATS]), Css::new(&[&VD_STATS, &VD_STATS_B]));
    let figures = [("sum", &stats.sum), ("average", &stats.average), ("count", &stats.count)];
    ui.spacing_mut().item_spacing.x = css.gap();
    for (part, figure) in figures {
        // The name in the muted colour, the figure in the text colour
        let name = format!("{}: ", t(&format!("ui.stats.{part}"), &[]));
        let (before, value) = (layout_line(ui, &css, look, &name), layout_line(ui, &bold, look, figure));
        // Both in one row
        let size = vec2(before.size().x + value.size().x, css.font().line);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let start = in_row(rect, rect.left() + before.size().x, value.size()).min;
        paint_text(ui.painter(), in_row(rect, rect.left(), before.size()).min, before);
        paint_text(ui.painter(), start, value);
        note(ui, rect, &TestId::from(format!("sheet-stats-{part}")), Role::Label, &format!("{name}{figure}"));
    }
}

/// The sheets in the sidebar; hidden ones are marked. The answer is the sheet that was chosen.
pub fn render_sheet_list(ui: &mut Ui, look: Look, sheets: &[SheetSummary], active: u32) -> Option<u32> {
    let mut chosen = None;
    let list = ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        // One row each, over the whole width
        for (index, sheet) in numbered(sheets) {
            let clicked = ui.push_id(index, |ui| render_sheet_row(ui, look, sheet, index == active)).inner;
            chosen = chosen.or(clicked.then_some(index));
        }
    });
    // The list around the rows
    note(ui, list.response.rect, &TestId::from("sheet-list"), Role::List, "");
    chosen
}

/// The words at the right end of a hidden sheet.
fn hidden_tag(sheet: &SheetSummary) -> String {
    if is_hidden(sheet) { t("ui.sheet.hidden", &[]) } else { String::new() }
}

fn sheet_icon(sheet: &SheetSummary) -> IconName {
    if is_hidden(sheet) { IconName::EyeOff } else { IconName::Sheet }
}

fn render_sheet_row(ui: &mut Ui, look: Look, sheet: &SheetSummary, active: bool) -> bool {
    let css =
        Css::new(&[&VD_SHEETROW]).when(active, &VD_SHEETROW_IS_ACTIVE).when(is_hidden(sheet), &VD_SHEETROW_IS_HIDDEN);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), css.height()), Sense::hover());
    let response = control(ui, rect, &TestId::from("sheet-row"), Role::Button, &sheet.name, true);
    let tag = hidden_tag(sheet);
    // State and tag for a screen reader
    describe(ui, response.id, |node| {
        node.set_selected(active);
        node.set_description(tag.as_str());
    });
    paint_box(ui.painter(), rect, &css, look);
    let row: Rect = rect - css.inset();
    // The crossed-out eye tells of a hidden sheet as well
    let icon = Css::new(&[&VD_ICON, &VD_SHEETROW_ICON]);
    paint(ui.painter(), in_row(row, row.left(), icon.size()), icon.width(), css.ink(look), sheet_icon(sheet));
    // The tag first: the name gets what it leaves
    let tag = layout_line(ui, &Css::new(&[&VD_MENU_HINT]), look, &tag);
    let left = row.left() + icon.width() + css.gap();
    let room = (row.right() - tag.size().x - css.gap() - left).max(0.0);
    let name = layout_text(ui, &css, look, &sheet.name, room, Some(1));
    paint_text(ui.painter(), in_row(row, left, name.size()).min, name);
    paint_text(ui.painter(), in_row(row, row.right() - tag.size().x, tag.size()).min, tag);
    paint_focus_ring(ui, &response, &css, look);
    response.clicked()
}
