//! Small text buttons that are not `Button`s: suggestions, sheet tabs, "Show more results".

use eframe::egui::accesskit::Role;
use eframe::egui::{Response, Sense, Ui, vec2};

use super::css::Css;
use super::draw::{control, layout_line, paint_box, paint_focus_ring, paint_text};
use super::{Look, TestId};

/// Text in a box as wide as it needs. `css` is its look at rest and what the pointer adds to it.
pub(super) fn render_text_button(
    ui: &mut Ui,
    look: Look,
    test_id: &'static str,
    label: &str,
    css: &[Css; 2],
) -> Response {
    let [rest, hover] = css;
    let galley = layout_line(ui, rest, look, label);
    // As wide as the text with the space around it
    let size = vec2(galley.size().x + rest.inset().sum().x, rest.height());
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let response = control(ui, rect, &TestId::from(test_id), Role::Button, label, true);
    // The fill is of this frame
    let css = rest.clone().with(response.hovered(), hover);
    let mut painter = ui.painter().clone();
    painter.multiply_opacity(css.opacity());
    paint_box(&painter, rect, &css, look);
    paint_text(&painter, rect.center() - galley.size() / 2.0, layout_line(ui, &css, look, label));
    paint_focus_ring(ui, &response, &css, look);
    response
}
