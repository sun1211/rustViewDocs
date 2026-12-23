//! What the widget tests share: a harness with the app's fonts, lookups by test id and reading of what was drawn.
#![allow(dead_code)]

use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use vd_ui_kit::fonts;
use vd_ui_kit::theme::AppTheme;
use vd_ui_kit::widgets::Look;

use eframe::egui::{self, Color32, Event, Key, Modifiers, Rect, Shape, Vec2};

/// One frame of the harness in seconds; tooltips and shakes are stepped with it.
pub const STEP: f32 = 0.05;

pub const LIGHT: Look = Look { theme: AppTheme::Light, reduced_motion: false };
pub const DARK: Look = Look { theme: AppTheme::Dark, reduced_motion: false };

/// A window of 1000 x 700 with the bundled fonts.
pub fn harness<'a, S>(state: S, app: impl FnMut(&mut egui::Ui, &mut S) + 'a) -> Harness<'a, S> {
    sized(Vec2::new(1000.0, 700.0), state, app)
}

pub fn sized<'a, S>(size: Vec2, state: S, app: impl FnMut(&mut egui::Ui, &mut S) + 'a) -> Harness<'a, S> {
    // The app installs the same fonts at start
    let builder = Harness::builder().with_size(size).with_step_dt(STEP);
    let mut harness = builder
        .with_context_setup(|ctx| ctx.set_fonts(fonts::definitions(fonts::bundled_inter())))
        .build_ui_state(app, state);
    harness.run_steps(3);
    harness
}

/// The node with a test id, if there is one.
pub fn find<'t, S>(harness: &'t Harness<'_, S>, test_id: &'t str) -> Option<Node<'t>> {
    harness.query_by(move |node| node.author_id() == Some(test_id))
}

pub fn node<'t, S>(harness: &'t Harness<'_, S>, test_id: &'t str) -> Node<'t> {
    // The lookup of `kittest` fails the test and prints the query when there is no such node
    harness.get_by(move |node| node.author_id() == Some(test_id))
}

/// The test ids of every node in the tree, sorted, each once.
pub fn test_ids<S>(harness: &Harness<'_, S>) -> Vec<String> {
    let all = harness.query_all_by(|node| node.author_id().is_some());
    // Built ids such as `choice-zoom-1` are listed with the fixed ones
    let mut ids: Vec<String> = all.filter_map(|n| n.accesskit_node().author_id().map(str::to_owned)).collect();
    ids.sort();
    ids.dedup();
    ids
}

pub fn count<S>(harness: &Harness<'_, S>, prefix: &str) -> usize {
    test_ids(harness).iter().filter(|id| id.starts_with(prefix)).count()
}

/// Clicks a node with the pointer and settles.
pub fn click<S>(harness: &mut Harness<'_, S>, test_id: &str) {
    node(harness, test_id).click();
    harness.run_steps(4);
}

pub fn focus<S>(harness: &mut Harness<'_, S>, test_id: &str) {
    node(harness, test_id).focus();
    harness.run_steps(2);
}

pub fn press<S>(harness: &mut Harness<'_, S>, key: Key) {
    harness.key_press(key);
    harness.step();
}

/// Replaces the content of a text box, as typing over the selection does.
pub fn type_over<S>(harness: &mut Harness<'_, S>, test_id: &str, text: &str) {
    focus(harness, test_id);
    // Select all, then type
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.step();
    harness.event(Event::Text(text.to_owned()));
    harness.step();
}

/// Every shape of the last frame.
fn shapes<S>(harness: &Harness<'_, S>) -> Vec<Shape> {
    // Groups are flattened
    fn walk(shape: &Shape, out: &mut Vec<Shape>) {
        // A list of shapes becomes its members
        match shape {
            Shape::Vec(list) => list.iter().for_each(|s| walk(s, out)),
            other => out.push(other.clone()),
        }
    }
    // In paint order
    let mut out = Vec::new();
    harness.output().shapes.iter().for_each(|clipped| walk(&clipped.shape, &mut out));
    out
}

/// The fill colours of the boxes and circles drawn.
pub fn fills<S>(harness: &Harness<'_, S>) -> Vec<Color32> {
    // Meshes and texts have no single fill
    let found = shapes(harness).into_iter().filter_map(|shape| match shape {
        Shape::Rect(rect) => Some(rect.fill),
        Shape::Circle(circle) => Some(circle.fill),
        _ => None,
    });
    found.collect()
}

/// The boxes drawn with this fill.
pub fn boxes<S>(harness: &Harness<'_, S>, fill: Color32) -> Vec<Rect> {
    // Exact colour: a tint of it does not count
    let found = shapes(harness).into_iter().filter_map(|shape| match shape {
        Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
        _ => None,
    });
    found.collect()
}

/// The strokes of the boxes drawn: width, colour and box.
pub fn strokes<S>(harness: &Harness<'_, S>) -> Vec<(f32, Color32, Rect)> {
    // A box without a line is left out
    let found = shapes(harness).into_iter().filter_map(|shape| match shape {
        Shape::Rect(rect) if rect.stroke.width > 0.0 => Some((rect.stroke.width, rect.stroke.color, rect.rect)),
        _ => None,
    });
    found.collect()
}

/// The focus rings on screen: the boxes with the 2 px accent line.
pub fn rings<S>(harness: &Harness<'_, S>, look: Look) -> Vec<Rect> {
    let accent = vd_ui_kit::theme::ColorToken::Accent.color32(look.theme);
    let all = strokes(harness).into_iter().filter(|(width, color, _)| *width == 2.0 && *color == accent);
    all.map(|(.., rect)| rect).collect()
}

/// The texts drawn, each as shown, with whether it was cut.
pub fn texts<S>(harness: &Harness<'_, S>) -> Vec<(String, bool, Rect)> {
    // As laid out: a cut text carries its ellipsis
    let found = shapes(harness).into_iter().filter_map(|shape| match shape {
        Shape::Text(text) => {
            // Rows are joined back into one string
            let rows: String = text.galley.rows.iter().map(|row| row.text()).collect();
            Some((rows, text.galley.elided, Rect::from_min_size(text.pos, text.galley.size())))
        }
        _ => None,
    });
    found.collect()
}

/// The box around the triangles of the meshes drawn without a texture (the gradient).
pub fn mesh_bounds<S>(harness: &Harness<'_, S>) -> Vec<Rect> {
    // The loading bar is the only mesh a widget builds
    let found = shapes(harness).into_iter().filter_map(|shape| match shape {
        Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
        _ => None,
    });
    found.collect()
}

/// The `egui` colour of a design token.
pub fn token(look: Look, name: vd_ui_kit::theme::ColorToken) -> Color32 {
    name.color32(look.theme)
}

/// The place of a node.
pub fn rect_of<S>(harness: &Harness<'_, S>, test_id: &str) -> Rect {
    node(harness, test_id).rect()
}

/// The colour a text was laid out with.
pub fn text_color<S>(harness: &Harness<'_, S>, value: &str) -> Option<Color32> {
    // An override wins over the colour of the layout
    shapes(harness).into_iter().find_map(|shape| match shape {
        Shape::Text(text) if text.galley.text() == value => {
            Some(text.override_text_color.unwrap_or_else(|| text.galley.job.sections[0].format.color))
        }
        _ => None,
    })
}

/// The colours of the lines drawn (the icons).
pub fn line_colors<S>(harness: &Harness<'_, S>) -> Vec<Color32> {
    // An icon is made of paths and segments
    let found = shapes(harness).into_iter().filter_map(|shape| match shape {
        // A gradient has no single colour
        Shape::Path(path) => match path.stroke.color {
            egui::epaint::ColorMode::Solid(color) => Some(color),
            egui::epaint::ColorMode::UV(_) => None,
        },
        Shape::LineSegment { stroke, .. } => Some(stroke.color),
        _ => None,
    });
    found.collect()
}

/// The circles drawn with this fill.
pub fn circles<S>(harness: &Harness<'_, S>, fill: Color32) -> Vec<Rect> {
    // Given as the box around each
    let found = shapes(harness).into_iter().filter_map(|shape| match shape {
        Shape::Circle(circle) if circle.fill == fill => Some(circle.visual_bounding_rect()),
        _ => None,
    });
    found.collect()
}
