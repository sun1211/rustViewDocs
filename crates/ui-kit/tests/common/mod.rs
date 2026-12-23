//! What the tests of the widgets share: a window without a screen, finding a widget by its test id, keys and clicks.
#![allow(dead_code, clippy::unwrap_used)]

use eframe::egui::accesskit::Role;
use eframe::egui::epaint::ClippedShape;
use eframe::egui::{Color32, Key, Modifiers, Shape, Ui, vec2};
use egui_kittest::kittest::{NodeT, Queryable, by};
use egui_kittest::{Harness, Node};
use vd_ui_kit::theme::{AppTheme, ColorToken};
use vd_ui_kit::widgets::Look;

/// Seconds between two frames.
pub const FRAME: f32 = 0.02;

pub const LIGHT: Look = Look { theme: AppTheme::Light, reduced_motion: false };
pub const DARK: Look = Look { theme: AppTheme::Dark, reduced_motion: false };

/// A window with the fonts of the app that draws `app` and collects what it reports.
pub fn harness<'a, S: 'a>(state: S, app: impl FnMut(&mut Ui, &mut S) + 'a) -> Harness<'a, S> {
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    // No window and no graphics card: the frames are only counted and read
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 700.0))
        .with_step_dt(FRAME)
        .with_context_setup(move |ctx| ctx.set_fonts(fonts))
        .build_ui_state(app, state);
    // The fonts are there from the second frame on
    harness.run_steps(3);
    harness
}

/// All widgets with this test id.
pub fn all<'h, S>(harness: &'h Harness<'_, S>, id: &'h str) -> Vec<Node<'h>> {
    harness.query_all(by().predicate(move |node| node.author_id() == Some(id))).collect()
}

/// The one widget with this test id.
pub fn get<'h, S>(harness: &'h Harness<'_, S>, id: &'h str) -> Node<'h> {
    let mut found = all(harness, id);
    assert_eq!(found.len(), 1, "{id}");
    found.remove(0)
}

pub fn label<S>(harness: &Harness<'_, S>, id: &str) -> String {
    let node = get(harness, id).accesskit_node();
    // The text of a label is its value
    if node.role() == Role::Label { node.value() } else { node.label() }.unwrap_or_default()
}

/// Replaces the text of a field, as typing over a selection does.
pub fn type_over<S>(harness: &mut Harness<'_, S>, id: &str, text: &str) {
    get(harness, id).focus();
    harness.run_steps(2);
    // Everything is selected, so the new text replaces the old
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.step();
    get(harness, id).type_text(text);
    harness.run_steps(2);
}

pub fn press<S>(harness: &mut Harness<'_, S>, key: Key) {
    harness.key_press(key);
    harness.run_steps(2);
}

pub fn click<S>(harness: &mut Harness<'_, S>, id: &str) {
    get(harness, id).click();
    harness.run_steps(3);
}

/// Lets time pass, frame by frame.
pub fn wait<S>(harness: &mut Harness<'_, S>, millis: u32) {
    harness.run_steps((millis as f32 / 1000.0 / FRAME).round() as usize);
}

/// Every colour of a drawing: fills, edges and text.
pub fn colors(shape: &Shape, found: &mut Vec<Color32>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|shape| colors(shape, found)),
        Shape::Rect(rect) => found.extend([rect.fill, rect.stroke.color]),
        Shape::Text(text) => {
            // As it is seen: a hint has one colour over all, and a disabled control is dimmed
            let glyphs = text.galley.rows.iter().flat_map(|row| &row.visuals.mesh.vertices);
            found.extend(glyphs.map(|glyph| text.override_text_color.unwrap_or(glyph.color)));
        }
        // Corners of the progress bar
        Shape::Mesh(mesh) => found.extend(mesh.vertices.iter().map(|vertex| vertex.color)),
        _ => {}
    }
}

/// Whether a colour of the design is on screen.
pub fn shows<S>(harness: &Harness<'_, S>, look: Look, token: ColorToken) -> bool {
    let mut found = Vec::new();
    harness.output().shapes.iter().for_each(|ClippedShape { shape, .. }| colors(shape, &mut found));
    found.contains(&token.color32(look.theme))
}
