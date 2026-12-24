//! The places of a document screen (port of `$SRC` `components/viewer-shell.tsx`): the bars on top, the sidebar beside the
//! page or over it, what floats over both, and the status bar below. The page scrolls; what is around it never does.

use eframe::egui::accesskit::Role;
use eframe::egui::{Align2, Area, Context, Id, Order, Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2};

use super::css::Css;
use super::draw::{announce, paint_box};
use super::layout::{keep_size, known_size};
use super::{
    GoTo, GoToEvent, Look, NotesPanel, Sidebar, SidebarContent, SidebarTab, StatusBar, TestId, render_go_to,
    render_notes, render_page_indicator, render_sidebar, render_status_bar, sidebar_width,
};
use crate::style::app::{GOTO_TOP, PAGE_INDICATOR_BOTTOM};
use crate::style::{VD_DRAWERSCRIM, VD_POPOVER, VD_SHEETTABS, VD_STATUSBAR};

/// What the user did in the body, and where it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyShown<S> {
    /// The room of the sidebar and the page together.
    pub room: Rect,
    /// The tab of the sidebar that was chosen.
    pub tab: Option<SidebarTab>,
    /// What the content of the sidebar answered; `None` without a sidebar.
    pub sidebar: Option<S>,
    /// A click beside the drawer, which closes it.
    pub dismissed: bool,
}

/// A child over `rect` without gaps between its parts.
fn child_in(ui: &mut Ui, rect: Rect) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
    // What scrolls in one part never shows in another
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child.spacing_mut().item_spacing = Vec2::ZERO;
    child
}

/// All the room that is left: `body`, and below it the status bar. The bars above are drawn before.
pub fn render_viewer_shell<R>(
    ui: &mut Ui,
    look: Look,
    status: Option<&StatusBar<'_>>,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let css = Css::new(&[&VD_STATUSBAR]);
    // The bar is as high as it is, the body takes the rest
    let height = status.map_or(0.0, |_| css.height() + css.margin_top() + css.margin_bottom());
    let room = ui.available_rect_before_wrap();
    let line = (room.bottom() - height).max(room.top());
    let shown = body(&mut child_in(ui, room.with_max_y(line)));
    // Last, so Tab reaches it after the page
    if let Some(status) = status {
        render_status_bar(&mut child_in(ui, room.with_min_y(line)), look, status);
    }
    shown
}

/// `body`, and the sheet tabs below it over the whole width.
pub fn render_above_sheet_tabs<R, T>(
    ui: &mut Ui,
    body: impl FnOnce(&mut Ui) -> R,
    tabs: impl FnOnce(&mut Ui) -> T,
) -> (R, T) {
    let room = ui.available_rect_before_wrap();
    let line = (room.bottom() - Css::new(&[&VD_SHEETTABS]).height()).max(room.top());
    // In reading order, so Tab goes from the cells to the tabs
    let shown = body(&mut child_in(ui, room.with_max_y(line)));
    (shown, tabs(&mut child_in(ui, room.with_min_y(line))))
}

/// `stage`, and the notes below it over the whole width. True when the heading of the notes was clicked.
pub fn render_above_notes(ui: &mut Ui, look: Look, notes: &NotesPanel<'_>, stage: impl FnOnce(&mut Ui)) -> bool {
    let room = ui.available_rect_before_wrap();
    // The notes are as high as their text, which is known once they are drawn
    let id = ui.scope_id().with("notes-height");
    let line = (room.bottom() - known_size(ui, id).y).max(room.top());
    stage(&mut child_in(ui, room.with_max_y(line)));
    // In reading order, so Tab goes from the slide to its notes
    let mut below = child_in(ui, room.with_min_y(line));
    let toggled = render_notes(&mut below, look, notes);
    keep_size(ui, id, vec2(0.0, below.min_rect().height()));
    toggled
}

/// The thumbnails scroll their own list, the outline is as high as it is.
fn content_of(sidebar: &Sidebar) -> SidebarContent {
    // Slides have thumbnails without a tab
    match sidebar.tab {
        Some(SidebarTab::Outline) => SidebarContent::Flows,
        Some(SidebarTab::Thumbs) | None => SidebarContent::Scrolls,
    }
}

/// The sidebar, if there is one, and the page.
pub fn render_viewer_body<S>(
    ui: &mut Ui,
    look: Look,
    sidebar: Option<&Sidebar>,
    side: impl FnOnce(&mut Ui) -> S,
    canvas: impl FnOnce(&mut Ui),
) -> BodyShown<S> {
    // One of three layouts
    match sidebar {
        None => render_canvas_alone(ui, canvas),
        Some(sidebar) if sidebar.drawer => render_drawer_over(ui, look, sidebar, side, canvas),
        Some(sidebar) => render_side_by_side(ui, look, sidebar, side, canvas),
    }
}

fn render_canvas_alone<S>(ui: &mut Ui, canvas: impl FnOnce(&mut Ui)) -> BodyShown<S> {
    let room = ui.available_rect_before_wrap();
    canvas(ui);
    BodyShown { room, tab: None, sidebar: None, dismissed: false }
}

fn render_side_by_side<S>(
    ui: &mut Ui,
    look: Look,
    sidebar: &Sidebar,
    side: impl FnOnce(&mut Ui) -> S,
    canvas: impl FnOnce(&mut Ui),
) -> BodyShown<S> {
    let room = ui.available_rect_before_wrap();
    let line = (room.left() + sidebar_width(sidebar)).min(room.right());
    // In reading order, so Tab goes from the sidebar to the page
    let mut left = child_in(ui, room.with_max_x(line));
    let (tab, shown) = render_sidebar(&mut left, look, sidebar, content_of(sidebar), side);
    canvas(&mut child_in(ui, room.with_min_x(line)));
    BodyShown { room, tab, sidebar: Some(shown), dismissed: false }
}

/// Below 1200 px the sidebar lies over the page, and a click beside it closes it.
fn render_drawer_over<S>(
    ui: &mut Ui,
    look: Look,
    sidebar: &Sidebar,
    side: impl FnOnce(&mut Ui) -> S,
    canvas: impl FnOnce(&mut Ui),
) -> BodyShown<S> {
    let room = ui.available_rect_before_wrap();
    canvas(ui);
    let test_id = TestId::from("drawer-scrim");
    // A layer of its own: neither clicks nor the wheel reach the page below
    let area = Area::new(Id::unique("drawer")).order(Order::Middle).fixed_pos(room.min).constrain(false).fade_in(false);
    let shown = area.show(ui.ctx(), |ui| {
        let (rect, scrim) = ui.allocate_exact_size(room.size(), Sense::click());
        paint_box(ui.painter(), rect, &Css::new(&[&VD_DRAWERSCRIM]), look);
        announce(ui, &scrim, &test_id, Role::GenericContainer, "", true);
        // On the scrim, over the whole height
        let card = rect.with_max_x((rect.left() + sidebar_width(sidebar)).min(rect.right()));
        let mut drawer = ui.new_child(UiBuilder::new().max_rect(card));
        (render_sidebar(&mut drawer, look, sidebar, content_of(sidebar), side), scrim.clicked())
    });
    let ((tab, sidebar), dismissed) = shown.inner;
    BodyShown { room, tab, sidebar: Some(sidebar), dismissed }
}

/// The go-to popover at the top of the body, in its middle.
pub fn render_go_to_over(ctx: &Context, look: Look, room: Rect, go_to: &GoTo<'_>) -> Option<GoToEvent> {
    let width = Css::new(&[&VD_POPOVER]).width();
    // Its width is known, so its place is right in the first frame
    let corner = pos2(room.center().x - width / 2.0, room.top() + GOTO_TOP);
    let area = Area::new(Id::unique("goto")).order(Order::Middle).fixed_pos(corner).fade_in(false);
    area.show(ctx, |ui| render_go_to(ui, look, go_to)).inner
}

/// The page number that floats over the page on a phone. It takes no clicks.
pub fn render_page_indicator_over(ctx: &Context, look: Look, room: Rect, page: u32, total: u32) {
    let at = pos2(room.center().x, room.bottom() - PAGE_INDICATOR_BOTTOM);
    let area = Area::new(Id::unique("page-indicator")).order(Order::Middle).pivot(Align2::CENTER_BOTTOM);
    // As wide as its text, which only `egui` knows
    let area = area.fixed_pos(at).interactable(false).fade_in(false);
    area.show(ctx, |ui| render_page_indicator(ui, look, page, total));
}
