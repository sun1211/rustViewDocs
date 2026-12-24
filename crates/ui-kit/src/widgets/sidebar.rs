//! The sidebar (port of `$SRC` `components/sidebar.tsx`): a floating card with two tabs for text documents, or a drawer
//! over the page on a narrow window. What it holds is drawn by the caller: thumbnails, outline or sheets.

use eframe::egui::accesskit::Role;
use eframe::egui::{Margin, Rect, ScrollArea, Sense, Ui, UiBuilder, vec2};
use vd_kernel::i18n::t;
use vd_viewer_model::outline::OutlineRow;

use super::css::Css;
use super::draw::{
    control, describe, in_row, layout_line, layout_text, note, paint_box, paint_focus_ring, paint_text, render_text,
};
use super::field::render_filter_field;
use super::{Look, TestId};
use crate::icons::{IconName, paint};
use crate::style::app::{VD_OUTLINE_FILTER, VD_OUTLINE_FILTERFIELD, VD_SIDEBAR_DRAWER, VD_SIDEBAR_TEXT};
use crate::style::{
    VD_ICON, VD_OUTLINE_LVL2, VD_OUTLINE_LVL3, VD_OUTLINE_ROW, VD_OUTLINE_ROW_HOVER, VD_OUTLINE_ROW_ICON,
    VD_OUTLINE_ROW_IS_ACTIVE, VD_SIDEBAR, VD_SIDEBAR_SCROLL, VD_SIDEBAR_TABS, VD_STATE_TEXT, VD_TAB, VD_TAB_HOVER,
    VD_TAB_ICON, VD_TAB_IS_ACTIVE,
};

/// The two views of a text document's sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Thumbs,
    Outline,
}

/// The frame of the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sidebar {
    /// None for slides and sheets, which have one view
    pub tab: Option<SidebarTab>,
    /// Below 1200 px it lies over the page
    pub drawer: bool,
}

/// What the content of the sidebar does with its height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarContent {
    /// It is as high as it is, and the sidebar scrolls it
    Flows,
    /// It scrolls on its own, like the thumbnails
    Scrolls,
}

/// The width the sidebar takes, its margins included.
pub fn sidebar_width(sidebar: &Sidebar) -> f32 {
    let css = sidebar_css(sidebar);
    let [_, right, _, left] = css.margin();
    css.width() + left + right
}

fn sidebar_css(sidebar: &Sidebar) -> Css {
    Css::new(&[&VD_SIDEBAR]).when(sidebar.drawer, &VD_SIDEBAR_DRAWER)
}

/// The card over all the height there is, with `content` in it. Answers the tab that was chosen, and the content.
pub fn render_sidebar<R>(
    ui: &mut Ui,
    look: Look,
    sidebar: &Sidebar,
    kind: SidebarContent,
    content: impl FnOnce(&mut Ui) -> R,
) -> (Option<SidebarTab>, R) {
    let css = sidebar_css(sidebar);
    let [top, _, bottom, left] = css.margin();
    let size = vec2(sidebar_width(sidebar), ui.available_height());
    let (outer, _) = ui.allocate_exact_size(size, Sense::hover());
    // The margins belong to it, so the page beside it keeps its distance
    let card = Rect::from_min_size(outer.min + vec2(left, top), vec2(css.width(), size.y - top - bottom));
    paint_box(ui.painter(), card, &css, look);
    note(ui, card, &TestId::from("sidebar"), Role::Complementary, "");
    let inside = card - css.inset();
    let mut child = ui.new_child(UiBuilder::new().max_rect(inside));
    // Nothing is drawn over the round corners' box
    child.set_clip_rect(inside.intersect(ui.clip_rect()));
    child.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let chosen = sidebar.tab.and_then(|active| render_sidebar_tabs(&mut child, look, active));
    (chosen, render_sidebar_content(&mut child, kind, content))
}

fn render_sidebar_content<R>(ui: &mut Ui, kind: SidebarContent, content: impl FnOnce(&mut Ui) -> R) -> R {
    // Two scroll areas in one another would fight for the wheel
    match kind {
        SidebarContent::Scrolls => render_inset(ui, content),
        SidebarContent::Flows => render_scrolled(ui, content),
    }
}

/// The list scrolls inside the space around it, and its scroll bar stands there as well.
fn render_inset<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    let inside = ui.available_rect_before_wrap() - Css::new(&[&VD_SIDEBAR_SCROLL]).inset();
    let mut child = ui.new_child(UiBuilder::new().max_rect(inside));
    // What scrolled away ends at the space, not at the card
    child.set_clip_rect(inside.intersect(ui.clip_rect()));
    content(&mut child)
}

fn render_scrolled<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    let inset = Css::new(&[&VD_SIDEBAR_SCROLL]).inset();
    // The frame stays, only the content moves
    let area = ScrollArea::vertical().id_salt("sidebar-scroll").auto_shrink(false).content_margin(Margin::ZERO);
    let shown = area.show(ui, |ui| {
        eframe::egui::Frame::NONE.inner_margin(inset).show(ui, |ui| {
            // The rows fill the width
            ui.set_width(ui.available_width());
            content(ui)
        })
    });
    shown.inner.inner
}

/// Thumbs and Outline as one control of two halves.
pub fn render_sidebar_tabs(ui: &mut Ui, look: Look, active: SidebarTab) -> Option<SidebarTab> {
    let css = Css::new(&[&VD_SIDEBAR_TABS]);
    let tab = Css::new(&[&VD_TAB]);
    let [top, right, _, left] = css.margin();
    let height = tab.height() + css.inset().sum().y;
    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), top + height), Sense::hover());
    let track = Rect::from_min_max(outer.min + vec2(left, top), outer.max - vec2(right, 0.0));
    paint_box(ui.painter(), track, &css, look);
    // The track is the list, its halves are the tabs
    note(ui, track, &TestId::from("sidebar-tabs"), Role::TabList, "");
    // Both halves are equally wide
    let row = track - css.inset();
    let width = (row.width() - css.gap()) / 2.0;
    let half = |left: f32| Rect::from_min_size(eframe::egui::pos2(left, row.top()), vec2(width, row.height()));
    let tabs = [(SidebarTab::Thumbs, half(row.left())), (SidebarTab::Outline, half(row.right() - width))];
    let clicked = tabs.map(|(tab, rect)| (render_tab(ui, look, tab, rect, tab == active), tab));
    clicked.into_iter().find(|(clicked, _)| *clicked).map(|(_, tab)| tab)
}

impl SidebarTab {
    /// Test id, icon and message of the tab.
    fn parts(self) -> (&'static str, IconName, &'static str) {
        // The test ids of `$SRC`
        match self {
            SidebarTab::Thumbs => ("sidebar-tab-thumbs", IconName::Thumbs, "ui.tab.thumbs"),
            SidebarTab::Outline => ("sidebar-tab-outline", IconName::List, "ui.tab.outline"),
        }
    }
}

fn render_tab(ui: &Ui, look: Look, tab: SidebarTab, rect: Rect, active: bool) -> bool {
    let (test_id, icon, key) = tab.parts();
    let label = t(key, &[]);
    let response = control(ui, rect, &TestId::from(test_id), Role::Tab, &label, true);
    describe(ui, response.id, |node| node.set_selected(active));
    // The active half is a chip on the track
    let css = Css::new(&[&VD_TAB]).when(response.hovered(), &VD_TAB_HOVER).when(active, &VD_TAB_IS_ACTIVE);
    paint_box(ui.painter(), rect, &css, look);
    let size = Css::new(&[&VD_ICON, &VD_TAB_ICON]).size();
    let galley = layout_line(ui, &css, look, &label);
    // Icon and label stand in the middle, as one
    let left = rect.center().x - (size.x + css.gap() + galley.size().x) / 2.0;
    paint(ui.painter(), in_row(rect, left, size), size.x, css.ink(look), icon);
    paint_text(ui.painter(), in_row(rect, left + size.x + css.gap(), galley.size()).min, galley);
    paint_focus_ring(ui, &response, &css, look);
    response.clicked()
}

/// The field above the outline; `Some` is the new text. Which headings match is the outline feature's to say.
pub fn render_outline_filter(ui: &mut Ui, look: Look, value: &str) -> Option<String> {
    let around = Css::new(&[&VD_OUTLINE_FILTER]).inset();
    eframe::egui::Frame::NONE
        .inner_margin(around)
        // The space around the field belongs to the sidebar
        .show(ui, |ui| {
            let css = Css::new(&[&VD_OUTLINE_FILTERFIELD]);
            // The hint names it for a screen reader too
            render_filter_field(ui, look, &TestId::from("outline-filter"), css, &t("ui.outline.filter", &[]), value)
        })
        .inner
}

/// A sentence in place of the list: there is nothing to show, and why.
pub fn render_sidebar_text(ui: &mut Ui, look: Look, test_id: &TestId, text: &str) {
    let css = Css::new(&[&VD_STATE_TEXT, &VD_SIDEBAR_TEXT]);
    eframe::egui::Frame::NONE.inner_margin(css.inset()).show(ui, |ui| render_text(ui, &css, look, text, test_id));
}

/// What the user did in the outline, with the key of the row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutlineEvent {
    /// Go to the heading
    Select(String),
    /// Open or close what is below it
    Toggle(String),
}

/// The headings as a tree. `active` is the key of the one being read.
pub fn render_outline(ui: &mut Ui, look: Look, rows: &[OutlineRow], active: Option<&str>, out: &mut Vec<OutlineEvent>) {
    let tree = ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        // The rows are flattened: what is closed is not among them
        for row in rows {
            // The heading being read
            let is_active = active == Some(row.key.as_str());
            ui.push_id(&row.key, |ui| render_outline_row(ui, look, row, is_active, out));
        }
    });
    note(ui, tree.response.rect, &TestId::from("outline-tree"), Role::Tree, "");
}

/// The rules of a row: each level is indented further.
fn outline_css(level: u32, hovered: bool, active: bool) -> Css {
    // Deeper levels look like the third
    Css::new(&[&VD_OUTLINE_ROW])
        .when(hovered, &VD_OUTLINE_ROW_HOVER)
        .when(active, &VD_OUTLINE_ROW_IS_ACTIVE)
        .when(level == 2, &VD_OUTLINE_LVL2)
        .when(level >= 3, &VD_OUTLINE_LVL3)
}

/// The room of the chevron: only a heading with others below it has one.
fn chevron_room(row: &OutlineRow, icon: &Css, gap: f32) -> f32 {
    if row.expandable { icon.width() + gap } else { 0.0 }
}

/// Level, whether it is the one being read, and whether what is below it is shown.
fn describe_outline_row(node: &mut eframe::egui::accesskit::Node, row: &OutlineRow, active: bool) {
    node.set_selected(active);
    node.set_level(row.level as usize);
    // A heading without others below it is neither open nor closed
    if row.expandable {
        node.set_expanded(row.expanded);
    }
}

fn render_outline_row(ui: &mut Ui, look: Look, row: &OutlineRow, active: bool, out: &mut Vec<OutlineEvent>) {
    let css = outline_css(row.level, false, active);
    let icon = Css::new(&[&VD_ICON, &VD_OUTLINE_ROW_ICON]);
    let inset = css.inset();
    // The title starts after the chevron
    let chevron = chevron_room(row, &icon, css.gap());
    let width = (ui.available_width() - inset.sum().x - chevron).max(0.0);
    let title = layout_text(ui, &css, look, &row.title, width, None);
    // A long heading takes several lines
    let size = vec2(ui.available_width(), title.size().y.max(css.min_height()));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let response = control(ui, rect, &TestId::from("outline-row"), Role::TreeItem, &row.title, true);
    describe(ui, response.id, |node| describe_outline_row(node, row, active));
    let content = rect - inset;
    let place = in_row(content, content.left(), icon.size());
    // The chevron lies on the row and takes its own click
    let toggled = row.expandable && toggle_clicked(ui, row, place);
    let css = outline_css(row.level, response.hovered(), active);
    paint_box(ui.painter(), rect, &css, look);
    if row.expandable {
        render_chevron(ui, look, place, row.expanded);
    }
    paint_text(ui.painter(), in_row(content, content.left() + chevron, title.size()).min, title);
    paint_focus_ring(ui, &response, &css, look);
    // A click on the chevron does not go to the heading as well
    if toggled {
        out.push(OutlineEvent::Toggle(row.key.clone()));
    } else if response.clicked() {
        out.push(OutlineEvent::Select(row.key.clone()));
    }
}

/// The chevron as a target. It says what a click does, not how it is.
fn toggle_clicked(ui: &Ui, row: &OutlineRow, place: Rect) -> bool {
    let key = if row.expanded { "ui.outline.collapse" } else { "ui.outline.expand" };
    // As high as the row at least, so it is easy to hit
    let target = place.expand(Css::new(&[&VD_OUTLINE_ROW]).gap());
    control(ui, target, &TestId::from("outline-toggle"), Role::Button, &t(key, &[]), true).clicked()
}

fn chevron_icon(expanded: bool) -> IconName {
    if expanded { IconName::Down } else { IconName::Right }
}

fn render_chevron(ui: &Ui, look: Look, place: Rect, expanded: bool) {
    let css = Css::new(&[&VD_ICON, &VD_OUTLINE_ROW_ICON]);
    paint(ui.painter(), place, css.width(), css.ink(look), chevron_icon(expanded));
}
