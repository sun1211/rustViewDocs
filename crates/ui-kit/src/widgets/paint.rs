//! What the widgets share: colours of a style entry, text, boxes, shadows, the focus ring and the AccessKit node.

use std::sync::Arc;

use eframe::egui::{
    Color32, CornerRadius, FontFamily, FontId, Galley, Id, Painter, Rect, Response, Sense, Shadow, Stroke, StrokeKind,
    TextFormat, Ui, WidgetInfo, accesskit, text::LayoutJob,
};

use super::{Look, TestId};
use crate::fonts;
use crate::style::{Decl, Paint, Rule};
use crate::theme::{self, FOCUS_RING_COLOR, FOCUS_RING_OFFSET, FOCUS_RING_WIDTH, ShadowLayer};

/// The colour of a paint; a paint the widget has to decide itself shows nothing.
pub fn color(look: Look, paint: Option<Paint>) -> Color32 {
    paint.and_then(|p| p.rgba(look.theme)).map_or(Color32::TRANSPARENT, |c| c.color32())
}

/// The fill of a rule.
pub fn fill(look: Look, rule: &Rule) -> Color32 {
    color(look, rule.background())
}

/// The text colour of a rule.
pub fn ink(look: Look, rule: &Rule) -> Color32 {
    color(look, rule.color())
}

/// The 1 px border of a rule: its width and colour.
pub fn border(look: Look, rule: &Rule) -> Stroke {
    let line = rule.border().flatten();
    line.map_or(Stroke::NONE, |l| Stroke::new(l.width, color(look, Some(l.paint))))
}

/// The `filter: brightness()` of a rule applied to a colour.
pub fn brightened(base: Color32, rule: &Rule) -> Color32 {
    // The first `brightness` of the rule
    let factor = rule.decls.iter().find_map(|decl| match decl {
        Decl::Brightness(factor) => Some(*factor),
        _ => None,
    });
    // Each channel is scaled; alpha stays
    let scale =
        |channel: u8| (f32::from(channel) * factor.unwrap_or(f32::from(1_u8))).round().min(f32::from(u8::MAX)) as u8;
    let [r, g, b, a] = base.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(scale(r), scale(g), scale(b), a)
}

/// The `opacity` of a rule; opaque when it sets none.
pub fn opacity(rule: &Rule) -> f32 {
    rule.opacity().unwrap_or(f32::from(1_u8))
}

/// The `gap` of a rule.
pub fn gap(rule: &Rule) -> f32 {
    rule.gap().unwrap_or(0.0)
}

/// A length of a rule in CSS px; a length that is not plain px gives 0.
pub fn px(length: Option<crate::style::Len>) -> f32 {
    // Percentages and `auto` are resolved by the widget that knows its box
    match length {
        Some(crate::style::Len::Px(value)) => value,
        _ => 0.0,
    }
}

/// The corner radius of a rule for a box of this height (a pill radius is half the height).
pub fn corners(radius: f32, height: f32) -> CornerRadius {
    CornerRadius::same(radius.min(height / 2.0).round() as u8)
}

/// The first radius of a rule.
pub fn radius(rule: &Rule) -> f32 {
    rule.radius().map_or(0.0, |[first, ..]| first)
}

/// Size, line height and weight of a text.
#[derive(Debug, Clone, Copy)]
pub struct Type {
    pub size: f32,
    pub line: f32,
    pub weight: u16,
    pub mono: bool,
}

/// The type of a rule's `font`.
pub fn font_of(rule: &Rule) -> Type {
    // Rules of this module all carry a `font`; the body text stands in otherwise
    let body = theme::UI_BODY;
    // The `font` shorthand carries all four
    rule.font().map_or(Type { size: body.size, line: body.line, weight: body.weight, mono: body.mono }, |f| Type {
        size: f.size,
        line: f.line,
        weight: f.weight,
        mono: f.mono,
    })
}

/// The `egui` font of a type; the 500 family only when the app has installed it.
fn font_id(ui: &Ui, style: Type) -> FontId {
    // `egui` panics on a family it does not know, so it is looked up first
    let medium = fonts::medium();
    let has_medium = || ui.ctx().fonts(|f| f.definitions().families.contains_key(&medium));
    let family = if style.mono {
        FontFamily::Monospace
    } else if style.weight > theme::UI_BODY.weight && has_medium() {
        medium
    } else {
        FontFamily::Proportional
    };
    // The size is in CSS px, which is what `egui` points are
    FontId::new(style.size, family)
}

/// Text as a browser shows it with `white-space: normal`: runs of blanks and line breaks are one space.
pub fn collapsed(text: &str) -> String {
    let words = text.split([' ', '\t', '\n', '\r', '\u{c}']).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

/// Lays text out. `max_rows` of 1 cuts it with an ellipsis; otherwise it wraps inside `width`.
pub fn text(ui: &Ui, value: &str, style: Type, color: Color32, width: f32, max_rows: usize) -> Arc<Galley> {
    // One format for the whole run
    let mut format = TextFormat::simple(font_id(ui, style), color);
    format.line_height = Some(style.line);
    let mut job = LayoutJob::default();
    job.append(&collapsed(value), 0.0, format);
    job.wrap.max_width = width;
    // Why `break_anywhere` on one line: the cut is at the last character that fits, not at the last word
    job.wrap.max_rows = max_rows;
    job.wrap.break_anywhere = max_rows == 1;
    ui.painter().layout_job(job)
}

/// One line of its natural width.
pub fn line(ui: &Ui, value: &str, style: Type, color: Color32) -> Arc<Galley> {
    text(ui, value, style, color, f32::INFINITY, 1)
}

/// The shadow layers of a box, drawn before the box.
pub fn shadow(painter: &Painter, rect: Rect, corner: CornerRadius, layers: &[ShadowLayer]) {
    // Outer layers first, as CSS stacks them under the box
    for layer in layers {
        // `egui` takes whole points; the design's shadows are whole numbers
        let soft = Shadow {
            offset: [layer.x as i8, layer.y as i8],
            blur: layer.blur as u8,
            spread: 0,
            color: layer.color.color32(),
        };
        painter.add(soft.as_shape(rect, corner));
    }
}

/// A box of a rule: its shadow, fill and border.
pub fn card(painter: &Painter, look: Look, rect: Rect, rule: &Rule) {
    let corner = corners(radius(rule), rect.height());
    shadow(painter, rect, corner, rule.shadow().unwrap_or_default());
    painter.rect(rect, corner, fill(look, rule), border(look, rule), StrokeKind::Inside);
}

/// The `:focus-visible` ring around a box that has the keyboard focus.
pub fn focus_ring(ui: &Ui, look: Look, response: &Response, corner: f32) {
    if response.has_focus() {
        ring(ui, look, response.rect, corner);
    }
}

/// The ring itself.
pub fn ring(ui: &Ui, look: Look, around: Rect, corner: f32) {
    // The ring sits outside the box, at the design's offset
    let rect = around.expand(FOCUS_RING_OFFSET);
    let stroke = Stroke::new(FOCUS_RING_WIDTH, FOCUS_RING_COLOR.color32(look.theme));
    ui.painter().rect_stroke(rect, corners(corner, rect.height()), stroke, StrokeKind::Outside);
}

/// Writes role, name and test id of a widget into its AccessKit node; `state` adds the rest.
pub fn describe(
    response: &Response,
    test_id: &TestId,
    role: accesskit::Role,
    name: &str,
    state: impl FnOnce(&mut accesskit::Node),
) {
    // `widget_info` fills bounds, the disabled state and the actions; the role is set after it
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(accesskit::Role::GenericContainer, enabled, name));
    response.ctx.accesskit_node_builder(response.id, |node| {
        node.set_role(role);
        node.set_author_id(test_id.as_str());
        // A label node keeps its text as its value
        if role == accesskit::Role::Label {
            node.clear_label();
            node.set_value(name);
        } else if !name.is_empty() {
            node.set_label(name);
        }
        state(node);
    });
}

/// A node for a box that takes no input: a card, a list, a text.
pub fn mark(ui: &Ui, rect: Rect, id: Id, test_id: &TestId, role: accesskit::Role, name: &str) -> Response {
    let response = ui.interact(rect, id, Sense::hover());
    describe(&response, test_id, role, name, |_| {});
    response
}
