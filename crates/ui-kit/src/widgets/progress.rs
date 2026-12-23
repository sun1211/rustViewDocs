//! The bar while a file opens (port of `LoadingBar` in `$SRC` `components/bars.tsx`): the brand gradient in a pill.

use std::f32::consts::PI;

use eframe::egui::accesskit::Role;
use eframe::egui::epaint::Mesh;
use eframe::egui::{Color32, Painter, Pos2, Rect, Response, Sense, Shape, Ui, pos2, vec2};
use vd_kernel::i18n::t;

use super::css::{Css, color};
use super::draw::{describe, note};
use super::{Look, TestId};
use crate::style::{Len, Paint, VD_PROGRESS, VD_PROGRESS_I};
use crate::theme::{BRAND_GRADIENT, PERCENT};

/// Columns of the gradient, close enough together that no step is seen.
const COLUMNS: u16 = 96;

/// The share that is filled while the progress is unknown, in percent.
fn resting_share() -> f32 {
    // The stylesheet gives it in percent of the track
    match VD_PROGRESS_I.width() {
        Some(Len::Percent(percent)) => percent,
        _ => 0.0,
    }
}

/// An unknown progress has no value for a screen reader.
fn describe_value(ui: &Ui, response: &Response, value: Option<f32>) {
    if let Some(value) = value {
        describe(ui, response.id, |node| node.set_numeric_value(f64::from(value)));
    }
}

/// The bar over the whole width. `value` is in percent; without one a fixed share is filled.
pub fn render_loading_bar(ui: &mut Ui, look: Look, value: Option<f32>) -> Response {
    let track = Css::new(&[&VD_PROGRESS]);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), track.height()), Sense::hover());
    // A value beyond either end is drawn as that end
    let share = value.unwrap_or(resting_share()).clamp(0.0, PERCENT) / PERCENT;
    let bar = Rect::from_min_size(rect.min, vec2(rect.width() * share, rect.height()));
    paint_gradient_pill(ui.painter(), look, bar);
    // The track is the node, also when nothing is filled
    let response = note(ui, rect, &TestId::from("loading-bar"), Role::ProgressIndicator, &t("ui.loading", &[]));
    describe_value(ui, &response, value);
    response
}

/// The colour of the brand gradient at `at`, a CSS gradient line through the middle of `rect`.
fn gradient_color(look: Look, rect: Rect, at: Pos2) -> Color32 {
    let angle = BRAND_GRADIENT.angle_deg.to_radians();
    let direction = vec2(angle.sin(), -angle.cos());
    // CSS: the line is so long that both corners get the colour of an end
    let length = (rect.width() * direction.x).abs() + (rect.height() * direction.y).abs();
    let place = (PERCENT * 0.5 + (at - rect.center()).dot(direction) * PERCENT / length).clamp(0.0, PERCENT);
    let stop = |(token, percent): (_, f32)| (color(Some(Paint::Token(token)), look), percent);
    // The two stops around the place
    let mut pairs = BRAND_GRADIENT.stops.windows(2).map(|pair| (stop(pair[0]), stop(pair[1])));
    let around = pairs.clone().find(|(_, (_, end))| place <= *end).or_else(|| pairs.next_back());
    around.map_or(Color32::TRANSPARENT, |((from, start), (to, end))| {
        from.lerp_to_gamma(to, (place - start) / (end - start))
    })
}

/// A pill filled with the brand gradient, its edge smoothed over one device pixel.
pub(super) fn paint_gradient_pill(painter: &Painter, look: Look, rect: Rect) {
    // Nothing is loaded yet, or there is no room
    if !rect.is_positive() {
        return;
    }
    let radius = (rect.height() / 2.0).min(rect.width() / 2.0);
    let feather = 0.5 / painter.pixels_per_point();
    let middle = rect.center().y;
    // Half the height of the pill at `x`: full between the round ends
    let half = |x: f32| {
        let into_end = (rect.left() + radius - x).max(x - (rect.right() - radius)).max(0.0);
        (radius * radius - into_end * into_end).max(0.0).sqrt() * (rect.height() / 2.0 / radius)
    };
    let mut mesh = Mesh::default();
    for column in 0..=COLUMNS {
        // Columns stand closer together near the round ends
        let along = (PI * 0.5 * f32::from(column) / f32::from(COLUMNS)).sin().powi(2);
        let x = rect.left() + rect.width() * along;
        let inner = (half(x) - feather).max(0.0);
        // Four corners per column: clear, filled, filled, clear
        for (y, filled) in
            [(-inner - feather * 2.0, false), (-inner, true), (inner, true), (inner + feather * 2.0, false)]
        {
            let at = pos2(x, middle + y);
            let fill = if filled { gradient_color(look, rect, at) } else { Color32::TRANSPARENT };
            mesh.colored_vertex(at, fill);
        }
    }
    // Two triangles for each of the three bands between two columns
    for column in 0..u32::from(COLUMNS) {
        for band in 0..3 {
            let (a, b) = (column * 4 + band, (column + 1) * 4 + band);
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(a + 1, b + 1, b);
        }
    }
    painter.add(Shape::mesh(mesh));
}
