//! The cell bar of a sheet (port of `CellBar` in `$SRC` `components/bars.tsx`): the address, which opens Go to, and the
//! formula in a field that can be read, selected and copied but never changed.

use eframe::egui::accesskit::{self, Role};
use eframe::egui::scroll_area::ScrollBarVisibility;
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    Align, CursorIcon, Frame, Id, Layout, Margin, Rect, ScrollArea, Sense, TextBuffer, TextEdit, Ui, UiBuilder, vec2,
};
use vd_grid_view::formula_text::clip_formula_text;
use vd_kernel::i18n::t;

use super::button::{render_tooltip, tooltip_is_due};
use super::css::{Css, font_id};
use super::draw::{
    control, describe, id_of, in_row, layout_line, note, paint_box, paint_focus_ring, paint_text, text_format,
};
use super::layout::{BarNode, bar, split};
use super::{Look, TestId};
use crate::icons::{IconName, paint};
use crate::repaint::{Reason, repaint};
use crate::style::app::{FORMULA_GRIP, ICON_SMALL};
use crate::style::{
    VD_CELLBAR, VD_CELLBAR_ADDR, VD_CELLBAR_FORMULA, VD_CELLBAR_FX, VD_CELLBAR_IS_OPEN,
    VD_CELLBAR_IS_OPEN_CELLBAR_FORMULA, VD_CELLBAR_RO, VD_CELLBAR_TOGGLE, VD_CELLBAR_TOGGLE_HOVER,
};

/// The current cell.
#[derive(Debug, Clone, Copy)]
pub struct CellBar<'a> {
    pub address: &'a str,
    /// The formula, or the value of a cell without one
    pub formula: &'a str,
    /// Below 768 px the words "read-only" are left out
    pub phone: bool,
}

/// Whether the text is open over several lines, and how high it was dragged. It stays while the cell changes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Open {
    open: bool,
    height: f32,
}

impl Open {
    /// Closed it is one row; open it grows with the text field.
    fn bar_height(self, css: &Css) -> f32 {
        if self.open { self.height + css.inset().sum().y } else { Css::new(&[&VD_CELLBAR]).height() }
    }

    fn field_height(self) -> f32 {
        if self.open { self.height } else { formula_css(false).height() }
    }

    /// Closed the text runs on to the right; open it wraps and breaks long words.
    fn line_width(self, width: f32) -> f32 {
        if self.open { width } else { f32::INFINITY }
    }

    fn scroll_bars(self) -> ScrollBarVisibility {
        if self.open { ScrollBarVisibility::VisibleWhenNeeded } else { ScrollBarVisibility::AlwaysHidden }
    }
}

/// Keeps what changed, for the whole sheet and not for the cell.
fn keep_open(ui: &Ui, kept: Id, before: Open, next: Open) {
    if next != before {
        // The bar has another height in the next frame
        ui.data_mut(|data| data.insert_temp(kept, next));
        repaint(ui.ctx(), Reason::Changed);
    }
}

fn formula_css(open: bool) -> Css {
    Css::new(&[&VD_CELLBAR_FORMULA]).when(open, &VD_CELLBAR_IS_OPEN_CELLBAR_FORMULA)
}

/// The bar; true when the address was clicked, which is to open Go to.
pub fn render_cell_bar(ui: &mut Ui, look: Look, cell: &CellBar<'_>) -> bool {
    let kept = ui.scope_id().with("cell-bar-open");
    let start = Open { open: false, height: formula_css(true).height() };
    let state = ui.data(|data| data.get_temp::<Open>(kept)).unwrap_or(start);
    let css = Css::new(&[&VD_CELLBAR]).when(state.open, &VD_CELLBAR_IS_OPEN);
    let node = BarNode { test_id: "cell-bar", role: Role::Group, name: "" };
    let ((go_to, toggled), rect) = bar(ui, &css, look, &node, state.bar_height(&css), |ui| {
        // The text gets what the toggle at the right leaves
        split(ui, "tools", |ui| render_cell(ui, look, cell, &state), |ui| render_end(ui, look, cell.phone, state.open))
    });
    // Only the open bar has an edge to drag
    let height = drag_height(ui, rect, &state);
    keep_open(ui, kept, state, Open { open: state.open != toggled, height });
    go_to
}

/// The lower edge of the open bar follows the pointer, as the grip of a text area does.
fn drag_height(ui: &Ui, bar: Rect, state: &Open) -> f32 {
    if !state.open {
        return state.height;
    }
    // A strip along the edge, as wide as the bar
    let grip = bar.with_min_y(bar.bottom() - FORMULA_GRIP);
    let response = ui.interact(grip, ui.scope_id().with("cell-formula-grip"), Sense::drag());
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
    }
    // Reckoned from where the pointer is, not from its steps: the press itself may come with one
    let pointer = response.interact_pointer_pos().filter(|_| response.dragged());
    let height = pointer.map_or(state.height, |pointer| state.height + pointer.y - grip.center().y);
    // One line at least, and never more than half of the window
    let (least, most) = (formula_css(false).height(), ui.ctx().content_rect().height() / 2.0);
    height.clamp(least, most.max(least))
}

/// The line of the address and the tools: in the middle of the closed bar, the first one of the open bar.
fn first_line(ui: &Ui, open: bool) -> Rect {
    let room = ui.available_rect_before_wrap();
    let height = formula_css(false).height().min(room.height());
    if open { room.with_max_y(room.top() + height) } else { in_row(room, room.left(), vec2(room.width(), height)) }
}

/// Address, "fx" and the text.
fn render_cell(ui: &mut Ui, look: Look, cell: &CellBar<'_>, state: &Open) -> bool {
    let gap = ui.spacing().item_spacing.x;
    let line = first_line(ui, state.open);
    let css = Css::new(&[&VD_CELLBAR_ADDR]);
    let address = in_row(line, line.left(), css.size());
    let clicked = render_address(ui, look, address, cell.address);
    // The mark says what the text after it is
    let fx = Css::new(&[&VD_CELLBAR_FX]);
    let galley = layout_line(ui, &fx, look, "fx");
    let place = in_row(line, address.right() + gap, galley.size());
    paint_text(ui.painter(), place.min, galley);
    // The text gets what is left
    let room = ui.available_rect_before_wrap();
    let left = (place.right() + gap).min(room.right());
    let field = Rect::from_min_max(eframe::egui::pos2(left, line.top()), eframe::egui::pos2(room.right(), line.top()));
    render_formula(ui, look, field.with_max_y(line.top() + state.field_height()), cell.formula, *state);
    clicked
}

fn render_address(ui: &Ui, look: Look, rect: Rect, address: &str) -> bool {
    let css = Css::new(&[&VD_CELLBAR_ADDR]);
    let response = control(ui, rect, &TestId::from("cell-address"), Role::Button, &t("ui.cell.address", &[]), true);
    // The address is what it shows, not what it is called
    describe(ui, response.id, |node| node.set_value(address));
    paint_box(ui.painter(), rect, &css, look);
    let row = rect - css.inset();
    let galley = layout_line(ui, &css, look, address);
    // The chevron follows the address, as text does
    let chevron = row.left() + galley.size().x + css.gap();
    let clipped = ui.painter().with_clip_rect(row.intersect(ui.clip_rect()));
    paint_text(&clipped, in_row(row, row.left(), galley.size()).min, galley);
    paint(&clipped, in_row(row, chevron, vec2(ICON_SMALL, ICON_SMALL)), ICON_SMALL, css.ink(look), IconName::Down);
    paint_focus_ring(ui, &response, &css, look);
    response.clicked()
}

/// The text in a field with a caret. The buffer is a `&str`, so `egui` has no way to change it: typing, pasting and
/// cutting do nothing, moving, selecting and copying work.
fn render_formula(ui: &mut Ui, look: Look, rect: Rect, formula: &str, state: Open) {
    let css = formula_css(state.open);
    paint_box(ui.painter(), rect, &css, look);
    let mut shown = clip_formula_text(formula);
    let id = id_of(ui, &TestId::from("cell-formula"));
    // The font of the design, and lines as wide as the field or without an end
    let mut layouter = |ui: &Ui, text: &dyn TextBuffer, width: f32| {
        let mut job = LayoutJob::single_section(text.as_str().to_owned(), text_format(&css, look));
        job.wrap.max_width = state.line_width(width);
        ui.painter().layout_job(job)
    };
    let inside = rect - css.inset();
    // What scrolls stays inside the field
    let mut child = ui.new_child(UiBuilder::new().max_rect(inside).layout(Layout::top_down(Align::LEFT)));
    child.set_clip_rect(inside.intersect(ui.clip_rect()));
    let bars = state.scroll_bars();
    // The caret scrolls the text along, and so does the wheel
    ScrollArea::both().id_salt(id).auto_shrink(false).scroll_bar_visibility(bars).content_margin(Margin::ZERO).show(
        &mut child,
        |ui| {
            // The field itself is drawn by the box above
            let edit = TextEdit::multiline(&mut shown)
                .id(id)
                .font(font_id(css.font()))
                .frame(Frame::NONE)
                .desired_rows(1)
                .desired_width(inside.width())
                .layouter(&mut layouter);
            ui.add(edit)
        },
    );
    describe_formula(ui, id, inside);
    if ui.memory(|memory| memory.has_focus(id)) {
        render_formula_focus(ui, look, rect, &css);
    }
}

/// `egui` wrote the text into the node; name, test id and "read-only" are added. Its place is the part in view: the text
/// itself can be wider than the window.
fn describe_formula(ui: &Ui, id: Id, inside: Rect) {
    describe(ui, id, |node| {
        // The test id of `$SRC`
        node.set_author_id("cell-formula");
        node.set_label(t("ui.cell.formula", &[]));
        node.set_read_only();
        // In points, as `egui` writes the place of every widget
        let (min, max) = (inside.min, inside.max);
        node.set_bounds(accesskit::Rect { x0: min.x.into(), y0: min.y.into(), x1: max.x.into(), y1: max.y.into() });
    });
}

fn render_formula_focus(ui: &Ui, look: Look, rect: Rect, css: &Css) {
    super::field::render_field_focus(ui, look, rect, css);
}

/// The key of what a click on the toggle does.
fn toggle_key(open: bool) -> (&'static str, IconName) {
    if open { ("ui.cell.collapse", IconName::Up) } else { ("ui.cell.expand", IconName::Down) }
}

/// The toggle and the words "read-only"; true when the toggle was clicked.
fn render_end(ui: &mut Ui, look: Look, phone: bool, open: bool) -> bool {
    let line = first_line(ui, open);
    let (key, icon) = toggle_key(open);
    let label = t(key, &[]);
    // On the first line, also while the text is open
    let resting = Css::new(&[&VD_CELLBAR_TOGGLE]);
    let rect = in_row(line, line.left(), resting.size());
    ui.advance_cursor_after_rect(rect);
    let response = control(ui, rect, &TestId::from("cell-formula-toggle"), Role::Button, &label, true);
    describe(ui, response.id, |node| node.set_expanded(open));
    // Box, arrow, focus ring
    let css = resting.when(response.hovered(), &VD_CELLBAR_TOGGLE_HOVER);
    paint_box(ui.painter(), rect, &css, look);
    paint(ui.painter(), rect, ICON_SMALL, css.ink(look), icon);
    paint_focus_ring(ui, &response, &css, look);
    if tooltip_is_due(ui, &response) {
        render_tooltip(look, &response, &label, None);
    }
    // A phone has no room for the words
    if !phone {
        render_read_only(ui, look, line);
    }
    response.clicked()
}

fn render_read_only(ui: &mut Ui, look: Look, line: Rect) {
    let css = Css::new(&[&VD_CELLBAR_RO]);
    // Said in words: the field looks like one that can be changed
    let text = t("ui.cell.read-only", &[]);
    let galley = layout_line(ui, &css, look, &text);
    let left = ui.available_rect_before_wrap().left();
    // Beside the toggle, on the first line
    let rect = in_row(line, left, galley.size());
    ui.advance_cursor_after_rect(rect);
    paint_text(ui.painter(), rect.min, galley);
    note(ui, rect, &TestId::from("cell-read-only"), Role::Label, &text);
}
