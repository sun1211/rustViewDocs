//! The scrolling room of a sheet (`$SRC` `viewers/sheet-viewer.tsx`): bars, focus and the note of a cell. The picture inside
//! stays where it is and is drawn anew for each place, so a sheet of a million rows costs as much as a small one.

use eframe::egui::accesskit::Role;
use eframe::egui::scroll_area::{DragScroll, ScrollSource};
use eframe::egui::{Area, Context, Id, Margin, Order, Pos2, Rect, Response, ScrollArea, Sense, Ui, Vec2, vec2};
use vd_kernel::i18n::t;

use crate::paged_list::show_bars_in_gutter;
use crate::style::app::{NOTE_OFFSET, SCROLL_GUTTER, VD_SHEETNOTE};
use crate::widgets::css::Css;
use crate::widgets::draw::{announce, describe, id_of, layout_text, paint_box, paint_text};
use crate::widgets::{Look, TestId};

/// What scrolls, in points.
#[derive(Debug, Clone, Copy)]
pub struct GridArea<'a> {
    /// The document; each one keeps its own scroll place.
    pub document: &'a str,
    /// The size of the whole sheet with its headings.
    pub content: Vec2,
    /// The place to be at from this frame on.
    pub scroll_to: Option<Vec2>,
}

/// The room without the bars, where the grid is drawn, and what the pointer does there.
#[derive(Debug, Clone)]
pub struct GridShown {
    pub response: Response,
    /// How far the sheet is scrolled.
    pub offset: Vec2,
}

/// The room for the grid in a window part of size `outer`. A bar is only there for what does not fit, and one bar can make
/// the other necessary.
pub fn grid_room(outer: Vec2, content: Vec2) -> Vec2 {
    let is_wide = |room: f32| content.x > room;
    let is_high = |room: f32| content.y > room;
    // Each bar takes its strip from the other direction
    let bar = |is_there: bool| if is_there { SCROLL_GUTTER } else { 0.0 };
    let below = is_wide(outer.x) || (is_high(outer.y) && is_wide(outer.x - SCROLL_GUTTER));
    let beside = is_high(outer.y - bar(below));
    (outer - vec2(bar(beside), bar(below))).max(Vec2::ZERO)
}

/// The grid over all the room there is. `paint` draws the part at an offset into a rectangle.
pub fn render_grid_area(ui: &mut Ui, area: &GridArea<'_>, paint: impl FnOnce(&mut Ui, Rect, Vec2)) -> GridShown {
    let outer = ui.available_rect_before_wrap();
    let room = grid_room(outer.size(), area.content);
    let canvas = Rect::from_min_size(outer.min, room);
    let test_id = TestId::from("sheet-scroll");
    let id = id_of(ui, &test_id).with(area.document);
    // Not past the end: `egui` would show the empty space for one frame
    let last = (area.content - room).max(Vec2::ZERO);
    let style = ui.style().clone();
    show_bars_in_gutter(ui);
    // A drag selects cells, also on a touch screen
    let source = ScrollSource { drag: DragScroll::Never, ..ScrollSource::default() };
    let scroll = ScrollArea::both().id_salt(id).auto_shrink(false).content_margin(Margin::ZERO).scroll_source(source);
    let scroll = area.scroll_to.into_iter().fold(scroll, |scroll, place| {
        // At most as far as the last cell
        scroll.scroll_offset(place.min(last).max(Vec2::ZERO))
    });
    let shown = scroll.show_viewport(ui, |ui, view| {
        // Nothing in here is laid out: the content only has its size
        ui.set_min_size(area.content + (outer.size() - room));
        // Below the bars, which come later and so get their clicks
        let response = ui.interact(canvas, id, Sense::click_and_drag());
        paint(ui, canvas, view.min.to_vec2());
        response
    });
    ui.set_style(style);
    let response = shown.inner;
    announce(ui, &response, &test_id, Role::Grid, &t("ui.sheet.grid", &[]), true);
    // How far it can go, for a screen reader and for the tests
    describe(ui, response.id, |node| {
        node.set_scroll_y(f64::from(shown.state.clamped_offset().y));
        node.set_scroll_y_max(f64::from(last.y));
    });
    follow_focus(ui, &response);
    GridShown { response, offset: shown.state.clamped_offset() }
}

/// A click gives the grid the keys, as in a browser.
fn follow_focus(ui: &Ui, response: &Response) {
    // At the press: the keys may come before the button is up. A fast click has both in one frame
    let is_pressed = ui.input(|input| input.pointer.any_pressed());
    if is_pressed && (response.is_pointer_button_down_on() || response.clicked()) {
        response.request_focus();
    }
}

/// The comment of a cell, next to the pointer. It takes no clicks.
pub fn render_sheet_note(ctx: &Context, look: Look, pointer: Pos2, text: &str) {
    let css = Css::new(&[&VD_SHEETNOTE]);
    let test_id = TestId::from("sheet-note");
    let area = Area::new(Id::unique("sheet-note")).order(Order::Tooltip).fixed_pos(pointer + Vec2::splat(NOTE_OFFSET));
    // Near the edge of the window it moves inside
    area.interactable(false).fade_in(false).show(ctx, |ui| {
        // As wide as its text, up to a limit
        let inset = css.inset();
        let galley = layout_text(ui, &css, look, text, css.max_width_in(f32::INFINITY) - inset.sum().x, None);
        let (rect, response) = ui.allocate_exact_size(galley.size() + inset.sum(), Sense::hover());
        paint_box(ui.painter(), rect, &css, look);
        paint_text(ui.painter(), (rect - inset).min, galley);
        announce(ui, &response, &test_id, Role::Tooltip, text, true);
    });
}
