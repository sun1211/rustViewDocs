//! What every widget is made of: boxes, text, icons, the focus ring, and the AccessKit node with the test id.

use std::sync::Arc;

use eframe::egui::accesskit::{Node, Role};
use eframe::egui::epaint::RoundedRect;
use eframe::egui::epaint::Shadow;
use eframe::egui::epaint::tessellator::path::rounded_rectangle;
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{
    Align, Color32, Context, CornerRadius, Event, Frame, Galley, Id, InnerResponse, Layout, Painter, Pos2, Rect,
    Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use super::css::{Css, font_id};
use super::{Look, TestId};
use crate::style::app::DASH_WIDTHS;
use crate::style::{Line, LineStyle};
use crate::theme::{DEVICE_PIXEL, FOCUS_RING_COLOR, FOCUS_RING_OFFSET, FOCUS_RING_WIDTH, MS_PER_S, TRANSITION_MS};

/// A rectangle moved to whole device pixels, so hairlines stay sharp at every scale.
pub(crate) fn snap(rect: Rect, scale: f32) -> Rect {
    let whole = |v: f32| (v * scale).round() / scale;
    Rect::from_min_max(pos2(whole(rect.min.x), whole(rect.min.y)), pos2(whole(rect.max.x), whole(rect.max.y)))
}

/// A border inside `rect`, a whole number of device pixels wide.
fn border(rect: Rect, radius: CornerRadius, line: Line, color: Color32, scale: f32) -> Shape {
    let width = (line.width * scale).floor().max(DEVICE_PIXEL) / scale;
    Shape::Rect(eframe::egui::epaint::RectShape::stroke(rect, radius, Stroke::new(width, color), StrokeKind::Inside))
}

/// The lines along the top and the bottom edge of a strip.
fn edge_shapes(rect: Rect, css: &Css, look: Look, scale: f32) -> impl Iterator<Item = Shape> {
    let [top, bottom] = css.edges();
    // Like a border: inside, and a whole number of device pixels
    let line = move |line: Line, place: fn(Rect, f32) -> Rect| {
        let width = (line.width * scale).floor().max(DEVICE_PIXEL) / scale;
        let color = super::css::color(Some(line.paint), look);
        Shape::rect_filled(place(rect, width), CornerRadius::ZERO, color)
    };
    // A line inside the box, at its edge
    let top = top.map(|found| line(found, |rect, width| rect.with_max_y(rect.top() + width)));
    let bottom = bottom.map(|found| line(found, |rect, width| rect.with_min_y(rect.bottom() - width)));
    top.into_iter().chain(bottom)
}

/// A dashed border inside `rect`, with the dashes of a browser.
fn dashed_border(rect: Rect, radius: CornerRadius, line: Line, color: Color32, scale: f32) -> Shape {
    let width = (line.width * scale).floor().max(DEVICE_PIXEL) / scale;
    // Along the middle of the line
    let mut path = Vec::new();
    let middle = rect.shrink(width / 2.0);
    rounded_rectangle(&mut path, RoundedRect::new(middle, radius));
    // Back to the first point, or one side would stay open
    path.extend(path.first().copied());
    let dash = width * DASH_WIDTHS;
    Shape::Vec(Shape::dashed_line(&path, Stroke::new(width, color), dash, dash))
}

/// The shadows, fill and border of a box.
pub(crate) fn box_shapes(rect: Rect, css: &Css, look: Look, scale: f32) -> Vec<Shape> {
    // Fill and border share the same whole pixels
    let rect = snap(rect, scale);
    let radius = css.radius(rect.height());
    // Back to front: shadows, fill, border
    let shadows = css.shadow().iter().map(|layer| {
        let shadow = Shadow {
            offset: [layer.x as i8, layer.y as i8],
            blur: layer.blur as u8,
            spread: 0,
            color: layer.color.color32(),
        };
        Shape::from(shadow.as_shape(rect, radius))
    });
    let fill = Shape::rect_filled(rect, radius, css.fill(look));
    let line = css.border().map(|line| {
        let color = super::css::color(Some(line.paint), look);
        // The drop zone alone is dashed
        match line.style {
            LineStyle::Dashed => dashed_border(rect, radius, line, color, scale),
            LineStyle::Solid => border(rect, radius, line, color, scale),
        }
    });
    shadows.chain([fill]).chain(line).chain(edge_shapes(rect, css, look, scale)).collect()
}

pub(crate) fn paint_box(painter: &Painter, rect: Rect, css: &Css, look: Look) {
    painter.extend(box_shapes(rect, css, look, painter.pixels_per_point()));
}

fn by_keyboard_id() -> Id {
    Id::unique("focus-by-keyboard")
}

/// Remembers whether the keyboard or the pointer was used last: `:focus-visible` shows the ring only to somebody who works
/// with keys. Called once per frame, before anything is drawn.
pub fn follow_input(ctx: &Context) {
    // A key with a modifier is a command, not a way to move the focus
    let by_keyboard = |event: &Event| match event {
        Event::Key { pressed: true, modifiers, .. } => (!modifiers.command && !modifiers.alt).then_some(true),
        Event::PointerButton { pressed: true, .. } => Some(false),
        _ => None,
    };
    let last = ctx.input(|input| input.events.iter().rev().find_map(by_keyboard));
    // Nobody has done anything when the window opens
    ctx.data_mut(|data| {
        let before = data.get_temp(by_keyboard_id()).unwrap_or(false);
        data.insert_temp(by_keyboard_id(), last.unwrap_or(before));
    });
}

/// The ring of the design's `:focus-visible`: outside the control, with a gap.
pub(crate) fn paint_focus_ring(ui: &Ui, response: &Response, css: &Css, look: Look) {
    // Only the control that takes the keys has one
    if !response.has_focus() {
        return;
    }
    // A window that does not follow the input shows it always
    if !ui.data(|data| data.get_temp(by_keyboard_id())).unwrap_or(true) {
        return;
    }
    let rect = snap(response.rect.expand(FOCUS_RING_OFFSET), ui.pixels_per_point());
    // The corners grow with the distance
    let radius = css.radius(response.rect.height()) + CornerRadius::from(FOCUS_RING_OFFSET);
    let stroke = Stroke::new(FOCUS_RING_WIDTH, FOCUS_RING_COLOR.color32(look.theme));
    ui.painter().rect_stroke(rect, radius, stroke, StrokeKind::Outside);
}

/// The font, colour and line height of `css` as `egui` takes them.
pub(crate) fn text_format(css: &Css, look: Look) -> TextFormat {
    let font = css.font();
    TextFormat {
        font_id: font_id(font),
        color: css.ink(look),
        // CSS centres the glyphs in the line height
        line_height: Some(font.line),
        valign: Align::Center,
        // Labels in capitals are spaced
        extra_letter_spacing: css.letter_spacing(),
        italics: font.italic,
        ..Default::default()
    }
}

/// Text laid out in the font and colour of `css`, wrapped at `width`; with `rows` it ends in "…".
pub(crate) fn layout_text(ui: &Ui, css: &Css, look: Look, text: &str, width: f32, rows: Option<usize>) -> Arc<Galley> {
    let (font, format) = (css.font(), text_format(css, look));
    let mut job = LayoutJob::single_section(text.to_owned(), format);
    // One row is cut anywhere; wrapped text breaks between words where it can
    job.wrap = TextWrapping {
        max_width: width,
        max_rows: rows.unwrap_or(usize::MAX),
        break_anywhere: rows.is_some() || font.mono,
        ..Default::default()
    };
    // `egui` caches the result, so asking again in the next frame is cheap
    ui.painter().layout_job(job)
}

/// One line of text at its natural width.
pub(crate) fn layout_line(ui: &Ui, css: &Css, look: Look, text: &str) -> Arc<Galley> {
    layout_text(ui, css, look, text, f32::INFINITY, None)
}

/// Draws text in its own colour, at `min`.
pub(crate) fn paint_text(painter: &Painter, min: Pos2, galley: Arc<Galley>) {
    // Every section carries its colour, so the fallback is never seen
    painter.galley(min, galley, Color32::PLACEHOLDER);
}

/// The rectangle of `size` in the middle of the height of `row`, `left` px from its left edge.
pub(crate) fn in_row(row: Rect, left: f32, size: Vec2) -> Rect {
    Rect::from_min_size(pos2(left, row.center().y - size.y / 2.0), size)
}

/// Writes more into the node of a widget.
pub(crate) fn describe(ui: &Ui, id: Id, write: impl FnOnce(&mut Node)) {
    ui.ctx().accesskit_node_builder(id, write);
}

/// Names the node of a widget: role, name, enabled and test id.
pub(crate) fn announce(ui: &Ui, response: &Response, test_id: &TestId, role: Role, name: &str, enabled: bool) {
    response.widget_info(|| WidgetInfo::labeled(role, enabled, name));
    describe(ui, response.id, |node| node.set_author_id(test_id.as_str()));
}

/// The place in memory of a widget inside its parent.
pub(crate) fn id_of(ui: &Ui, test_id: &TestId) -> Id {
    ui.scope_id().with(test_id.as_str())
}

/// A control at `rect`. A disabled one still shows its tooltip but takes no click and no focus.
pub(crate) fn control(ui: &Ui, rect: Rect, test_id: &TestId, role: Role, name: &str, enabled: bool) -> Response {
    // Without the click sense `egui` gives it no focus either
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, id_of(ui, test_id), sense);
    announce(ui, &response, test_id, role, name, enabled);
    response
}

/// Text that only informs, as a node of its own.
pub(crate) fn note(ui: &Ui, rect: Rect, test_id: &TestId, role: Role, text: &str) -> Response {
    let response = ui.interact(rect, id_of(ui, test_id), Sense::hover());
    announce(ui, &response, test_id, role, text, true);
    response
}

/// A paragraph as wide as its parent allows.
pub(crate) fn render_text(ui: &mut Ui, css: &Css, look: Look, text: &str, test_id: &TestId) -> Response {
    // Laid out first: its height is known only after wrapping
    let galley = layout_text(ui, css, look, text, ui.available_width(), None);
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    paint_text(ui.painter(), rect.min, galley);
    note(ui, rect, test_id, Role::Label, text)
}

/// A row whose parts are centred in `height`, `gap` apart.
pub(crate) fn row<R>(ui: &mut Ui, height: f32, gap: f32, content: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let size = vec2(ui.available_width(), height);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        // The gap is the only space between the parts
        ui.spacing_mut().item_spacing = vec2(gap, 0.0);
        ui.set_min_height(height);
        content(ui)
    })
}

/// A box of `width` around `content`, which stacks downwards without gaps.
pub(crate) fn panel<R>(
    ui: &mut Ui,
    css: &Css,
    look: Look,
    width: f32,
    content: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    // The box is as high as what it holds, so its place in the drawing order is kept until that is known
    let behind = ui.painter().add(Shape::Noop);
    let inset = css.inset();
    let shown = Frame::NONE.inner_margin(inset).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.set_width(width - inset.sum().x);
        // Downwards also inside a row, whose direction the frame would take over
        ui.vertical(content).inner
    });
    // Now the size is known, and the box goes behind the content
    let shapes = box_shapes(shown.response.rect, css, look, ui.pixels_per_point());
    ui.painter().set(behind, Shape::Vec(shapes));
    shown
}

/// 0 to 1 while a state fades in or out.
pub(crate) fn fade(ui: &Ui, look: Look, id: Id, on: bool) -> f32 {
    let time = if look.reduced_motion { 0.0 } else { (f64::from(TRANSITION_MS) / MS_PER_S) as f32 };
    ui.ctx().animate_bool_with_time(id, on, time)
}
