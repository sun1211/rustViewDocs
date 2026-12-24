//! How the parts of a bar and of a screen find their places. CSS lays a row out from its right edge or its middle, which
//! `egui` can only do once it knows how large the parts are: they are measured, and drawn again when that has changed.

use eframe::egui::accesskit::Role;
use eframe::egui::{Align, Id, Layout, Rect, Ui, UiBuilder, Vec2, pos2, vec2};

use super::css::Css;
use super::draw::{note, paint_box};
use super::{Look, TestId};
use crate::theme::DEVICE_PIXEL;

/// The size a part had when it was last drawn.
pub(super) fn known_size(ui: &Ui, id: Id) -> Vec2 {
    ui.data(|data| data.get_temp(id)).unwrap_or_default()
}

/// Keeps the size of a part. When it has changed the frame is laid out again, so nobody sees the wrong place.
pub(super) fn keep_size(ui: &Ui, id: Id, size: Vec2) {
    let changed = (known_size(ui, id) - size).abs().max_elem() >= DEVICE_PIXEL / 2.0;
    // Less than half a pixel is rounding
    if changed {
        ui.data_mut(|data| data.insert_temp(id, size));
        ui.ctx().request_discard("a part of a row has another size");
    }
}

/// A child in `rect` whose parts stand in one row, centred in its height.
pub(super) fn row_in(rect: Rect) -> UiBuilder {
    UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center))
}

/// Test id, role and name of a bar.
pub(super) struct BarNode<'a> {
    pub test_id: &'a str,
    pub role: Role,
    pub name: &'a str,
}

/// A bar over the whole width with the margins of its rule; its parts stand in one row. Answers the box as well.
pub(super) fn bar<R>(
    ui: &mut Ui,
    css: &Css,
    look: Look,
    node: &BarNode<'_>,
    height: f32,
    content: impl FnOnce(&mut Ui) -> R,
) -> (R, Rect) {
    let [top, right, bottom, left] = css.margin();
    let size = vec2(ui.available_width(), height + top + bottom);
    let (outer, _) = ui.allocate_exact_size(size, eframe::egui::Sense::hover());
    // `egui` leaves a gap after everything, and here the margins are all there is
    ui.add_space(-ui.spacing().item_spacing.y);
    // The margins belong to the bar, so its neighbours keep their distance
    let rect = Rect::from_min_max(outer.min + vec2(left, top), outer.max - vec2(right, bottom));
    // The box first, the parts lie on it
    paint_box(ui.painter(), rect, css, look);
    note(ui, rect, &TestId::from(node.test_id.to_owned()), node.role, node.name);
    // Under its own name: what it measures must not meet another bar
    let mut parts = ui.new_child(row_in(rect - css.inset()).id_salt(node.test_id));
    parts.spacing_mut().item_spacing = vec2(css.gap(), 0.0);
    (content(&mut parts), rect)
}

/// Splits the rest of a row: `start` at the left with what `end` leaves, `end` at the right edge with the width it
/// needs. `name` tells two splits in one parent apart.
pub(super) fn split<L, R>(
    ui: &mut Ui,
    name: &'static str,
    start: impl FnOnce(&mut Ui) -> L,
    end: impl FnOnce(&mut Ui) -> R,
) -> (L, R) {
    let id = ui.scope_id().with(name);
    let room = ui.available_rect_before_wrap();
    // The end is never pushed out; the start is what gets short
    let middle = (room.right() - known_size(ui, id).x).max(room.left());
    let before = (middle - ui.spacing().item_spacing.x).max(room.left());
    let started = start(&mut ui.new_child(row_in(room.with_max_x(before))));
    let mut last = ui.new_child(row_in(room.with_min_x(middle)));
    let ended = end(&mut last);
    // Drawn in reading order, so Tab goes from left to right
    keep_size(ui, id, last.min_rect().size());
    (started, ended)
}

/// Draws `rest` after a part that gives way to it. The part gets the width that is left, at most `most`.
pub(super) fn give_way<L, R>(
    ui: &mut Ui,
    name: &'static str,
    most: f32,
    part: impl FnOnce(&mut Ui, f32) -> L,
    rest: impl FnOnce(&mut Ui) -> R,
) -> (L, R) {
    let id = ui.scope_id().with(name);
    let room = ui.available_width() - known_size(ui, id).x - ui.spacing().item_spacing.x;
    // Last frame tells how much the others need
    let given = part(ui, room.clamp(0.0, most.max(0.0)));
    // What follows starts right after it
    let mut after = ui.new_child(row_in(ui.available_rect_before_wrap()));
    let drawn = rest(&mut after);
    keep_size(ui, id, after.min_rect().size());
    (given, drawn)
}

/// A column in the middle of `room`, its parts centred and `gap` apart. One that is too high starts at the top.
pub(super) fn centred_column<R>(
    ui: &mut Ui,
    name: &'static str,
    room: Rect,
    gap: f32,
    content: impl FnOnce(&mut Ui) -> R,
) -> R {
    let id = ui.scope_id().with(name);
    let top = room.center().y - known_size(ui, id).y / 2.0;
    let place = Rect::from_min_max(pos2(room.left(), top.max(room.top())), room.max);
    let mut column = ui.new_child(UiBuilder::new().max_rect(place).layout(Layout::top_down(Align::Center)));
    column.spacing_mut().item_spacing = vec2(0.0, gap);
    let drawn = content(&mut column);
    // Only the height decides where it starts
    let used = column.min_rect();
    keep_size(ui, id, vec2(0.0, used.height()));
    // The parent scrolls when it does not fit
    ui.advance_cursor_after_rect(used.union(Rect::from_min_size(room.min, vec2(room.width(), 0.0))));
    drawn
}
