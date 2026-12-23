//! Design rendering (F-FIG-04 … 13, 15): shapes, the scene walk, paints, strokes, opacity, blend and masks,
//! effects, booleans, text, components, paper and tiles. Screens are 200 × 200 points at scale 1 over a white canvas,
//! so a node at (x, y) in the screen is the device pixel (x, y).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::f64::consts::{FRAC_PI_2, TAU};

use common::*;
use serde_json::{Value, json};
use vd_contracts::{
    AreaRenderRequest, Bitmap, CancelToken, DesignHandle, FindHit, FindOptions, PaperTheme, PdfView, PointPt, Pos,
    RectPt, Warning, WarningCode,
};

/// Opens a document whose only screen is a 200 × 200 frame holding the children.
fn open(children: &[Spec], screen: Value, images: &[(&str, &[u8])]) -> Box<dyn DesignHandle> {
    let screen = frame([0.0, 0.0, 200.0, 200.0], screen, children);
    let doc = fig_doc(&[page("Page 1", rgba(255, 255, 255, 1.0), &[screen])]);
    design(&archive(&doc, images))
}

/// Renders the first screen at scale 1.
fn draw(children: &[Spec]) -> Bitmap {
    render(open(children, json!({}), &[]).as_ref(), 0, 1.0)
}

fn red() -> Value {
    solid(255, 0, 0)
}

fn blue() -> Value {
    solid(0, 0, 255)
}

fn black() -> Value {
    solid(0, 0, 0)
}

/// A node with fills only.
fn filled(node_type: &str, at: [f64; 4], fill: Value, extra: Value) -> Spec {
    boxed(node_type, at, with(json!({ "fills": [fill] }), extra), &[])
}

/// A node with a stroke only.
fn stroked(node_type: &str, at: [f64; 4], stroke: Value, extra: Value) -> Spec {
    boxed(node_type, at, with(json!({ "strokes": [black()], "stroke": stroke }), extra), &[])
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-04 shapes > [F-FIG-04] draws rectangles with per-corner radii"
#[test]
fn f_fig_04_draws_rectangles_with_per_corner_radii() {
    // Only the top-left corner is rounded: its pixel shows the canvas, the other three corners are filled
    let corners = json!({ "corners": { "radii": [60, 0, 0, 0], "smoothing": 0 } });
    let b = draw(&[rect([20.0, 20.0, 160.0, 160.0], red(), corners)]);
    assert!(near(at(&b, 21, 21), WHITE, 3));
    assert_eq!([at(&b, 178, 21), at(&b, 21, 178), at(&b, 100, 100)], [RED; 3]);
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-04 shapes > [F-FIG-04] draws ellipses, arcs and donuts"
#[test]
fn f_fig_04_draws_ellipses_arcs_and_donuts() {
    // A full ellipse, a quarter arc (bottom right only) and a ring with a hole
    let ellipse = |sweep: f64, inner: f64| {
        let extra = json!({ "start": 0, "sweep": sweep, "inner": inner });
        draw(&[filled("ellipse", [20.0, 20.0, 160.0, 160.0], red(), extra)])
    };
    let full = ellipse(TAU, 0.0);
    assert_eq!(at(&full, 100, 100), RED);
    assert!(near(at(&full, 24, 24), WHITE, 3));
    // The quarter turns clockwise from the right
    let arc = ellipse(FRAC_PI_2, 0.0);
    assert_eq!(at(&arc, 140, 140), RED);
    assert!(near(at(&arc, 60, 60), WHITE, 3));
    let donut = ellipse(TAU, 0.5);
    assert!(near(at(&donut, 100, 100), WHITE, 3));
    assert_eq!(at(&donut, 100, 30), RED);
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-04 shapes > [F-FIG-04] draws stars, polygons and lines"
#[test]
fn f_fig_04_draws_stars_polygons_and_lines() {
    // A star is empty between its upper points, a triangle points up, a line is drawn by its stroke
    let square = [20.0, 20.0, 160.0, 160.0];
    let star = draw(&[filled("star", square, red(), json!({ "count": 5, "inner_ratio": 0.38 }))]);
    assert_eq!(at(&star, 100, 105), RED);
    assert!(near(at(&star, 25, 60), WHITE, 3));
    let triangle = draw(&[filled("polygon", square, red(), json!({ "count": 3 }))]);
    assert_eq!(at(&triangle, 100, 60), RED);
    assert!(near(at(&triangle, 30, 40), WHITE, 3));
    // A line has no area of its own
    let line = draw(&[stroked("line", [20.0, 100.0, 160.0, 0.0], stroke_of(10.0, "center", json!({})), json!({}))]);
    assert!(near(at(&line, 100, 100), BLACK, 3));
    assert!(near(at(&line, 100, 120), WHITE, 3));
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-04 shapes > [F-FIG-04] draws vector networks: filled regions from loops, curves from tangents, and open strokes"
#[test]
fn f_fig_04_draws_vector_networks() {
    // A triangle region, a half disc made by tangents, and an open polyline drawn only as a stroke
    let seg = |a: u32, b: u32, t: [i32; 2]| json!({ "a": a, "b": b, "ta": t, "tb": t });
    let vertices = |list: &[(u32, u32)]| list.iter().map(|&(x, y)| json!({ "x": x, "y": y })).collect::<Vec<_>>();
    let network = |props: Value| draw(&[boxed("vector", [0.0, 0.0, 200.0, 200.0], props, &[])]);
    let triangle = json!({ "vertices": vertices(&[(20, 20), (180, 20), (100, 160)]),
        "segments": [seg(0, 1, [0, 0]), seg(1, 2, [0, 0]), seg(2, 0, [0, 0])],
        "regions": [{ "loops": [[0, 1, 2]], "winding": "nonZero" }] });
    let b = network(json!({ "fills": [red()], "network": triangle }));
    assert_eq!(at(&b, 100, 60), RED);
    assert!(near(at(&b, 30, 120), WHITE, 3));
    // The second edge is bent by its tangents
    let half = json!({ "vertices": vertices(&[(20, 100), (180, 100)]),
        "segments": [seg(0, 1, [0, 0]), seg(0, 1, [0, 107])],
        "regions": [{ "loops": [[0, 1]], "winding": "nonZero" }] });
    let c = network(json!({ "fills": [red()], "network": half }));
    assert_eq!(at(&c, 100, 140), RED);
    assert!(near(at(&c, 100, 60), WHITE, 3));
    // No region: nothing to fill
    let open = json!({ "vertices": vertices(&[(20, 100), (100, 100), (100, 180)]),
        "segments": [seg(0, 1, [0, 0]), seg(1, 2, [0, 0])], "regions": [] });
    let d = network(json!({ "strokes": [black()], "stroke": stroke_of(10.0, "center", json!({})), "network": open }));
    assert!(near(at(&d, 60, 100), BLACK, 3));
    assert!(near(at(&d, 100, 140), BLACK, 3));
    assert!(near(at(&d, 60, 140), WHITE, 3));
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-05 the scene walk > [F-FIG-05] places nested nodes through their transforms: translation, rotation and flipping"
#[test]
fn f_fig_05_places_nested_nodes_through_their_transforms() {
    // A moved frame, a quarter turn and a mirrored box land where their matrices say
    let inner = rect([10.0, 10.0, 30.0, 30.0], red(), json!({}));
    let nested = draw(&[frame([50.0, 50.0, 100.0, 100.0], json!({}), &[inner])]);
    assert_eq!(at(&nested, 65, 65), RED);
    assert!(near(at(&nested, 30, 30), WHITE, 3));
    let matrix = |m: Value, w: f64, h: f64| {
        draw(&[fig("rectangle", json!({ "width": w, "height": h, "transform": m, "fills": [red()] }), &[])])
    };
    // A quarter turn about (100, 100)
    let turned = matrix(json!([0, 1, -1, 0, 100, 100]), 50.0, 20.0);
    assert_eq!(at(&turned, 90, 125), RED);
    assert!(near(at(&turned, 125, 90), WHITE, 3));
    let mirrored = matrix(json!([-1, 0, 0, 1, 150, 20]), 40.0, 20.0);
    assert_eq!(at(&mirrored, 130, 30), RED);
    assert!(near(at(&mirrored, 160, 30), WHITE, 3));
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-05 the scene walk > [F-FIG-05] clips the children of a frame that clips, and skips hidden and transparent nodes"
#[test]
fn f_fig_05_clips_and_skips_hidden_and_transparent_nodes() {
    // The child spills out of a 100-point frame; hidden and zero-opacity nodes draw nothing
    let framed = |clip: bool| {
        let wide = rect([0.0, 0.0, 200.0, 40.0], red(), json!({}));
        draw(&[frame([0.0, 0.0, 100.0, 100.0], json!({ "clip": clip }), &[wide])])
    };
    let clipped = framed(true);
    assert_eq!(at(&clipped, 50, 20), RED);
    assert!(near(at(&clipped, 150, 20), WHITE, 3));
    assert_eq!(at(&framed(false), 150, 20), RED);
    // Neither of these may leave a mark
    let skipped = draw(&[
        rect([0.0, 0.0, 100.0, 100.0], red(), json!({ "visible": false })),
        rect([100.0, 0.0, 100.0, 100.0], red(), json!({ "opacity": 0 })),
    ]);
    assert!(near(at(&skipped, 50, 50), WHITE, 3));
    assert!(near(at(&skipped, 150, 50), WHITE, 3));
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-05 the scene walk > [F-FIG-12] draws components, component sets and instances as stored (their children are materialised)"
#[test]
fn f_fig_12_draws_components_and_instances_as_stored() {
    // An instance draws its own children; a hidden variant of a set is skipped
    let instance = filled("instance", [20.0, 20.0, 80.0, 80.0], solid(240, 240, 240), json!({ "component": 99 }));
    let instance = Spec { children: vec![rect([10.0, 10.0, 30.0, 30.0], red(), json!({}))], ..instance };
    // A set of two variants
    let variants = [
        filled("component", [0.0, 0.0, 40.0, 40.0], blue(), json!({})),
        filled("component", [50.0, 0.0, 40.0, 40.0], red(), json!({ "visible": false })),
    ];
    let set = boxed("componentSet", [100.0, 100.0, 90.0, 90.0], json!({}), &variants);
    let b = draw(&[instance, set]);
    assert!(near(at(&b, 25, 25), [240, 240, 240], 3));
    assert_eq!(at(&b, 40, 40), RED);
    assert_eq!(at(&b, 120, 120), BLUE);
    assert!(near(at(&b, 170, 120), WHITE, 3));
}

const SQUARE: [f64; 4] = [0.0, 0.0, 200.0, 200.0];

/// A rectangle over the whole screen with a gradient.
fn graded(kind: &str, stops: &[(f64, Value)], from: [f64; 2], to: [f64; 2], width: [f64; 2]) -> Bitmap {
    draw(&[rect(SQUARE, gradient(kind, stops, from, to, width), json!({}))])
}

fn red_to_blue() -> [(f64, Value); 2] {
    [(0.0, rgba(255, 0, 0, 1.0)), (1.0, rgba(0, 0, 255, 1.0))]
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-06 paints > [F-FIG-06] draws linear gradients through the handle frame and honours paint opacity and visibility"
#[test]
fn f_fig_06_draws_linear_gradients_and_honours_opacity() {
    // Red at the top to blue at the bottom; half opacity is pink, a hidden paint draws nothing
    let b = graded("linear", &red_to_blue(), [0.5, 0.0], [0.5, 1.0], [0.0, 0.0]);
    assert!(near(at(&b, 100, 3), [250, 0, 5], 8));
    assert!(near(at(&b, 100, 100), [128, 0, 128], 6));
    assert!(near(at(&b, 100, 197), [5, 0, 250], 8));
    // Opacity and visibility of a paint
    let faint = with(red(), json!({ "opacity": 0.5 }));
    let hidden = with(solid(0, 255, 0), json!({ "visible": false }));
    let half = draw(&[rect(SQUARE, faint, json!({})), rect([0.0, 0.0, 50.0, 50.0], hidden, json!({}))]);
    assert!(near(at(&half, 100, 100), [255, 128, 128], 3));
    assert!(near(at(&half, 20, 20), [255, 128, 128], 3));
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-06 paints > [F-FIG-06] draws radial, angular and diamond gradients"
#[test]
fn f_fig_06_draws_radial_angular_and_diamond_gradients() {
    // Radial from the centre, angular by turn, diamond along the axes
    let radial = graded("radial", &red_to_blue(), [0.5, 0.5], [0.5, 1.0], [1.0, 0.5]);
    assert!(near(at(&radial, 100, 100), RED, 6));
    assert!(near(at(&radial, 100, 197), BLUE, 12));
    // Red at both ends, blue half way round
    let round = [(0.0, rgba(255, 0, 0, 1.0)), (0.5, rgba(0, 0, 255, 1.0)), (1.0, rgba(255, 0, 0, 1.0))];
    let angular = graded("angular", &round, [0.5, 0.5], [1.0, 0.5], [0.5, 1.0]);
    assert!(near(at(&angular, 190, 100), RED, 20));
    assert!(near(at(&angular, 10, 100), BLUE, 20));
    let diamond = graded("diamond", &red_to_blue(), [0.5, 0.5], [1.0, 0.5], [0.5, 1.0]);
    assert!(near(at(&diamond, 100, 100), RED, 6));
    assert!(near(at(&diamond, 190, 100), BLUE, 30));
    assert!(near(at(&diamond, 190, 190), BLUE, 6));
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-06 paints > [F-FIG-06] places an image paint from the archive in the node's box"
#[test]
fn f_fig_06_places_an_image_paint_from_the_archive() {
    // Four pixels show in four quadrants; a missing image draws nothing and is reported
    let quad = png(2, 2, |x, y| match (x, y) {
        (0, 0) => [255, 0, 0, 255],
        (_, 0) => [0, 255, 0, 255],
        (0, _) => [0, 0, 255, 255],
        _ => [255, 255, 255, 255],
    });
    // One picture that exists and one that does not
    let image = |hash: &str| json!({ "type": "image", "image": hash, "scale_mode": "fill", "opacity": 1, "visible": true, "blend": "normal" });
    let nodes = [
        rect([50.0, 50.0, 100.0, 100.0], image("abc"), json!({})),
        rect([0.0, 0.0, 40.0, 40.0], image("gone"), json!({})),
    ];
    let h = open(&nodes, json!({}), &[("abc", &quad)]);
    let b = render(h.as_ref(), 0, 1.0);
    // Each quadrant has its own colour
    let dominant = |p: Rgb, c: usize| p[c] > 200 && p.iter().enumerate().all(|(i, v)| i == c || *v < 80);
    assert!(dominant(at(&b, 75, 75), 0));
    assert!(dominant(at(&b, 125, 75), 1));
    assert!(dominant(at(&b, 75, 125), 2));
    assert!(near(at(&b, 20, 20), WHITE, 3));
    assert_eq!(count_of(h.as_ref(), WarningCode::ImageSkipped), 1);
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-07 strokes > [F-FIG-07] aligns strokes inside, centred or outside the outline"
#[test]
fn f_fig_07_aligns_strokes() {
    // A 20-wide stroke on the square 50..150, probed on both sides of its left edge
    let ink = |align: &str| {
        let stroke = stroke_of(20.0, align, json!({}));
        let b = draw(&[stroked("rectangle", [50.0, 50.0, 100.0, 100.0], stroke, json!({}))]);
        [near(at(&b, 45, 100), BLACK, 20), near(at(&b, 55, 100), BLACK, 20)]
    };
    // Outside the edge, then inside it
    assert_eq!(ink("center"), [true, true]);
    assert_eq!(ink("inside"), [false, true]);
    assert_eq!(ink("outside"), [true, false]);
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-07 strokes > [F-FIG-07] draws per-side weights, dashes and round caps"
#[test]
fn f_fig_07_draws_per_side_weights_dashes_and_caps() {
    // Only the top side has a weight; a dashed line alternates; a round cap reaches past the end
    let top = stroke_of(2.0, "inside", json!({ "sides": [10, 0, 0, 0] }));
    let sides = draw(&[stroked("rectangle", [50.0, 50.0, 100.0, 100.0], top, json!({}))]);
    assert!(near(at(&sides, 100, 55), BLACK, 3));
    assert!(near(at(&sides, 55, 100), WHITE, 3));
    // Twenty on, twenty off
    let dashes = stroke_of(10.0, "center", json!({ "dashes": [20, 20] }));
    let dashed = draw(&[stroked("line", [20.0, 100.0, 160.0, 0.0], dashes, json!({}))]);
    assert!(near(at(&dashed, 30, 100), BLACK, 20));
    assert!(near(at(&dashed, 50, 100), WHITE, 20));
    assert!(near(at(&dashed, 70, 100), BLACK, 20));
    // Just before the start of the line
    let bare_end = |cap: &str| {
        let stroke = stroke_of(20.0, "center", json!({ "cap_start": cap, "cap_end": cap }));
        let b = draw(&[stroked("line", [60.0, 100.0, 80.0, 0.0], stroke, json!({}))]);
        near(at(&b, 55, 100), WHITE, 20)
    };
    assert!(bare_end("none"));
    assert!(!bare_end("round"));
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-08 opacity, blend and masks > [F-FIG-08] composites a node's opacity as a whole layer, and blends with the separable modes"
#[test]
fn f_fig_08_composites_opacity_as_a_layer_and_blends() {
    // Two overlapping children of a half-transparent frame show as one layer; multiply of cyan on yellow is green
    let children =
        [rect([20.0, 20.0, 100.0, 100.0], red(), json!({})), rect([80.0, 80.0, 100.0, 100.0], blue(), json!({}))];
    let b = draw(&[frame(SQUARE, json!({ "opacity": 0.5 }), &children)]);
    assert!(near(at(&b, 40, 40), [255, 128, 128], 3));
    assert!(near(at(&b, 100, 100), [128, 128, 255], 3));
    // Cyan multiplied onto yellow
    let m = draw(&[
        rect(SQUARE, solid(255, 255, 0), json!({})),
        rect([50.0, 50.0, 100.0, 100.0], solid(0, 255, 255), json!({ "blend": "multiply" })),
    ]);
    assert!(near(at(&m, 100, 100), GREEN, 3));
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-08 opacity, blend and masks > [F-FIG-08] masks the layers above a mask node by its shape"
#[test]
fn f_fig_08_masks_the_layers_above_a_mask() {
    // A circle mask cuts the square above it, not the one below
    let circle = json!({ "is_mask": true, "start": 0, "sweep": TAU, "inner": 0 });
    let b = draw(&[
        rect([0.0, 0.0, 200.0, 40.0], blue(), json!({})),
        filled("ellipse", [50.0, 50.0, 100.0, 100.0], black(), circle),
        rect(SQUARE, red(), json!({})),
    ]);
    // Inside the circle, outside it, and below the mask
    assert_eq!(at(&b, 100, 100), RED);
    assert!(near(at(&b, 20, 120), WHITE, 3));
    assert_eq!(at(&b, 20, 20), BLUE);
}

/// An 80-point square in the middle with effects.
fn with_effects(effects: &[Value], fill: Value) -> Bitmap {
    draw(&[rect([60.0, 60.0, 80.0, 80.0], fill, json!({ "effects": effects }))])
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-09 effects > [F-FIG-09] casts a drop shadow under a node, offset, spread and knocked out behind it"
#[test]
fn f_fig_09_casts_a_drop_shadow() {
    // Offset, spread, and a translucent fill that shows the shadow behind it only when asked
    let shadow = |dx: f64, extra: Value| drop_shadow(rgba(0, 0, 0, 1.0), dx, 0.0, 0.0, extra);
    let b = with_effects(&[shadow(30.0, json!({}))], red());
    assert!(near(at(&b, 160, 100), BLACK, 6));
    assert!(near(at(&b, 180, 100), WHITE, 6));
    let wide = with_effects(&[shadow(30.0, json!({ "spread": 10 }))], red());
    assert!(near(at(&wide, 175, 100), BLACK, 6));
    // The fill itself is see-through here
    let glass = with(red(), json!({ "color": rgba(255, 0, 0, 0.3) }));
    let knocked = with_effects(&[shadow(0.0, json!({ "spread": 10 }))], glass.clone());
    let behind = with_effects(&[shadow(0.0, json!({ "spread": 10, "show_behind": true }))], glass);
    assert!(at(&knocked, 100, 100)[1] > 160);
    assert!(at(&behind, 100, 100)[1] < at(&knocked, 100, 100)[1] - 20);
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-09 effects > [F-FIG-09] draws inner shadows inside the edge and blurs the layer"
#[test]
fn f_fig_09_draws_inner_shadows_and_layer_blur() {
    // An inner shadow darkens the top edge; a layer blur softens the edge of a dark square
    let shadow = drop_shadow(rgba(0, 0, 0, 1.0), 0.0, 12.0, 6.0, json!({ "type": "innerShadow" }));
    let inner = with_effects(&[shadow], solid(255, 255, 255));
    assert!(at(&inner, 100, 62)[0] < 120);
    assert!(at(&inner, 100, 130)[0] > 240);
    // A blurred edge is half way between
    let blur = json!({ "type": "layerBlur", "radius": 20, "blur_type": "uniform", "visible": true });
    let blurred = with_effects(&[blur], black());
    let edge = at(&blurred, 60, 100)[0];
    assert!(edge > 90 && edge < 170, "{edge}");
    assert!(at(&blurred, 100, 100)[0] < 60);
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-09 effects > [F-FIG-09] blurs the backdrop under a node's shape (background blur) and reports the glass shader as approximated"
#[test]
fn f_fig_09_blurs_the_backdrop_and_reports_glass() {
    // Red left, blue right: smooth under the blurring veil, sharp outside it
    let back = [rect([0.0, 0.0, 100.0, 200.0], red(), json!({})), rect([100.0, 0.0, 100.0, 200.0], blue(), json!({}))];
    // A faint white square across the split
    let veil = |effects: Value| {
        let paint = with(solid(255, 255, 255), json!({ "color": rgba(255, 255, 255, 0.1) }));
        rect([50.0, 50.0, 100.0, 100.0], paint, json!({ "effects": effects }))
    };
    let blur = json!([{ "type": "backgroundBlur", "radius": 40, "blur_type": "uniform", "visible": true }]);
    let b = draw(&[back[0].clone(), back[1].clone(), veil(blur)]);
    let inside = at(&b, 98, 100);
    assert!(inside[0] < 235 && inside[2] > 40, "{inside:?}");
    assert!(near(at(&b, 20, 100), RED, 3));
    assert!(near(at(&b, 98, 20), RED, 3));
    // Both are reported as not drawn
    let glass = json!([
        { "type": "glass", "light_angle": -45, "light_intensity": 0.7, "refraction": 0.6, "depth": 24,
          "dispersion": 0.3, "frost": 18, "splay": 0.2, "visible": true },
        { "type": "noise", "visible": true }
    ]);
    let h = open(&[back[0].clone(), back[1].clone(), veil(glass)], json!({}), &[]);
    render(h.as_ref(), 0, 1.0);
    let warning = Warning { code: WarningCode::EffectNotDrawn, count: 2 };
    assert!(h.warnings().contains(&warning), "{:?}", h.warnings());
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-10 boolean operations > [F-FIG-10] combines the operands' shapes: union, subtract, intersect and exclude"
#[test]
fn f_fig_10_combines_the_operands() {
    // Squares A (20..120) and B (80..180): only-A, the overlap and only-B are probed
    let probe = |op: &str| {
        let operands = [
            rect([20.0, 20.0, 100.0, 100.0], black(), json!({})),
            rect([80.0, 80.0, 100.0, 100.0], black(), json!({})),
        ];
        let node = boxed("booleanOp", SQUARE, json!({ "op": op, "fills": [red()] }), &operands);
        let b = draw(&[node]);
        [(40, 40), (100, 100), (160, 160)].map(|(x, y)| near(at(&b, x, y), RED, 12))
    };
    // Only A, both, only B
    assert_eq!(probe("union"), [true, true, true]);
    assert_eq!(probe("subtract"), [true, false, false]);
    assert_eq!(probe("intersect"), [false, true, false]);
    assert_eq!(probe("exclude"), [true, false, true]);
}

/// The box of dark pixels and their number.
struct Ink {
    x0: u32,
    x1: u32,
    y0: u32,
    y1: u32,
    n: u32,
}

fn ink(b: &Bitmap) -> Ink {
    let mut found = Ink { x0: u32::MAX, x1: 0, y0: u32::MAX, y1: 0, n: 0 };
    // Dark is a red channel under half
    for y in 0..b.height {
        for x in (0..b.width).filter(|&x| at(b, x, y)[0] < 128) {
            found = Ink {
                x0: found.x0.min(x),
                x1: found.x1.max(x),
                y0: found.y0.min(y),
                y1: found.y1.max(y),
                n: found.n + 1,
            };
        }
    }
    // A test of nothing would pass for the wrong reason
    assert!(found.n > 0, "nothing dark");
    found
}

/// A text node at size 24 with a fill, extra node members and style members.
fn words(at: [f64; 4], characters: &str, extra: Value, style: Value) -> Spec {
    text_node(at, characters, 24.0, black(), extra, style)
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-11 text > [F-FIG-11] draws text from the stored box: glyph ink at the box's top left, in the fill colour"
#[test]
fn f_fig_11_draws_text_from_the_stored_box() {
    // A label at (20, 30): ink starts near its left edge and below its top; a red fill makes red glyphs
    let place = [20.0, 30.0, 160.0, 30.0];
    let i = ink(&draw(&[words(place, "Hello", json!({}), json!({}))]));
    assert!(i.n > 150);
    assert!((18..=28).contains(&i.x0), "{}", i.x0);
    assert!(i.y0 > 30 && i.y1 < 62);
    // The same place with a red fill
    let c = draw(&[text_node(place, "Hello", 24.0, red(), json!({}), json!({}))]);
    assert!(at(&c, i.x0 + 4, (i.y0 + i.y1) / 2)[0] > 0);
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-11 text > [F-FIG-11] wraps inside the box width, aligns, spaces letters, and applies case and decoration"
#[test]
fn f_fig_11_wraps_aligns_spaces_and_decorates() {
    // A narrow box wraps; centring, letter spacing, upper case and underline change the ink
    let long = "The quick brown fox jumps over the lazy dog";
    let node = text_node([20.0, 20.0, 100.0, 160.0], long, 18.0, black(), json!({}), json!({}));
    let lines = open(&[node], json!({}), &[]).text_runs(0);
    assert!(lines.len() >= 3);
    assert!(lines.iter().all(|r| r.rect.w <= 101.0 && r.rect.x >= 19.0));
    // Centred in a box as wide as the screen
    let mid = words([0.0, 50.0, 200.0, 30.0], "Mid", json!({ "align_h": "center" }), json!({}));
    let centred = ink(&draw(&[mid]));
    assert!((f64::from(centred.x0 + centred.x1) / 2.0 - 100.0).abs() < 6.0);
    // The same word with one style changed
    let styled = |text: &str, style: Value| ink(&draw(&[words([10.0, 50.0, 190.0, 30.0], text, json!({}), style)]));
    let width = |style: Value| {
        let i = styled("Width", style);
        i.x1 - i.x0
    };
    let spaced = json!({ "letter_spacing": { "unit": "percent", "value": 30 } });
    assert!(width(spaced) > width(json!({})) + 15);
    assert!(styled("nnnn", json!({ "case": "upper" })).y0 < styled("nnnn", json!({})).y0);
    assert!(styled("Under", json!({ "decoration": "underline" })).n > styled("Under", json!({})).n);
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-11 text > [F-FIG-13] reports text lines as runs with exact character edges, finds, hit-tests, selects and copies"
#[test]
fn f_fig_13_reports_runs_finds_hits_selects_and_copies() {
    // One upright line and one turned text: only the upright one has a run
    let turned = fig(
        "text",
        json!({ "transform": [0, 1, -1, 0, 150, 100], "width": 80, "height": 20, "characters": "turned",
            "fills": [black()], "style": { "font_family": "Inter", "font_style": "Regular", "font_size": 14 } }),
        &[],
    );
    let h = open(&[words([20.0, 40.0, 160.0, 30.0], "Hello world", json!({}), json!({})), turned], json!({}), &[]);
    // Runs and their edges
    let runs = h.text_runs(0);
    assert_eq!(runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["Hello world"]);
    let run = &runs[0];
    assert_eq!(run.edges_pt.len(), "Hello world".len() + 1);
    assert!((run.rect.x - 20.0).abs() < 0.001);
    // Find starts at the edge of the sixth character
    let find = |query: &str, match_case: bool| {
        let options = FindOptions { match_case, whole_word: false, max_results: None };
        h.find(query, &options, &CancelToken::default()).unwrap()
    };
    let hits = find("world", false);
    assert_eq!(hits.len(), 1);
    let FindHit::Paged { rect: found, .. } = &hits[0] else { panic!("not a page hit") };
    assert!((found.x - run.edges_pt[6]).abs() < 0.001);
    assert_eq!(find("WORLD", true).len(), 0);
    // A point, a selection and copying
    let hit = h.hit_test(0, PointPt { x: run.rect.x + 3.0, y: run.rect.y + 5.0 }).unwrap();
    assert_eq!(hit.pos.map(|p| (p.page, p.run)), Some((0, 0)));
    let pos = |offset: u32| Pos { page: 0, run: 0, offset };
    let selection = h.selection_rects(pos(0), pos(5));
    assert!((selection[0].rect.w - (run.edges_pt[5] - run.edges_pt[0])).abs() < 0.001);
    assert_eq!(h.text(Some((pos(6), pos(11)))), "world");
    assert_eq!(h.text(None), "Hello world");
}

// Ported: packages/engine-ts/test/design-render.test.ts "F-FIG-15 view > [F-FIG-15] draws on the paper theme, scales, and renders tiles equal to the same area of the whole page"
#[test]
fn f_fig_15_draws_on_paper_scales_and_tiles() {
    // Dark paper remaps the white of the frame; a tile is the crop of the full render
    let nodes = [
        rect([40.0, 40.0, 80.0, 80.0], red(), json!({})),
        words([20.0, 150.0, 160.0, 30.0], "Tile", json!({}), json!({})),
    ];
    let mut h = open(&nodes, json!({ "fills": [solid(255, 255, 255)] }), &[]);
    h.set_view(PdfView { paper: PaperTheme::Dark });
    assert!(near(at(&render(h.as_ref(), 0, 1.0), 190, 10), BLACK, 3));
    h.set_view(PdfView { paper: PaperTheme::Light });
    // Twice the size, and a part of it
    let full = render(h.as_ref(), 0, 2.0);
    assert_eq!((full.width, full.height), (400, 400));
    let area = RectPt { x: 50.0, y: 50.0, w: 60.0, h: 40.0 };
    let request = AreaRenderRequest { page: 0, scale: 2.0, area };
    let tile = h.render_area(&request, &CancelToken::default()).unwrap();
    assert_eq!((tile.width, tile.height), (120, 80));
    // Sampled every seventh pixel
    let wrong = (0..80).step_by(7).flat_map(|y| (0..120).step_by(7).map(move |x| (x, y)));
    assert_eq!(wrong.filter(|&(x, y)| !near(at(&tile, x, y), at(&full, x + 100, y + 100), 1)).count(), 0);
}
