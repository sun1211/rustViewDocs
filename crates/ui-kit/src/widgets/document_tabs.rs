//! The strip of open documents (port of `$SRC` `components/document-tabs.tsx`): one pill per document, the one being
//! read with the brand gradient, a waiting pill for each file that is still opening, and "+".

use std::f32::consts::TAU;

use eframe::egui::accesskit::Role;
use eframe::egui::scroll_area::ScrollBarVisibility;
use eframe::egui::style::ScrollAnimation;
use eframe::egui::{
    Color32, EventFilter, Id, Key, Margin, Modifiers, Painter, Rect, Response, ScrollArea, Sense, Shape, Stroke, Ui,
    Vec2, vec2,
};
use vd_contracts::DocumentKind;
use vd_kernel::i18n::{Param, t};
use vd_viewer_model::tabs::step_tab;

use super::button::{IconButtonPlace, render_icon_button_on, render_tooltip, tooltip_is_due};
use super::css::Css;
use super::draw::{
    announce, describe, id_of, in_row, layout_line, layout_text, note, paint_box, paint_focus_ring, paint_text,
};
use super::layout::row_in;
use super::progress::paint_gradient_pill;
use super::{IconButton, Look, TestId};
use crate::icons::{IconName, kind_icon, paint};
use crate::style::app::{ICON_SMALL, SPIN_ARC_STEPS, SPIN_FRAME_MS, SPIN_PART, VD_DOCTAB_PHONE};
use crate::style::{
    VD_DOCTAB, VD_DOCTAB_CLOSE, VD_DOCTAB_CLOSE_HOVER, VD_DOCTAB_DOT, VD_DOCTAB_HOVER, VD_DOCTAB_IS_ACTIVE,
    VD_DOCTAB_IS_PENDING, VD_DOCTAB_MAIN, VD_ICON, VD_ICONBTN, VD_SPINNER, VD_TABSTRIP, VD_TABSTRIP_ICON,
    VD_TABSTRIP_ICONBTN, VD_TABSTRIP_ICONBTN_HOVER, VD_TABSTRIP_LIST,
};
use crate::theme::{MS_PER_S, OPAQUE, SPIN_MS};

/// An open document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentTab {
    pub id: String,
    pub name: String,
    pub kind: DocumentKind,
    pub active: bool,
    /// The file has changed on disk since it was opened
    pub changed: bool,
}

/// The strip above the top bar.
#[derive(Debug, Clone, Copy)]
pub struct DocumentTabs<'a> {
    pub tabs: &'a [DocumentTab],
    /// Names of the files that are still opening
    pub opening: &'a [String],
    /// Below 768 px the pills are narrower
    pub phone: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentTabsEvent {
    /// The id of the document to show
    Activate(String),
    Close(String),
    /// "+": show the file picker
    Add,
}

/// The space between the pills, all of it.
fn gaps(count: usize, gap: f32) -> f32 {
    count.saturating_sub(1) as f32 * gap
}

/// What all pills would need to show their names in full. As in CSS, the strip is no wider than that, and the pills
/// share it equally.
fn content_width(ui: &Ui, look: Look, strip: &DocumentTabs<'_>, css: &Css) -> f32 {
    let (main, close) = (Css::new(&[&VD_DOCTAB_MAIN]), Css::new(&[&VD_DOCTAB_CLOSE]));
    let (icon, dot) = (Css::new(&[&VD_ICON, &VD_TABSTRIP_ICON]), Css::new(&[&VD_DOCTAB_DOT]));
    // Space, icon and name, which every pill has
    let named =
        |name: &str| main.inset().sum().x + icon.width() + main.gap() + layout_line(ui, css, look, name).size().x;
    let ends = close.width() + close.margin_right();
    // A pill that is still opening has no cross
    let open = strip.tabs.iter().map(|tab| named(&tab.name) + dot_room(tab.changed, &dot, main.gap()) + ends);
    open.chain(strip.opening.iter().map(|name| named(name)))
        .map(|width| width.clamp(css.min_width(), css.basis()))
        .sum()
}

/// The width of one pill: they shrink together down to their smallest width, then the strip scrolls.
fn tab_width(css: &Css, count: usize, gap: f32, room: f32) -> f32 {
    // Room for one is what they start from; without any there is nothing to share
    let shared = (room - gaps(count, gap)) / count.max(1) as f32;
    shared.clamp(css.min_width(), css.basis())
}

/// The document that a key goes to from the tab with the focus.
fn key_target(ui: &Ui, tabs: &[DocumentTab], active: Option<&DocumentTab>) -> Option<String> {
    let id = active.map(|tab| tab.id.as_str());
    // Only while the strip has the focus; else the keys belong to the document
    let focused = active.is_some_and(|tab| ui.memory(|memory| memory.has_focus(tab_id(ui, &tab.id))));
    if !focused {
        return None;
    }
    // In the order they are drawn
    let ids: Vec<&str> = tabs.iter().map(|tab| tab.id.as_str()).collect();
    let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
    // The arrows go round at the ends, as Ctrl+Tab does
    let target = if pressed(Key::ArrowRight) {
        step_tab(&ids, id, 1)
    } else if pressed(Key::ArrowLeft) {
        step_tab(&ids, id, -1)
    } else if pressed(Key::Home) {
        ids.first().copied()
    } else if pressed(Key::End) {
        ids.last().copied()
    } else {
        None
    };
    target.map(str::to_owned)
}

/// The place of a tab in memory, the same wherever it stands in the strip.
fn tab_id(ui: &Ui, document: &str) -> Id {
    id_of(ui, &TestId::from("doc-tab-select")).with(document)
}

/// Where the document is kept whose tab is to get the focus.
fn focus_next(ui: &Ui) -> Id {
    id_of(ui, &TestId::from("tab-strip")).with("focus-next")
}

fn keep_focus_target(ui: &Ui, next: Id, target: Option<&str>) {
    let Some(target) = target else { return };
    ui.data_mut(|data| data.insert_temp(next, target.to_owned()));
}

/// "+" stands right after the last pill, or where the first one would be.
fn after_list(list: Rect, count: usize, gap: f32) -> f32 {
    if count > 0 { list.right() + gap } else { list.left() }
}

/// Moves the strip so that the whole pill is seen, with its closing cross.
fn reveal_tab(ui: &Ui, rect: Rect, wanted: bool) {
    if wanted {
        ui.scroll_to_rect_animation(rect, None, ScrollAnimation::none());
    }
}

/// The strip. The active tab is scrolled into view as a whole when it changes and when the strip gets narrower.
pub fn render_document_tabs(ui: &mut Ui, look: Look, strip: &DocumentTabs<'_>, out: &mut Vec<DocumentTabsEvent>) {
    let css = Css::new(&[&VD_TABSTRIP]);
    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), css.height()), Sense::hover());
    // The bar below keeps its own distance
    ui.add_space(-ui.spacing().item_spacing.y);
    // The strip as a whole, for a screen reader
    note(ui, outer, &TestId::from("tab-strip"), Role::Group, "");
    let row = outer - css.inset();
    let tab = Css::new(&[&VD_DOCTAB]).when(strip.phone, &VD_DOCTAB_PHONE);
    // "+" is always seen; the pills share what it leaves
    let (gap, plus) = (Css::new(&[&VD_TABSTRIP_LIST]).gap(), Css::new(&[&VD_ICONBTN]).width());
    let room = (row.width() - plus - css.gap()).max(0.0);
    let count = strip.tabs.len() + strip.opening.len();
    let content = content_width(ui, look, strip, &tab) + gaps(count, gap);
    let width = tab_width(&tab, count, gap, room.min(content));
    let all = (width * count as f32 + gaps(count, gap)).min(room);
    let list = Rect::from_min_size(row.min, vec2(all, row.height()));
    let active = strip.tabs.iter().find(|tab| tab.active);
    // The focus follows once the document is the active one
    let target = key_target(ui, strip.tabs, active);
    keep_focus_target(ui, focus_next(ui), target.as_deref());
    out.extend(target.map(DocumentTabsEvent::Activate));
    let size = vec2(width, row.height());
    render_list(ui, look, strip, &List { rect: list, size, gap, css: &tab }, out);
    let mut end = ui.new_child(row_in(row.with_min_x(after_list(list, count, css.gap()))));
    render_add(&mut end, look, out);
}

/// Where the pills stand.
struct List<'a> {
    rect: Rect,
    size: Vec2,
    gap: f32,
    css: &'a Css,
}

/// Whether the active tab has to be looked for: another one is active, or the strip has another width.
fn reveals(ui: &Ui, active: Option<&DocumentTab>, width: f32) -> bool {
    let kept = id_of(ui, &TestId::from("tab-strip")).with("revealed");
    let now = (active.map(|tab| tab.id.clone()), width);
    let before = ui.data(|data| data.get_temp::<(Option<String>, f32)>(kept));
    // Else the user could not scroll away from it
    if before.as_ref() == Some(&now) {
        return false;
    }
    // Remembered, so it is done once
    ui.data_mut(|data| data.insert_temp(kept, now));
    true
}

fn render_list(ui: &mut Ui, look: Look, strip: &DocumentTabs<'_>, list: &List<'_>, out: &mut Vec<DocumentTabsEvent>) {
    let reveal = reveals(ui, strip.tabs.iter().find(|tab| tab.active), list.rect.width());
    let mut child = ui.new_child(eframe::egui::UiBuilder::new().max_rect(list.rect));
    // The strip owns the places in memory: a pill keeps its focus when others come and go
    let ids: Vec<Id> = strip.tabs.iter().map(|tab| tab_id(ui, &tab.id)).collect();
    let next = focus_next(ui);
    // No bar: it would cover the pills
    let area = ScrollArea::horizontal()
        .id_salt("tab-strip-list")
        .auto_shrink(false)
        .content_margin(Margin::ZERO)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden);
    area.show(&mut child, |ui| {
        let count = ids.len() + strip.opening.len();
        let whole = vec2(list.size.x * count as f32 + gaps(count, list.gap), list.size.y);
        let (row, _) = ui.allocate_exact_size(whole, Sense::hover());
        // Equal steps, whatever the pills hold
        let step = vec2(list.size.x + list.gap, 0.0);
        let mut places = (0..count).map(|at| Rect::from_min_size(row.min + step * at as f32, list.size));
        for ((tab, id), rect) in strip.tabs.iter().zip(ids).zip(places.by_ref().take(strip.tabs.len())) {
            reveal_tab(ui, rect, reveal && tab.active);
            let place = Pill { rect, id, next, css: list.css };
            ui.push_id(&tab.id, |ui| render_document_tab(ui, look, tab, &place, out));
        }
        // The files that are still opening come last
        for (index, (name, rect)) in strip.opening.iter().zip(places).enumerate() {
            ui.push_id(("opening", index), |ui| render_pending_tab(ui, look, name, rect, list.css));
        }
    });
    note(ui, list.rect, &TestId::from("tab-strip-list"), Role::TabList, &t("ui.tabs.label", &[]));
}

/// One pill: its place, its place in memory, and where the next focus is kept.
struct Pill<'a> {
    rect: Rect,
    id: Id,
    next: Id,
    css: &'a Css,
}

/// The full name, and that the file has changed.
fn tab_title(tab: &DocumentTab) -> String {
    if tab.changed { t("ui.tabs.changed", &[("name", Param::Text(&tab.name))]) } else { tab.name.clone() }
}

/// The part of a pill that shows the document. Only the active one is a stop of the Tab key; the arrows go on.
fn tab_control(ui: &Ui, tab: &DocumentTab, pill: &Pill<'_>, rect: Rect) -> Response {
    let sense = if tab.active { Sense::click() } else { Sense::CLICK };
    let response = ui.interact(rect, pill.id, sense);
    announce(ui, &response, &TestId::from("doc-tab-select"), Role::Tab, &tab.name, true);
    describe(ui, response.id, |node| {
        node.set_selected(tab.active);
        node.set_description(tab_title(tab));
    });
    // `egui` would move the focus with the arrows itself
    let arrows = EventFilter { horizontal_arrows: true, ..EventFilter::default() };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(pill.id, arrows));
    let wanted = ui.data(|data| data.get_temp::<String>(pill.next));
    if tab.active && wanted.as_deref() == Some(tab.id.as_str()) {
        // The one the arrows went to
        response.request_focus();
        ui.data_mut(|data| data.remove::<String>(pill.next));
    }
    response
}

fn render_document_tab(ui: &Ui, look: Look, tab: &DocumentTab, pill: &Pill<'_>, out: &mut Vec<DocumentTabsEvent>) {
    let close = Css::new(&[&VD_DOCTAB_CLOSE]);
    let cross = in_row(pill.rect, pill.rect.right() - close.margin_right() - close.width(), close.size());
    // Name and cross are two targets side by side
    let select = tab_control(ui, tab, pill, pill.rect.with_max_x(cross.left()));
    // The cross counts as part of the pill
    let hovered = ui.rect_contains_pointer(pill.rect);
    let css = pill.css.clone().when(hovered, &VD_DOCTAB_HOVER).when(tab.active, &VD_DOCTAB_IS_ACTIVE);
    paint_box(ui.painter(), pill.rect, &css, look);
    if tab.active {
        render_brand(ui.painter(), look, pill.rect);
    }
    render_tab_content(ui, look, tab, pill.rect.with_max_x(cross.left()), &css);
    let closed = render_close(ui, look, tab, cross, &css, hovered);
    paint_focus_ring(ui, &select, &css, look);
    // The middle button closes too, as in a browser
    let middle = hovered && ui.input(|input| input.pointer.button_clicked(eframe::egui::PointerButton::Middle));
    if closed || middle {
        out.push(DocumentTabsEvent::Close(tab.id.clone()));
    } else if is_chosen(ui, &select, tab, pill) {
        out.push(DocumentTabsEvent::Activate(tab.id.clone()));
    }
    if tooltip_is_due(ui, &select) {
        render_tooltip(look, &select, &tab_title(tab), None);
    }
}

/// Whether the tab was clicked. As in a browser it has the focus then, and the arrows go on from it.
fn is_chosen(ui: &Ui, select: &Response, tab: &DocumentTab, pill: &Pill<'_>) -> bool {
    let is_clicked = select.clicked();
    keep_focus_target(ui, pill.next, is_clicked.then_some(tab.id.as_str()));
    is_clicked
}

fn render_brand(painter: &Painter, look: Look, rect: Rect) {
    paint_gradient_pill(painter, look, rect);
}

/// The room the dot of a changed file takes from the name.
fn dot_room(changed: bool, dot: &Css, gap: f32) -> f32 {
    if changed { dot.width() + gap } else { 0.0 }
}

/// Format icon, name and the dot of a changed file.
fn render_tab_content(ui: &Ui, look: Look, tab: &DocumentTab, rect: Rect, css: &Css) {
    let main = Css::new(&[&VD_DOCTAB_MAIN]);
    let row = rect - main.inset();
    let icon = Css::new(&[&VD_ICON, &VD_TABSTRIP_ICON]).size();
    paint(ui.painter(), in_row(row, row.left(), icon), icon.x, css.ink(look), kind_icon(tab.kind));
    let dot = Css::new(&[&VD_DOCTAB_DOT]);
    // The name gets what icon and dot leave
    let taken = dot_room(tab.changed, &dot, main.gap());
    // The name starts after the icon
    let left = row.left() + icon.x + main.gap();
    let name = layout_text(ui, css, look, &tab.name, (row.right() - taken - left).max(0.0), Some(1));
    paint_text(ui.painter(), in_row(row, left, name.size()).min, name);
    if tab.changed {
        render_changed_dot(ui, look, in_row(row, row.right() - dot.width(), dot.size()), &dot);
    }
}

fn render_changed_dot(ui: &Ui, look: Look, rect: Rect, css: &Css) {
    paint_box(ui.painter(), rect, css, look);
    note(ui, rect, &TestId::from("doc-tab-changed"), Role::Image, "");
}

/// Seen on the active pill and under the pointer.
fn close_opacity(css: &Css, seen: bool) -> f32 {
    if seen { OPAQUE } else { css.opacity() }
}

/// The cross in the pill: seen on the active one and under the pointer, and no stop of the Tab key.
fn render_close(ui: &Ui, look: Look, tab: &DocumentTab, rect: Rect, pill: &Css, hovered: bool) -> bool {
    let test_id = TestId::from("doc-tab-close");
    let response = ui.interact(rect, id_of(ui, &test_id), Sense::CLICK);
    let label = t("ui.tabs.close", &[("name", Param::Text(&tab.name))]);
    announce(ui, &response, &test_id, Role::Button, &label, true);
    // A light round behind the cross under the pointer
    let css = Css::new(&[&VD_DOCTAB_CLOSE]).when(response.hovered(), &VD_DOCTAB_CLOSE_HOVER);
    // Out of sight it can still be clicked, as in `$SRC`
    let mut painter = ui.painter().clone();
    painter.multiply_opacity(close_opacity(&css, tab.active || hovered));
    painter.rect_filled(rect, css.radius(rect.height()), css.fill(look));
    paint(&painter, rect, ICON_SMALL, pill.ink(look), IconName::Close);
    response.clicked()
}

/// A file that is still opening: it cannot be chosen or closed yet.
fn render_pending_tab(ui: &Ui, look: Look, name: &str, rect: Rect, pill: &Css) {
    let css = pill.clone().when(true, &VD_DOCTAB_IS_PENDING);
    let main = Css::new(&[&VD_DOCTAB_MAIN]);
    let title = t("ui.tabs.opening", &[("name", Param::Text(name))]);
    let response = note(ui, rect, &TestId::from("doc-tab-pending"), Role::Label, &title);
    describe(ui, response.id, eframe::egui::accesskit::Node::set_busy);
    // Dimmed as a whole
    let mut painter = ui.painter().clone();
    painter.multiply_opacity(css.opacity());
    paint_box(&painter, rect, &css, look);
    // The spinner stands where the format icon will be
    let row = rect - main.inset();
    let spinner = Css::new(&[&VD_SPINNER]);
    paint_spinner(ui, &painter, look, in_row(row, row.left(), spinner.size()), &spinner);
    // Its name, where the name of a document stands
    let left = row.left() + spinner.width() + main.gap();
    let galley = layout_text(ui, &css, look, name, (row.right() - left).max(0.0), Some(1));
    paint_text(&painter, in_row(row, left, galley.size()).min, galley);
    if tooltip_is_due(ui, &response) {
        render_tooltip(look, &response, &title, None);
    }
}

/// A ring with a coloured quarter that goes round; with reduced motion it stands still.
fn paint_spinner(ui: &Ui, painter: &Painter, look: Look, rect: Rect, css: &Css) {
    let Some(line) = css.border() else { return };
    let turn = f64::from(SPIN_MS) / MS_PER_S;
    let now = if look.reduced_motion { 0.0 } else { ui.input(|input| input.time) };
    let turned = (now.rem_euclid(turn) / turn) as f32;
    // The ring lies inside its box
    let radius = (rect.width() - line.width) / 2.0;
    let color: Color32 = super::css::color(Some(line.paint), look);
    painter.circle_stroke(rect.center(), radius, Stroke::new(line.width, color));
    // The quarter around the top, in steps too short to be seen as corners
    let arc = (0..=SPIN_ARC_STEPS).map(|step| {
        let along = f32::from(step) / f32::from(SPIN_ARC_STEPS) * SPIN_PART - SPIN_PART / 2.0;
        let angle = (turned + along) * TAU;
        rect.center() + vec2(angle.sin(), -angle.cos()) * radius
    });
    painter.add(Shape::line(arc.collect(), Stroke::new(line.width, css.top_color(look))));
    // Nothing else asks for the next frame of the turn
    if !look.reduced_motion {
        ui.ctx().request_repaint_after_secs((f64::from(SPIN_FRAME_MS) / MS_PER_S) as f32);
    }
}

fn render_add(ui: &mut Ui, look: Look, out: &mut Vec<DocumentTabsEvent>) {
    let button = IconButton::new("tab-add", IconName::Plus, t("ui.tabs.add", &[])).shortcut("Ctrl+T");
    // A round pill on the canvas, like the tabs
    let place = IconButtonPlace {
        css: Css::new(&[&VD_ICONBTN, &VD_TABSTRIP_ICONBTN]),
        hover: Css::new(&[&VD_TABSTRIP_ICONBTN_HOVER]),
        icon: Css::new(&[&VD_ICON, &VD_TABSTRIP_ICON]).width(),
    };
    // The caller shows the file picker
    if render_icon_button_on(ui, look, &button, Some(&place)).clicked() {
        out.push(DocumentTabsEvent::Add);
    }
}
