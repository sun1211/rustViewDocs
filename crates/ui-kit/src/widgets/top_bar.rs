//! The top bar (port of `$SRC` `components/top-bar.tsx`): one row for every format. What a format or a width does not
//! show is left out by the caller with `None`.

use eframe::egui::accesskit::Role;
use eframe::egui::{Sense, Ui, vec2};
use vd_contracts::DocumentKind;
use vd_kernel::i18n::t;
use vd_viewer_model::fit::FitMode;
use vd_viewer_model::more_items::{MoreAction, MoreItem};

use super::button::render_button_as;
use super::css::Css;
use super::draw::{paint_box, render_text};
use super::layout::{BarNode, bar, split};
use super::{
    Button, FileChip, IconButton, Look, Pager, PagerEvent, TestId, Zoom, ZoomEvent, close_popover, popover_is_open,
    render_file_chip, render_fit_dropdown, render_icon_button, render_more_menu, render_page_input, render_popover,
    render_zoom,
};
use crate::icons::IconName;
use crate::style::app::{VD_BAR_PHONE, VD_HOME_NAME, VD_PRESENT, VD_TOPBAR_FILE};
use crate::style::{VD_SEP, VD_TOPBAR};
use crate::theme::Breakpoint;

/// The top bar of an open document.
#[derive(Clone, Copy)]
pub struct TopBar<'a> {
    pub kind: DocumentKind,
    pub name: &'a str,
    /// Below 768 px: only the essentials, full width and flat
    pub phone: bool,
    pub sidebar_open: bool,
    pub search_open: bool,
    /// None for a sheet
    pub pager: Option<Pager<'a>>,
    /// None on a phone
    pub zoom: Option<&'a Zoom>,
    /// Only for pages and slides on a wide window; a narrower one has the choices in the zoom menu
    pub fit: Option<FitMode>,
    pub can_fullscreen: bool,
    pub more: &'a [MoreItem],
}

/// What the user did.
#[derive(Debug, Clone, PartialEq)]
pub enum TopBarEvent {
    ToggleSidebar,
    /// The file name, which opens the document properties
    File,
    Pager(PagerEvent),
    Zoom(ZoomEvent),
    Search,
    Fullscreen,
    Present,
    More(MoreAction),
}

/// The tool at the right that fills the screen.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fill {
    None,
    Fullscreen,
    Present,
}

/// A presentation has "Present", the others full screen, a phone neither.
fn fill_tool(top: &TopBar<'_>) -> Fill {
    // A phone has the whole screen anyway
    match (top.phone, top.kind) {
        (true, _) => Fill::None,
        (false, DocumentKind::Slides) => Fill::Present,
        (false, _) if top.can_fullscreen => Fill::Fullscreen,
        (false, _) => Fill::None,
    }
}

/// Sidebar button and file name at the left; pages, zoom, search, full screen and the menu at the right.
pub fn render_top_bar(ui: &mut Ui, look: Look, top: &TopBar<'_>, out: &mut Vec<TopBarEvent>) {
    let css = Css::new(&[&VD_TOPBAR]).when(top.phone, &VD_BAR_PHONE);
    let node = BarNode { test_id: "top-bar", role: Role::Banner, name: "" };
    // Both ends report on their own, in the order they are drawn
    let ((left, right), _) = bar(ui, &css, look, &node, css.height(), |ui| {
        split(ui, "tools", |ui| render_document(ui, look, top), |ui| render_tools(ui, look, top))
    });
    // Left to right
    out.extend(left);
    out.extend(right);
}

/// The bar of the home screen: the name of the app. There is no document, so there are no tools.
pub fn render_home_bar(ui: &mut Ui, look: Look) {
    // Flat and over the full width on a phone
    let is_phone = Breakpoint::of(ui.available_width()) == Breakpoint::Phone;
    let css = Css::new(&[&VD_TOPBAR]).when(is_phone, &VD_BAR_PHONE);
    let node = BarNode { test_id: "home-bar", role: Role::Banner, name: "" };
    bar(ui, &css, look, &node, css.height(), |ui| {
        let name = Css::new(&[&VD_HOME_NAME]);
        // Its own space, after that of the bar
        ui.add_space(name.inset().leftf());
        render_text(ui, &name, look, &t("ui.app-name", &[]), &TestId::from("app-name"));
    });
}

fn render_document(ui: &mut Ui, look: Look, top: &TopBar<'_>) -> Vec<TopBarEvent> {
    let toggle = IconButton {
        active: Some(top.sidebar_open),
        ..IconButton::new("sidebar-toggle", IconName::Menu, t("ui.sidebar-toggle", &[])).shortcut("F4")
    };
    let toggled = render_icon_button(ui, look, &toggle).clicked();
    // A long name is cut before it pushes the tools away
    let window = ui.ctx().content_rect().width();
    let width = Css::new(&[&VD_TOPBAR_FILE]).max_width_in(window).min(ui.available_width());
    let chip = FileChip { kind: top.kind, name: top.name.to_owned(), compact: top.phone };
    let file = render_file_chip(ui, look, &chip, width).clicked();
    // One click at most is of this frame
    let events = [(toggled, TopBarEvent::ToggleSidebar), (file, TopBarEvent::File)];
    events.into_iter().filter(|(clicked, _)| *clicked).map(|(_, event)| event).collect()
}

fn render_tools(ui: &mut Ui, look: Look, top: &TopBar<'_>) -> Vec<TopBarEvent> {
    let mut paged = Vec::new();
    if let Some(pager) = &top.pager {
        render_page_input(ui, look, pager, &mut paged);
    }
    let mut zoomed = Vec::new();
    // A phone has no zoom control
    if let Some(zoom) = top.zoom {
        render_zoom_group(ui, look, zoom, top.fit, &mut zoomed);
    }
    // Search is on every layout
    let search = IconButton {
        active: Some(top.search_open),
        ..IconButton::new("search-toggle", IconName::Search, t("ui.search.label", &[])).shortcut("Ctrl+F")
    };
    let searched = render_icon_button(ui, look, &search).clicked().then_some(TopBarEvent::Search);
    let filled = render_fill(ui, look, fill_tool(top));
    let more = render_more(ui, look, top.more);
    // In the order of the bar
    let events = paged.into_iter().map(TopBarEvent::Pager).chain(zoomed.into_iter().map(TopBarEvent::Zoom));
    events.chain(searched).chain(filled).chain(more.into_iter().map(TopBarEvent::More)).collect()
}

/// A line, the zoom control and, where there is room, the fit menu.
fn render_zoom_group(ui: &mut Ui, look: Look, zoom: &Zoom, fit: Option<FitMode>, out: &mut Vec<ZoomEvent>) {
    let css = Css::new(&[&VD_SEP]);
    let [_, right, _, left] = css.margin();
    let (place, _) = ui.allocate_exact_size(css.size() + vec2(left + right, 0.0), Sense::hover());
    // The line sets the page controls apart from the zoom
    let line = place.with_min_x(place.left() + left).with_max_x(place.right() - right);
    paint_box(ui.painter(), line, &css, look);
    render_zoom(ui, look, zoom, out);
    // A narrower window has the choices in the zoom menu
    if let Some(fit) = fit {
        render_fit_dropdown(ui, look, fit, out);
    }
}

fn render_fill(ui: &mut Ui, look: Look, fill: Fill) -> Option<TopBarEvent> {
    // One of three, never two
    match fill {
        Fill::None => render_no_fill(),
        Fill::Fullscreen => render_fullscreen(ui, look),
        Fill::Present => render_present(ui, look),
    }
}

/// Nothing stands there.
fn render_no_fill() -> Option<TopBarEvent> {
    None
}

fn render_fullscreen(ui: &mut Ui, look: Look) -> Option<TopBarEvent> {
    let button = IconButton::new("fullscreen-button", IconName::Full, t("ui.fullscreen", &[])).shortcut("F11");
    render_icon_button(ui, look, &button).clicked().then_some(TopBarEvent::Fullscreen)
}

fn render_present(ui: &mut Ui, look: Look) -> Option<TopBarEvent> {
    let css = Css::new(&[&VD_PRESENT]);
    let [_, right, _, left] = css.margin();
    let button =
        Button { test_id: TestId::from("present-button"), label: t("ui.present", &[]), primary: true, enabled: true };
    // The one primary button of the bar has more air around it
    ui.add_space(left);
    let clicked = render_button_as(ui, look, &button, Some(IconName::Play), css.height()).clicked();
    // The same air on its other side
    ui.add_space(right);
    clicked.then_some(TopBarEvent::Present)
}

/// The button of the overflow menu, and the menu while it is open. Choosing an item closes it.
fn render_more(ui: &mut Ui, look: Look, items: &[MoreItem]) -> Vec<MoreAction> {
    let id = TestId::from("more-button");
    let open = popover_is_open(ui.ctx(), &id);
    let button = IconButton {
        active: Some(open),
        expanded: Some(open),
        ..IconButton::new(id.clone(), IconName::More, t("ui.more", &[]))
    };
    // It stays pressed while its menu is open
    let trigger = render_icon_button(ui, look, &button);
    let mut chosen = Vec::new();
    render_popover(&trigger, &id, false, |ui| render_more_menu(ui, look, items, &mut chosen));
    // The menu has done its work
    chosen.iter().for_each(|_| close_popover(ui.ctx(), &id));
    chosen
}
