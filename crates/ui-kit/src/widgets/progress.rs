//! The 4 px loading bar with the brand gradient (design "LoadingBar"). Port of `$SRC` `bars.tsx` `LoadingBar`.

use eframe::egui::{Color32, Mesh, Response, Sense, Shape, Ui, Vec2, accesskit, pos2};
use vd_kernel::i18n::t;

use super::paint::{self, px};
use super::{Look, TestId};
use crate::style::{Decl, Len, VD_PROGRESS, VD_PROGRESS_I};
use crate::theme::BRAND_GRADIENT;

/// Columns of the gradient mesh.
const COLUMNS: u16 = 32;

/// The share of the bar that is filled, in percent: the rounded value up to 100, or the fixed share of an unknown one.
pub fn progress_percent(value: Option<f32>) -> f32 {
    // The share of an unknown value is the width of the sheet
    let fixed = VD_PROGRESS_I.decls.iter().find_map(|decl| match decl {
        Decl::Width(Len::Percent(percent)) => Some(*percent),
        _ => None,
    });
    let fixed = fixed.unwrap_or(0.0);
    // `Math.round`: halves go up. A negative or non-finite width is not valid CSS, so the sheet's share stays
    let rounded = value.map(|v| (v + f32::from(1_u8) / f32::from(2_u8)).floor());
    let whole = paint::px(Some(Len::Px(rounded.unwrap_or(fixed))));
    let full = 100_u8;
    if whole.is_finite() && whole >= 0.0 { whole.min(f32::from(full)) } else { fixed }
}

/// The colour of the gradient at `share` of the way along it.
fn gradient_at(look: Look, share: f32) -> Color32 {
    let at = share * f32::from(100_u8);
    let stops = BRAND_GRADIENT.stops;
    // Stops are in percent, in rising order
    let mut from = None;
    for &(token, stop) in stops {
        let color = token.color32(look.theme);
        // The first stop past the point mixes with the one before it
        if at <= stop {
            let Some((before, start)) = from else { return color };
            let mix = (at - start) / (stop - start);
            return lerp(before, color, mix);
        }
        from = Some((color, stop));
    }
    from.map_or(Color32::TRANSPARENT, |(color, _)| color)
}

/// A straight mix of two colours.
fn lerp(a: Color32, b: Color32, mix: f32) -> Color32 {
    let channel = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * mix).round() as u8;
    Color32::from_rgb(channel(a.r(), b.r()), channel(a.g(), b.g()), channel(a.b(), b.b()))
}

/// Draws the bar across the available width.
pub fn loading_bar(ui: &mut Ui, look: Look, value: Option<f32>) -> Response {
    let size = Vec2::new(ui.available_width(), px(VD_PROGRESS.height()));
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let percent = progress_percent(value);
    // The filled part, with pill ends
    let width = rect.width() * percent / f32::from(100_u8);
    let radius = (rect.height() / 2.0).min(width / 2.0);
    // Round ends in the end colours, with the gradient between them
    let mut mesh = Mesh::default();
    let angle = BRAND_GRADIENT.angle_deg.to_radians();
    let axis = Vec2::new(angle.sin(), -angle.cos());
    let length = (width * axis.x).abs() + (rect.height() * axis.y).abs();
    let center = pos2(rect.min.x + width / 2.0, rect.center().y);
    // A CSS angle: 0 points up, 90 points right
    let color = |point: eframe::egui::Pos2| {
        gradient_at(look, (point - center).dot(axis) / length + f32::from(1_u8) / f32::from(2_u8))
    };
    // A strip of columns, each coloured by its place on the axis
    for column in 0..=COLUMNS {
        let x = rect.min.x + radius + (width - 2.0 * radius) * f32::from(column) / f32::from(COLUMNS);
        let (top, bottom) = (pos2(x, rect.min.y), pos2(x, rect.max.y));
        mesh.colored_vertex(top, color(top));
        mesh.colored_vertex(bottom, color(bottom));
    }
    for column in 0..u32::from(COLUMNS) {
        let first = column * 2;
        mesh.add_triangle(first, first + 1, first + 2);
        mesh.add_triangle(first + 2, first + 1, first + 3);
    }
    if width > 0.0 {
        for x in [rect.min.x + radius, rect.min.x + width - radius] {
            let end = pos2(x, rect.center().y);
            ui.painter().add(Shape::circle_filled(end, radius, color(end)));
        }
        ui.painter().add(Shape::mesh(mesh));
    }
    // Assistive technology hears the role and the label
    let name = t("ui.loading", &[]);
    paint::describe(&response, &TestId::from("loading-bar"), accesskit::Role::ProgressIndicator, &name, |node| {
        // An unknown value has none
        if value.is_some() {
            node.set_numeric_value(f64::from(percent));
        }
    });
    response
}
