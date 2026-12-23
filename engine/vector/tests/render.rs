//! Vector rendering (F-VEC-03 … 10, 14, 15, 19): artboards, geometry, colour, the appearance stack, gradients, layers and
//! clips, transparency, effects, images, patterns, paper themes and tiles. Artboards are 200 × 200 points at scale 1, so
//! the document point (x, y) is the device pixel (x, y).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::*;
use serde_json::{Value, json};
use vd_contracts::{
    AreaRenderRequest, Bitmap, CancelToken, PaperTheme, PdfView, RectPt, SizePt, VectorHandle, WarningCode,
};

fn black_fill() -> Value {
    colour(0, 0, 0)
}

/// One artboard with its own colour.
fn coloured_board() -> Value {
    let board = with(artboard(0.0, 0.0, 100.0, 100.0, "A"), json!({ "color": rgb(10, 20, 30) }));
    json!({ "artboards": [board] })
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-03 artboards > [F-VEC-03] makes one page per artboard, sized from its rectangle, with the art of that artboard"
#[test]
fn f_vec_03_makes_one_page_per_artboard_with_its_art() {
    // Two artboards side by side: each page shows only what lies over it, moved to the page's origin
    let boards = json!([artboard(0.0, 0.0, 300.0, 100.0, "Poster"), artboard(400.0, 0.0, 500.0, 200.0, "Card")]);
    let nodes = [boxed(10.0, 10.0, 60.0, 60.0, &[red()]), boxed(410.0, 20.0, 460.0, 70.0, &[blue()])];
    let h = vector(&of(&nodes, json!({ "artboards": boards })));
    assert_eq!(h.page_count(), 2);
    assert_eq!(h.page_size(0).unwrap(), SizePt { w: 300.0, h: 100.0 });
    assert_eq!(h.page_size(1).unwrap(), SizePt { w: 100.0, h: 200.0 });
    let (a, b) = (render(h.as_ref(), 0, 1.0), render(h.as_ref(), 1, 1.0));
    assert_eq!([a.width, a.height, b.width, b.height], [300, 100, 100, 200]);
    // The red box is on the first artboard only, the blue one (moved by -400) on the second only
    assert_eq!(at(&a, 30, 30), RED);
    assert_eq!(at(&b, 30, 30), BLUE);
    assert!(near(at(&a, 80, 30), WHITE, 3));
    let titles: Vec<String> = h.outline().into_iter().map(|o| o.title).collect();
    assert_eq!(titles, ["Poster", "Card"]);
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-03 artboards > [F-VEC-03] cuts art at the artboard edge and paints the artboard's own colour"
#[test]
fn f_vec_03_cuts_art_at_the_edge_and_paints_the_artboard_colour() {
    // A rectangle past the artboard is clipped by the bitmap; the artboard colour fills the page first
    let b = draw_with(&[boxed(-50.0, -50.0, 250.0, 250.0, &[red()])], coloured_board());
    assert_eq!(b.width, 100);
    assert_eq!(at(&b, 99, 99), RED);
    let c = draw_with(&[boxed(20.0, 20.0, 40.0, 40.0, &[red()])], coloured_board());
    assert!(near(at(&c, 80, 80), [10, 20, 30], 3));
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-03 artboards > [F-VEC-03] gives a document without artboards one around its content"
#[test]
fn f_vec_03_gives_a_document_without_artboards_one_around_its_content() {
    let h = vector(&of(&[boxed(100.0, 100.0, 180.0, 160.0, &[red()])], json!({ "artboards": [] })));
    // The page is the content's box
    assert_eq!(h.page_count(), 1);
    assert_eq!(h.page_size(0).unwrap(), SizePt { w: 80.0, h: 60.0 });
    assert_eq!(at(&render(h.as_ref(), 0, 1.0), 40, 30), RED);
}

#[test]
fn f_vec_03_gives_an_empty_document_a_letter_page_and_refuses_a_page_past_the_end() {
    let h = vector(&of(&[], json!({ "artboards": [] })));
    assert_eq!(h.page_size(0).unwrap(), SizePt { w: 612.0, h: 792.0 });
    // Past the end: an error for size and render, nothing for the rest
    assert_eq!(h.page_size(1).unwrap_err().class_name(), "ValidationError");
    assert!(h.render(&vd_contracts::PageRenderRequest { page: 1, scale: 1.0 }, &CancelToken::default()).is_err());
    assert!(h.text_runs(1).is_empty());
    assert!(h.links(0).is_empty());
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-04 geometry > [F-VEC-04] draws curves from anchors with handles, and closes an open path to fill it"
#[test]
fn f_vec_04_draws_curves_and_closes_an_open_path_to_fill_it() {
    // A circle from four Bézier anchors, and an open triangle filled as if closed
    let open_triangle = poly(&[(10.0, 150.0), (60.0, 150.0), (35.0, 190.0)], false);
    let b = draw(&[path(circle(100.0, 100.0, 50.0), &[red()]), path(open_triangle, &[blue()])]);
    assert_eq!(at(&b, 100, 100), RED);
    assert!(near(at(&b, 55, 55), WHITE, 3));
    assert_eq!(at(&b, 100, 52), RED);
    assert_eq!(at(&b, 35, 160), BLUE);
}

/// Two same-direction squares, one inside the other.
fn two_squares() -> Value {
    let mut outer = rect(20.0, 20.0, 180.0, 180.0);
    let inner = rect(60.0, 60.0, 140.0, 140.0)["subpaths"][0].clone();
    // Both in one path
    outer["subpaths"].as_array_mut().unwrap().push(inner);
    outer
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-04 geometry > [F-VEC-04] fills with the non-zero and the even-odd rule, and reads version-1 {x, y} points"
#[test]
fn f_vec_04_fills_nonzero_and_even_odd_and_reads_old_points() {
    // Non-zero fills the inner square, even-odd leaves a hole
    let nz = draw(&[path(two_squares(), &[red()])]);
    let eo = draw(&[node(json!({ "type": "path", "path": two_squares(), "rule": "EvenOdd" }), &[red()])]);
    assert_eq!(at(&nz, 100, 100), RED);
    assert_eq!(at(&eo, 100, 100), WHITE);
    assert_eq!(at(&eo, 30, 30), RED);
    // The old point spelling draws the same
    let anchors: Vec<Value> =
        [(20, 20), (180, 20), (180, 180), (20, 180)].iter().map(|(x, y)| json!({ "p": { "x": x, "y": y } })).collect();
    let v1 = json!({ "subpaths": [{ "closed": true, "anchors": anchors }] });
    assert_eq!(at(&draw(&[path(v1, &[red()])]), 100, 100), RED);
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-04 geometry > [F-VEC-04] paints the members of a compound path as one shape"
#[test]
fn f_vec_04_paints_a_compound_path_as_one_shape() {
    // The members' subpaths with the compound's appearance and rule
    let members = [path(rect(20.0, 20.0, 180.0, 180.0), &[]), path(rect(60.0, 60.0, 140.0, 140.0), &[])];
    let b = draw(&[node(json!({ "type": "compound", "children": members, "rule": "EvenOdd" }), &[red()])]);
    assert_eq!(at(&b, 30, 30), RED);
    assert_eq!(at(&b, 100, 100), WHITE);
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-05 colour > [F-VEC-05] converts CMYK, gray (ink) and Lab to sRGB, and applies object opacity"
#[test]
fn f_vec_05_converts_cmyk_gray_and_lab_and_applies_opacity() {
    let swatch = |x: f64, color: Value| boxed(x, 0.0, x + 20.0, 20.0, &[fill(solid(color))]);
    // CMYK (1-c)(1-k); gray k is ink, so 0 is white; Lab 50/0/0 is a mid gray
    let b = draw(&[
        swatch(0.0, json!({ "model": "cmyk", "c": 1, "m": 0, "y": 0, "k": 0 })),
        swatch(20.0, json!({ "model": "cmyk", "c": 0, "m": 0, "y": 0, "k": 1 })),
        swatch(40.0, json!({ "model": "gray", "k": 0.5 })),
        swatch(60.0, json!({ "model": "gray", "k": 0 })),
        swatch(80.0, json!({ "model": "lab", "l": 50, "a": 0, "b": 0 })),
        with(swatch(100.0, rgb(255, 0, 0)), json!({ "opacity": 0.5 })),
    ]);
    // Cyan, black, two grays, mid gray, half red
    assert!(near(at(&b, 10, 10), [0, 255, 255], 3));
    assert!(near(at(&b, 30, 10), BLACK, 3));
    assert!(near(at(&b, 50, 10), [128, 128, 128], 3));
    assert!(near(at(&b, 70, 10), WHITE, 3));
    assert!(near(at(&b, 90, 10), [119, 119, 119], 6));
    assert!(near(at(&b, 110, 10), [255, 128, 128], 3));
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-06 appearance stack > [F-VEC-06] paints fills and strokes in stack order and skips hidden and empty items"
#[test]
fn f_vec_06_paints_in_stack_order_and_skips_hidden_and_empty_items() {
    // A 20-point stroke over the fill covers the edge; a hidden fill and a "none" stroke change nothing
    let items = [
        red(),
        stroke(solid(rgb(0, 0, 255)), 20.0),
        with(colour(0, 255, 0), json!({ "visible": false })),
        stroke(none(), 30.0),
    ];
    let b = draw(&[boxed(50.0, 50.0, 150.0, 150.0, &items)]);
    // Fill inside, stroke on the edge, paper outside
    assert_eq!(at(&b, 100, 100), RED);
    assert_eq!(at(&b, 55, 100), BLUE);
    assert!(near(at(&b, 45, 100), BLUE, 3));
    assert!(near(at(&b, 35, 100), WHITE, 3));
}

/// A horizontal black line 100 points down with the stroke members of `extra`.
fn line(x0: f64, x1: f64, width: f64, extra: Value) -> Bitmap {
    let points = poly(&[(x0, 100.0), (x1, 100.0)], false);
    draw(&[path(points, &[with(stroke(solid(rgb(0, 0, 0)), width), extra)])])
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-06 appearance stack > [F-VEC-06] strokes with caps, joins and dashes"
#[test]
fn f_vec_06_strokes_with_caps_joins_and_dashes() {
    // The butt cap stops at 60, the round and square caps reach to about 50
    let cap = |cap: &str| line(60.0, 140.0, 20.0, json!({ "cap": cap }));
    assert!(near(at(&cap("Butt"), 55, 100), WHITE, 20));
    assert!(!near(at(&cap("Round"), 55, 100), WHITE, 20));
    assert!(!near(at(&cap("Square"), 55, 100), WHITE, 20));
    // Dashes [20 20]: on at 30, off at 50, on at 70; an invalid pattern draws solid
    let dashed = line(20.0, 180.0, 10.0, json!({ "dash": { "pattern": [20, 20], "offset": 0 } }));
    assert!(near(at(&dashed, 30, 100), BLACK, 20));
    assert!(near(at(&dashed, 50, 100), WHITE, 20));
    assert!(near(at(&dashed, 70, 100), BLACK, 20));
    let bad = line(20.0, 180.0, 10.0, json!({ "dash": { "pattern": [0, 0], "offset": 0 } }));
    assert!(near(at(&bad, 50, 100), BLACK, 20));
}

#[test]
fn f_vec_06_joins_and_miter_limit_shape_the_corner() {
    // The outer corner of a right angle: the miter reaches it, round and bevel joins and a small miter limit do not
    let corner = |extra: Value| {
        let bend = poly(&[(20.0, 100.0), (100.0, 100.0), (100.0, 180.0)], false);
        let b = draw(&[path(bend, &[with(stroke(solid(rgb(0, 0, 0)), 30.0), extra)])]);
        [at(&b, 113, 86)[0], at(&b, 108, 91)[0]]
    };
    // Far point, then a point only the bevel leaves bare
    assert!(corner(json!({ "join": "Miter" }))[0] < 60);
    assert!(corner(json!({ "join": "Round" }))[0] > 200);
    assert!(corner(json!({ "join": "Round" }))[1] < 60);
    assert!(corner(json!({ "join": "Bevel" }))[1] > 200);
    assert!(corner(json!({ "join": "Miter", "miter_limit": 1 }))[0] > 200);
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-06 appearance stack > [F-VEC-06] aligns a stroke inside or outside a closed shape"
#[test]
fn f_vec_06_aligns_a_stroke_inside_or_outside_a_closed_shape() {
    // Centred it straddles the edge, inside stays within, outside stays without
    let probe = |align: &str| {
        let item = with(stroke(solid(rgb(0, 0, 0)), 20.0), json!({ "align": align }));
        let b = draw(&[boxed(50.0, 50.0, 150.0, 150.0, &[item])]);
        [near(at(&b, 45, 100), BLACK, 20), near(at(&b, 55, 100), BLACK, 20)]
    };
    // Probes 5 points either side of the edge
    assert_eq!(probe("Center"), [true, true]);
    assert_eq!(probe("Inside"), [false, true]);
    assert_eq!(probe("Outside"), [true, false]);
}

const AB: [(f64, [u8; 3], f64); 2] = [(0.0, [255, 0, 0], 1.0), (1.0, [0, 0, 255], 1.0)];

fn stops(of: [(f64, [u8; 3], f64); 2]) -> Vec<(f64, Value, f64)> {
    of.iter().map(|(o, [r, g, b], a)| (*o, rgb(*r, *g, *b), *a)).collect()
}

/// The whole artboard filled with `paint`.
fn flood(paint: Value) -> Bitmap {
    draw(&[boxed(0.0, 0.0, 200.0, 200.0, &[fill(paint)])])
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-07 gradients > [F-VEC-07] fits a linear gradient to the box at its angle"
#[test]
fn f_vec_07_fits_a_linear_gradient_to_the_box_at_its_angle() {
    // Angle 0 runs left to right; 90 runs bottom to top
    let lr = flood(gradient("Linear", &stops(AB), 0.0));
    assert!(near(at(&lr, 2, 100), [250, 0, 5], 8));
    assert!(near(at(&lr, 100, 100), [128, 0, 128], 6));
    assert!(near(at(&lr, 197, 100), [5, 0, 250], 8));
    // Degrees are counter-clockwise
    let up = flood(gradient("Linear", &stops(AB), 90.0));
    assert!(near(at(&up, 100, 197), [250, 0, 5], 8));
    assert!(near(at(&up, 100, 3), [5, 0, 250], 8));
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-07 gradients > [F-VEC-07] draws radial gradients from the centre out, with a placed geometry when the file has one"
#[test]
fn f_vec_07_draws_radial_gradients_and_placed_geometry() {
    // Radial: the first stop at the centre, the last at half the larger side
    let radial = flood(gradient("Radial", &stops(AB), 0.0));
    assert!(near(at(&radial, 100, 100), RED, 6));
    assert!(near(at(&radial, 100, 5), [13, 0, 242], 14));
    // A placed gradient ignores the box
    let geom = json!({ "geom": { "start": { "x": 0, "y": 0 }, "end": { "x": 100, "y": 0 } } });
    let placed = flood(with(gradient("Linear", &stops(AB), 0.0), geom));
    assert!(near(at(&placed, 50, 100), [128, 0, 128], 8));
    assert!(near(at(&placed, 150, 100), BLUE, 6));
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-07 gradients > [F-VEC-07] honours stop opacity and midpoints, and gradients on strokes"
#[test]
fn f_vec_07_honours_stop_opacity_midpoints_and_gradient_strokes() {
    // A transparent first stop shows the paper
    let fade = flood(gradient("Linear", &stops([(0.0, [255, 0, 0], 0.0), (1.0, [255, 0, 0], 1.0)]), 0.0));
    assert!(near(at(&fade, 2, 100), WHITE, 8));
    assert!(near(at(&fade, 197, 100), RED, 8));
    // Midpoint 0.25: the half-way colour sits a quarter of the way along
    let mid_stops = json!([
        { "offset": 0, "color": rgb(0, 0, 0), "opacity": 1, "midpoint": 0.25 },
        { "offset": 1, "color": rgb(255, 255, 255), "opacity": 1, "midpoint": 0.5 }
    ]);
    let mid = flood(json!({ "type": "gradient", "gradient": { "kind": "Linear", "stops": mid_stops }, "angle": 0 }));
    assert!(near(at(&mid, 50, 100), [128, 128, 128], 8));
    // A stroke takes a gradient too, placed over the stroke's box
    let item = stroke(gradient("Linear", &stops(AB), 0.0), 20.0);
    let s = draw(&[path(poly(&[(0.0, 100.0), (200.0, 100.0)], false), &[item])]);
    assert!(near(at(&s, 10, 100), RED, 30));
    assert!(near(at(&s, 190, 100), BLUE, 30));
}

/// A mesh corner of one colour with no handles.
fn corner(x: f64, y: f64, color: Value) -> Value {
    let zero = json!({ "x": 0, "y": 0 });
    json!({ "p": { "x": x, "y": y }, "color": color, "opacity": 1, "handles": [zero, zero, zero, zero] })
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-07 gradient meshes > [F-VEC-07] draws a gradient mesh: each patch blends its four corner colours bilinearly"
#[test]
fn f_vec_07_draws_a_gradient_mesh() {
    let points = [
        corner(20.0, 20.0, rgb(255, 0, 0)),
        corner(180.0, 20.0, rgb(0, 255, 0)),
        corner(20.0, 180.0, rgb(0, 0, 255)),
        corner(180.0, 180.0, rgb(255, 255, 255)),
    ];
    // The middle is the mean of the four corners, each corner shows its colour
    let b = draw(&[node(json!({ "type": "mesh", "rows": 1, "cols": 1, "points": points }), &[])]);
    assert!(near(at(&b, 100, 100), [128, 128, 128], 6));
    assert!(at(&b, 25, 25)[0] > 180);
    assert!(at(&b, 25, 25)[1] < 60);
    assert!(at(&b, 175, 175).iter().all(|v| *v > 190));
    assert!(near(at(&b, 10, 10), WHITE, 3));
    // The wrong number of points draws nothing and is reported
    // A mesh whose points do not match
    let short = json!({ "type": "mesh", "rows": 2, "cols": 2, "points": [corner(0.0, 0.0, rgb(0, 0, 0))] });
    let bad = open(&[node(short, &[])]);
    assert!(near(at(&render(bad.as_ref(), 0, 1.0), 100, 100), WHITE, 3));
    assert!(warned(bad.as_ref(), WarningCode::FeatureNotSupported));
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-08 layers, groups and clips > [F-VEC-08] skips hidden objects, template layers and guides"
#[test]
fn f_vec_08_skips_hidden_objects_template_layers_and_guides() {
    let hidden = with(boxed(0.0, 0.0, 100.0, 100.0, &[red()]), json!({ "visible": false }));
    let guide = node(json!({ "type": "path", "path": rect(100.0, 0.0, 200.0, 100.0), "guide": true }), &[red()]);
    let shown = layer(&[hidden, guide, boxed(0.0, 100.0, 100.0, 200.0, &[red()])]);
    // A template layer is never drawn
    let template = layer_kind(&[boxed(100.0, 100.0, 200.0, 200.0, &[red()])], json!({ "template": true }));
    // Only the visible box is drawn
    let h = vector(&bytes(&doc(&[shown, template], json!({}))));
    let b = render(h.as_ref(), 0, 1.0);
    assert!(near(at(&b, 50, 50), WHITE, 3) && near(at(&b, 150, 50), WHITE, 3) && near(at(&b, 150, 150), WHITE, 3));
    assert_eq!(at(&b, 50, 150), RED);
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-08 layers, groups and clips > [F-VEC-08] clips a group by its first object, nested clips intersect"
#[test]
fn f_vec_08_clips_a_group_by_its_first_object_and_nested_clips_intersect() {
    // The circle clips the square that covers the artboard
    let square = || boxed(0.0, 0.0, 200.0, 200.0, &[red()]);
    let b = draw(&[clip_group(path(circle(100.0, 100.0, 50.0), &[]), &[square()])]);
    assert_eq!(at(&b, 100, 100), RED);
    assert!(near(at(&b, 30, 30), WHITE, 3));
    // A second clip group inside narrows it to a band
    let band = clip_group(boxed(0.0, 90.0, 200.0, 110.0, &[]), &[square()]);
    let c = draw(&[clip_group(path(circle(100.0, 100.0, 50.0), &[]), &[band])]);
    assert_eq!(at(&c, 100, 100), RED);
    assert!(near(at(&c, 100, 60), WHITE, 3));
    assert!(near(at(&c, 20, 100), WHITE, 3));
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-09 transparency > [F-VEC-09] composites a group's opacity as a whole, not per object"
#[test]
fn f_vec_09_composites_group_opacity_as_a_whole() {
    let pair = || [boxed(20.0, 20.0, 120.0, 120.0, &[red()]), boxed(80.0, 80.0, 180.0, 180.0, &[blue()])];
    // The overlap shows the top colour at 50 %, not a mix of both
    let b = draw(&[with(group(&pair()), json!({ "opacity": 0.5 }))]);
    assert!(near(at(&b, 50, 50), [255, 128, 128], 3));
    assert!(near(at(&b, 100, 100), [128, 128, 255], 3));
    // The same opacity on each lets the lower one show through
    let each = draw(&pair().map(|n| with(n, json!({ "opacity": 0.5 }))));
    assert!(near(at(&each, 100, 100), [128, 64, 191], 4));
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-09 transparency > [F-VEC-09] blends with the separable blend modes and notes the ones it cannot draw"
#[test]
fn f_vec_09_blends_and_notes_the_modes_it_cannot_draw() {
    let back = || boxed(0.0, 0.0, 200.0, 200.0, &[colour(255, 255, 0)]);
    let front = |mode: &str| with(boxed(50.0, 50.0, 150.0, 150.0, &[colour(0, 255, 255)]), json!({ "blend": mode }));
    // Multiply of cyan over yellow is green; Hue draws as Normal and is reported
    assert!(near(at(&draw(&[back(), front("Multiply")]), 100, 100), GREEN, 3));
    let h = open(&[back(), front("Hue")]);
    assert!(near(at(&render(h.as_ref(), 0, 1.0), 100, 100), [0, 255, 255], 3));
    assert!(warned(h.as_ref(), WarningCode::FeatureNotSupported));
}

#[test]
fn f_vec_09_draws_each_separable_blend_mode() {
    // A gray-blue over orange: each mode gives its own colour; the values are what v1.0 drew for this document
    let back = boxed(0.0, 0.0, 200.0, 200.0, &[colour(200, 100, 50)]);
    // Each mode and the colour v1.0 gave
    let expected: [(&str, Rgb); 12] = [
        ("Normal", [50, 150, 200]),
        ("Darken", [50, 100, 50]),
        ("Multiply", [39, 59, 39]),
        ("ColorBurn", [0, 0, 0]),
        ("Lighten", [200, 150, 200]),
        ("Screen", [211, 191, 211]),
        ("ColorDodge", [249, 243, 232]),
        ("Overlay", [167, 118, 78]),
        ("SoftLight", [174, 111, 86]),
        ("HardLight", [78, 127, 167]),
        ("Difference", [150, 50, 150]),
        ("Exclusion", [172, 132, 172]),
    ];
    // One picture per mode
    for (mode, colour_out) in expected {
        let front = with(boxed(0.0, 0.0, 200.0, 200.0, &[colour(50, 150, 200)]), json!({ "blend": mode }));
        let got = at(&draw(&[back.clone(), front]), 100, 100);
        assert!(near(got, colour_out, 2), "{mode}: {got:?}");
    }
}

/// White on the left half, black on the right.
fn mask_art() -> Value {
    // Luminance 1 and 0
    group(&[
        boxed(0.0, 0.0, 100.0, 200.0, &[colour(255, 255, 255)]),
        boxed(100.0, 0.0, 200.0, 200.0, &[colour(0, 0, 0)]),
    ])
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-09 transparency > [F-VEC-09] masks an object by the luminosity of its mask art, with Clip and Invert"
#[test]
fn f_vec_09_masks_by_luminosity_with_clip_and_invert() {
    // A red square under the mask
    let masked = |extra: Value| {
        let mask = with(json!({ "art": mask_art(), "clip": true, "invert": false, "disabled": false }), extra);
        draw(&[with(boxed(0.0, 0.0, 200.0, 200.0, &[red()]), json!({ "mask": mask }))])
    };
    // The black half hides the red square; Invert swaps the halves; a disabled mask does nothing
    let plain = masked(json!({}));
    assert!(near(at(&plain, 50, 100), RED, 6) && near(at(&plain, 150, 100), WHITE, 6));
    let inverted = masked(json!({ "invert": true }));
    assert!(near(at(&inverted, 50, 100), WHITE, 6) && near(at(&inverted, 150, 100), RED, 6));
    assert!(near(at(&masked(json!({ "disabled": true })), 150, 100), RED, 6));
}

/// A black square with these effects.
fn effected(effects: &[Value]) -> Value {
    let square = boxed(60.0, 60.0, 140.0, 140.0, &[black_fill()]);
    with(square, json!({ "appearance": { "items": [black_fill()], "effects": effects } }))
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-10 effects > [F-VEC-10] blurs an object with the Gaussian blur effect (σ = radius / 2)"
#[test]
fn f_vec_10_blurs_an_object() {
    // The edge turns mid gray, far outside stays paper, deep inside stays dark
    let b = draw(&[effected(&[effect("blur.gaussian", json!({ "radius": 20 }))])]);
    let edge = at(&b, 60, 100)[0];
    assert!(edge > 90 && edge < 170, "{edge}");
    assert!(near(at(&b, 10, 100), WHITE, 6));
    assert!(at(&b, 100, 100)[0] < 40);
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-10 effects > [F-VEC-10] draws a drop shadow below the object, offset and in its blend mode"
#[test]
fn f_vec_10_draws_a_drop_shadow_below_the_object() {
    let shadow = effect(
        "stylize.dropShadow",
        json!({ "x": 30, "y": 0, "blur": 0, "opacity": 100, "mode": "normal", "color": "#000000" }),
    );
    // Shadow and object share the node
    let appearance = json!({ "items": [red()], "effects": [shadow] });
    // Black where only the shadow reaches, the red object on top of it
    let b = draw(&[with(boxed(40.0, 60.0, 120.0, 140.0, &[red()]), json!({ "appearance": appearance }))]);
    assert!(near(at(&b, 135, 100), BLACK, 6));
    assert!(near(at(&b, 80, 100), RED, 6));
    assert!(near(at(&b, 160, 100), WHITE, 6));
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-10 effects > [F-VEC-10] draws outer and inner glows, and feathers an edge"
#[test]
fn f_vec_10_draws_glows_and_feathers_an_edge() {
    let glow = |id: &str, color: &str| {
        let params = json!({ "blur": 10, "opacity": 100, "mode": "normal", "color": color });
        draw(&[effected(&[effect(id, params)])])
    };
    // Outer glow tints the paper outside, inner glow lightens the inside, feather fades the edge inward
    let outer = glow("stylize.outerGlow", "#0000ff");
    assert!(at(&outer, 144, 100)[0] < 235);
    assert!(at(&outer, 144, 100)[2] > 240);
    let inner = glow("stylize.innerGlow", "#ffffff");
    assert!(u32::from(at(&inner, 63, 100)[0]) > u32::from(at(&inner, 100, 100)[0]) + 40);
    // Feather has no colour of its own
    let feather = draw(&[effected(&[effect("stylize.feather", json!({ "radius": 20 }))])]);
    assert!(u32::from(at(&feather, 62, 100)[0]) > u32::from(at(&feather, 100, 100)[0]) + 60);
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-10 effects > [F-VEC-10] leaves unsupported effects out, draws the object and reports them once"
#[test]
fn f_vec_10_leaves_unsupported_effects_out_and_reports_them_once() {
    let names = ["distort.roughen", "threeD.revolve", "distort.roughen"];
    let h = open(&[effected(&names.map(|n| effect(n, json!({}))))]);
    // The shape is drawn and two distinct effects are reported
    assert!(near(at(&render(h.as_ref(), 0, 1.0), 100, 100), BLACK, 6));
    assert_eq!(count_of(h.as_ref(), WarningCode::EffectNotDrawn), 2);
}

/// A 2 × 2 picture: red, green, blue and white.
fn quad() -> Vec<u8> {
    // One colour a pixel
    png(2, 2, |x, y| match (x, y) {
        (0, 0) => [255, 0, 0, 255],
        (_, 0) => [0, 255, 0, 255],
        (0, _) => [0, 0, 255, 255],
        _ => [255, 255, 255, 255],
    })
}

fn image(key: &str, xf: [f64; 6]) -> Value {
    node(json!({ "type": "image", "key": key, "width": 2, "height": 2, "xf": xf }), &[])
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-14 images > [F-VEC-14] places an inline base64 image under its matrix"
#[test]
fn f_vec_14_places_an_inline_base64_image_under_its_matrix() {
    let images = json!({ "images": { "i1": { "mime": "image/png", "data": b64(&quad()) } } });
    // The 2 × 2 picture scaled to 100 × 100 at (50, 50)
    let b = draw_with(&[image("i1", [50.0, 0.0, 0.0, 50.0, 50.0, 50.0])], images);
    // Smoothing keeps each quadrant mostly its own colour
    let dominant = |p: Rgb, c: usize| p[c] > 200 && p.iter().enumerate().all(|(i, v)| i == c || *v < 80);
    assert!(dominant(at(&b, 70, 70), 0));
    assert!(dominant(at(&b, 130, 70), 1));
    assert!(dominant(at(&b, 70, 130), 2));
    assert!(near(at(&b, 20, 20), WHITE, 3));
}

// Written for P3-05: the URL-safe letters mean the same as the standard ones
#[test]
fn f_vec_14_reads_url_safe_base64() {
    // This picture's text holds both letters that differ
    let standard = b64(&png(9, 9, |x, y| [251, 255, 191, 255 - (x * y) as u8]));
    assert!(standard.contains('+') && standard.contains('/'), "{standard}");
    // Drawn from either spelling
    let drawn = |data: &str| {
        let images = json!({ "images": { "i1": { "mime": "image/png", "data": data } } });
        draw_with(&[image("i1", [10.0, 0.0, 0.0, 10.0, 0.0, 0.0])], images)
    };
    let expected = drawn(&standard);
    assert!(!near(at(&expected, 5, 5), WHITE, 3));
    assert_eq!(drawn(&standard.replace('+', "-").replace('/', "_")).rgba, expected.rgba);
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-14 images > [F-VEC-14] reads images from the binary tail of a version 4 file and reports a missing one"
#[test]
fn f_vec_14_reads_images_from_the_binary_tail_and_reports_a_missing_one() {
    let data = quad();
    // The entry says [offset, length] into the data after the marker
    let entries = json!({ "images": { "t1": { "mime": "image/png", "blob": [0, data.len()] } } });
    let nodes = [image("t1", [50.0, 0.0, 0.0, 50.0, 50.0, 50.0]), image("gone", [10.0, 0.0, 0.0, 10.0, 0.0, 0.0])];
    let file = [of(&nodes, entries), MARKER.to_vec(), data].concat();
    // JSON, marker, data
    let h = vector(&file);
    assert!(at(&render(h.as_ref(), 0, 1.0), 70, 70)[0] > 200);
    assert!(warned(h.as_ref(), WarningCode::ImageSkipped));
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-15 patterns > [F-VEC-15] repeats a pattern tile over a fill"
#[test]
fn f_vec_15_repeats_a_pattern_tile_over_a_fill() {
    let tile = json!({ "name": "dots", "tile": { "x0": 0, "y0": 0, "x1": 20, "y1": 20 }, "art": [boxed(0.0, 0.0, 10.0, 10.0, &[red()])] });
    // The paint names the pattern
    let paint = json!({ "type": "pattern", "pattern": "dots" });
    // A red square in the corner of each 20-point tile, inside the filled box only
    let b = draw_with(&[boxed(0.0, 0.0, 100.0, 100.0, &[fill(paint)])], json!({ "patterns": [tile] }));
    assert_eq!(at(&b, 5, 5), RED);
    assert!(near(at(&b, 15, 15), WHITE, 3));
    assert_eq!(at(&b, 25, 5), RED);
    assert_eq!(at(&b, 5, 25), RED);
    assert!(near(at(&b, 150, 150), WHITE, 3));
}

/// The area `area` of the first artboard at scale 2.
fn tile_of(h: &dyn VectorHandle, area: RectPt, cancel: &CancelToken) -> Result<Bitmap, vd_contracts::EngineError> {
    h.render_area(&AreaRenderRequest { page: 0, scale: 2.0, area }, cancel)
}

// Ported: packages/engine-ts/test/vector-render.test.ts "F-VEC-19 view > [F-VEC-19] draws on the paper theme, scales, and renders tiles equal to the same area of the whole page"
#[test]
fn f_vec_19_draws_on_the_paper_theme_scales_and_tiles() {
    let mut h = open(&[boxed(40.0, 40.0, 120.0, 120.0, &[red()]), text(20.0, 180.0, "Tile", 24.0)]);
    // Dark paper maps the white page to #1e1e1e
    h.set_view(PdfView { paper: PaperTheme::Dark });
    assert!(near(at(&render(h.as_ref(), 0, 1.0), 190, 10), [30, 30, 30], 3));
    h.set_view(PdfView { paper: PaperTheme::Light });
    let full = render(h.as_ref(), 0, 2.0);
    assert_eq!([full.width, full.height], [400, 400]);
    let tile = tile_of(h.as_ref(), RectPt { x: 50.0, y: 50.0, w: 60.0, h: 40.0 }, &CancelToken::default()).unwrap();
    assert_eq!([tile.width, tile.height], [120, 80]);
    // A tile is the crop of the full picture
    let same =
        (0..80).step_by(7).all(|y| (0..120).step_by(7).all(|x| near(at(&tile, x, y), at(&full, x + 100, y + 100), 1)));
    assert!(same);
}

#[test]
fn f_vec_19_refuses_a_cancelled_or_oversized_render() {
    let h = open(&[boxed(0.0, 0.0, 10.0, 10.0, &[red()])]);
    let cancel = CancelToken::default();
    // The side limit: 200 points at 81.92 is 16384 pixels, one step more is too wide
    let limited =
        try_vector(&of(&[], json!({})), vd_contracts::OpenLimits { max_bitmap_side: 400, ..limits() }).unwrap();
    assert_eq!(render(limited.as_ref(), 0, 2.0).width, 400);
    let over = vd_contracts::PageRenderRequest { page: 0, scale: 2.005 };
    assert_eq!(limited.render(&over, &cancel).unwrap_err().class_name(), "LimitError");
    // A tile over the limit is refused too
    let area = RectPt { x: 0.0, y: 0.0, w: 300.0, h: 10.0 };
    assert_eq!(tile_of(limited.as_ref(), area, &cancel).unwrap_err().class_name(), "LimitError");
    // A cancelled token stops both kinds of render and find, and nothing half-lowered is kept
    cancel.cancel();
    assert!(h.render(&vd_contracts::PageRenderRequest { page: 0, scale: 1.0 }, &cancel).is_err());
    assert!(tile_of(h.as_ref(), area, &cancel).is_err());
    assert!(
        h.find("a", &vd_contracts::FindOptions { match_case: false, whole_word: false, max_results: None }, &cancel)
            .is_err()
    );
    assert_eq!(at(&render(h.as_ref(), 0, 1.0), 5, 5), RED);
}

#[test]
fn f_vec_06_joins_with_a_miter_limit_of_10_unless_told_otherwise() {
    // As `$SRC`, the limit is compared with 1 / sin(turn / 2): a turn of 20 degrees makes 5.8, past 4 and within 10
    let corner = |limit: Value| {
        let mut item = stroke(solid(rgb(0, 0, 0)), 30.0);
        if !limit.is_null() {
            item["miter_limit"] = limit;
        }
        draw(&[path(poly(&[(20.0, 100.0), (100.0, 100.0), (175.0, 127.0)], false), &[item])])
    };
    // A pixel only the mitred tip reaches
    assert!(near(at(&corner(Value::Null), 104, 75), BLACK, 20));
    assert!(near(at(&corner(json!(4)), 104, 75), WHITE, 20));
}

#[test]
fn f_vec_06_starts_the_dashes_at_their_offset() {
    let mut item = stroke(solid(rgb(0, 0, 0)), 10.0);
    item["dash"] = json!({ "pattern": [20, 20], "offset": 20 });
    let b = draw(&[path(poly(&[(20.0, 100.0), (180.0, 100.0)], false), &[item])]);
    // The line starts in a gap
    assert!(near(at(&b, 30, 100), WHITE, 20));
    assert!(near(at(&b, 50, 100), BLACK, 20));
}

/// Two gradients of ten levels over 200 points: a bright one as `ColorDodge` over dark grey, and a plain grey one.
fn shallow_gradients() -> Vec<u8> {
    // The dodge divides by what the gradient leaves of white, so a fraction of a level shows
    let bright = gradient("linear", &[(0.0, rgb(245, 245, 245), 1.0), (1.0, rgb(255, 255, 255), 1.0)], 0.0);
    let dodge = with(fill(bright), json!({ "blend": "ColorDodge" }));
    let grey = gradient("linear", &[(0.0, rgb(100, 100, 100), 1.0), (1.0, rgb(110, 110, 110), 1.0)], 0.0);
    let top = boxed(0.0, 0.0, 200.0, 100.0, &[fill(solid(rgb(5, 5, 5))), dodge]);
    of(&[top, boxed(0.0, 100.0, 200.0, 200.0, &[fill(grey)])], json!({}))
}

// Written for P3-05: gradient colours keep their fraction until they are painted
#[test]
fn f_vec_07_keeps_the_fraction_of_a_gradient_colour_until_it_is_painted() {
    let mut h = vector(&shallow_gradients());
    let mut row = |paper: PaperTheme, y: u32| {
        h.set_view(PdfView { paper });
        let b = render(h.as_ref(), 0, 1.0);
        // Points along the gradient, some between two whole levels
        [8, 31, 53, 77, 111, 133, 151, 172].map(|x| at(&b, x, y)[0])
    };
    // Read from v1.0; rounding the colours first gives 128, 159, 182, 212 here
    assert_eq!(row(PaperTheme::Light, 50), [133, 151, 174, 208, 255, 255, 255, 255]);
    // The other papers map the colour with its fraction cut off
    assert_eq!(row(PaperTheme::Dark, 150), [155, 154, 153, 152, 150, 149, 148, 147]);
    assert_eq!(row(PaperTheme::Sepia, 150), [100, 101, 102, 103, 105, 106, 107, 108]);
}

// Written for P3-05: one option of the format per scene, drawn by v1.0 (`data/generate-scenes.ts`)
#[test]
fn f_vec_draws_every_scene_as_v1() {
    let scenes: Value = serde_json::from_str(include_str!("data/scenes.json")).unwrap();
    let mut wrong = Vec::new();
    for (name, scene) in scenes.as_object().unwrap() {
        let h = vector(scene["file"].to_string().as_bytes());
        let b = render(h.as_ref(), 0, 1.0);
        // What is left out is reported alike
        assert_eq!(json!(h.warnings()), scene["warnings"], "{name}");
        // Every tenth pixel from 5, six hex digits each; two levels apart is the same (D5)
        for (row, y) in scene["rows"].as_array().unwrap().iter().zip((5..200).step_by(10)) {
            for (hex, x) in row.as_str().unwrap().as_bytes().chunks(6).zip((5..200).step_by(10)) {
                let level = |i: usize| u8::from_str_radix(std::str::from_utf8(&hex[i..i + 2]).unwrap(), 16).unwrap();
                let (got, expected) = (at(&b, x, y), [level(0), level(2), level(4)]);
                if !near(got, expected, 2) {
                    wrong.push(format!("{name} at {x}, {y}: {got:?}, v1.0 {expected:?}"));
                }
            }
        }
    }
    // All scenes at once, so one failure does not hide another
    assert!(scenes.as_object().unwrap().len() == 51 && wrong.is_empty(), "{wrong:#?}");
}
