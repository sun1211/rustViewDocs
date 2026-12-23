//! Live objects and symbols (F-VEC-11, 12, 13): blends (step counts, interpolation, spines), repeats (radial, grid,
//! mirror), envelope warps and symbol instances. Artboards are 200 × 200 points at scale 1.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::*;
use serde_json::{Value, json};
use vd_contracts::{Bitmap, WarningCode};
use vd_engine_pdf::geometry::apply_matrix;
use vd_engine_vector::budget::Budget;
use vd_engine_vector::live::{expand_blend, repeat_transforms};
use vd_engine_vector::model::VPaint;
use vd_engine_vector::model::{VBlendSpec, VKind, VNode, VRepeat};

/// The blend node of two keys and a spec, as the reader reads it.
fn blend_between(spec: Value, a: Value, b: Value) -> (Vec<VNode>, VBlendSpec) {
    let nodes = nodes_of(&[node(json!({ "type": "blend", "children": [a, b], "spec": spec }), &[])]);
    // The only node is the blend
    match &nodes[0].kind {
        VKind::Blend { children, spec } => (children.to_vec(), spec.clone()),
        other => panic!("not a blend: {}", other.tag()),
    }
}

/// A blend of a red box on the left and a blue one on the right.
fn blend_of(spec: Value) -> (Vec<VNode>, VBlendSpec) {
    blend_between(spec, boxed(0.0, 90.0, 20.0, 110.0, &[red()]), boxed(160.0, 90.0, 180.0, 110.0, &[blue()]))
}

/// The nodes a blend expands to, with its notes.
fn expanded((keys, spec): &(Vec<VNode>, VBlendSpec)) -> (Vec<VNode>, Vec<String>) {
    let mut notes = Vec::new();
    let out = expand_blend(keys, spec, &mut Budget::default(), &mut |n| notes.push(n.to_owned()));
    (out, notes)
}

/// The box centre of a path node.
fn centre(n: &VNode) -> (f64, f64) {
    let VKind::Path { path, .. } = &n.kind else { panic!("not a path") };
    // The extent of every anchor
    let all: Vec<_> = path.subpaths.iter().flat_map(|s| &s.anchors).collect();
    let span = |v: Vec<f64>| {
        (v.iter().copied().fold(f64::INFINITY, f64::min) + v.iter().copied().fold(f64::NEG_INFINITY, f64::max)) / 2.0
    };
    (span(all.iter().map(|a| a.x).collect()), span(all.iter().map(|a| a.y).collect()))
}

// Ported: packages/engine-ts/test/vector-live.test.ts "F-VEC-11 live blends > [F-VEC-11] puts the requested number of steps between the keys, colours and positions evenly interpolated"
#[test]
fn f_vec_11_puts_the_requested_steps_between_the_keys() {
    let found = blend_of(json!({ "spacing": { "steps": 3 }, "orientation": "alignToPage" }));
    // Three steps between the keys: five boxes, the middle one halfway
    let (nodes, _) = expanded(&found);
    assert_eq!(nodes.len(), 5);
    assert!((centre(&nodes[2]).0 - 90.0).abs() < 1e-5);
    let keys = [boxed(0.0, 90.0, 20.0, 110.0, &[red()]), boxed(160.0, 90.0, 180.0, 110.0, &[blue()])];
    // The same blend, drawn
    let b = draw(&[node(json!({ "type": "blend", "children": keys, "spec": { "spacing": { "steps": 3 } } }), &[])]);
    assert!(near(at(&b, 90, 100), [128, 0, 128], 3));
    assert!(near(at(&b, 10, 100), RED, 3));
    assert!(near(at(&b, 170, 100), BLUE, 3));
}

// Ported: packages/engine-ts/test/vector-live.test.ts "F-VEC-11 live blends > [F-VEC-11] counts steps by distance and from the colour difference (smooth colour)"
#[test]
fn f_vec_11_counts_steps_by_distance_and_by_colour_difference() {
    // 160 points between centres at 40 apart is 3 steps; red to blue smooth colour hits the 254-step cap
    assert_eq!(expanded(&blend_of(json!({ "spacing": { "distance": 40 } }))).0.len(), 5);
    assert_eq!(expanded(&blend_of(json!({ "spacing": "smoothColor" }))).0.len(), 256);
    // Equal colours: the steps follow the distance between the boxes (160 / 20 - 1 = 7)
    let same = blend_between(
        json!({ "spacing": "smoothColor" }),
        boxed(0.0, 90.0, 20.0, 110.0, &[red()]),
        boxed(160.0, 90.0, 180.0, 110.0, &[red()]),
    );
    assert_eq!(expanded(&same).0.len(), 9);
}

// Ported: packages/engine-ts/test/vector-live.test.ts "F-VEC-11 live blends > [F-VEC-11] matches paths with different numbers of anchors by inserting anchors"
#[test]
fn f_vec_11_matches_different_anchor_counts_by_inserting_anchors() {
    let triangle = path(poly(&[(0.0, 100.0), (20.0, 100.0), (10.0, 80.0)], true), &[red()]);
    let square = boxed(160.0, 90.0, 180.0, 110.0, &[blue()]);
    // Every step has the square's four anchors
    let (nodes, _) = expanded(&blend_between(json!({ "spacing": { "steps": 2 } }), triangle, square));
    assert_eq!(nodes.len(), 4);
    let VKind::Path { path, .. } = &nodes[1].kind else { panic!("not a path") };
    assert_eq!(path.subpaths[0].anchors.len(), 4);
}

// Ported: packages/engine-ts/test/vector-live.test.ts "F-VEC-11 live blends > [F-VEC-11] places steps along a replaced spine and turns them with it when aligned to the path"
#[test]
fn f_vec_11_places_steps_along_a_replaced_spine() {
    let bent = poly(&[(0.0, 100.0), (100.0, 20.0), (200.0, 100.0)], false);
    // The single step sits in the middle of the spine's length
    let spec = json!({ "spacing": { "steps": 1 }, "orientation": "alignToPath", "spine": bent });
    let (nodes, _) = expanded(&blend_of(spec));
    assert_eq!(nodes.len(), 3);
    let (x, y) = centre(&nodes[1]);
    assert!((x - 100.0).abs() < 2.0 && (y - 20.0).abs() < 2.0, "{x} {y}");
}

// Ported: packages/engine-ts/test/vector-live.test.ts "F-VEC-11 live blends > [F-VEC-11] caps the number of steps and keeps non-path keys as keys only"
#[test]
fn f_vec_11_caps_the_steps_and_keeps_non_path_keys() {
    let keys: Vec<Value> =
        (0..4).map(|i| boxed(f64::from(i) * 40.0, 90.0, f64::from(i) * 40.0 + 20.0, 110.0, &[red()])).collect();
    let nodes =
        nodes_of(&[node(json!({ "type": "blend", "children": keys, "spec": { "spacing": { "steps": 1000 } } }), &[])]);
    // A thousand steps between four keys is cut to the cap and noted
    let VKind::Blend { children, spec } = &nodes[0].kind else { panic!("not a blend") };
    let (out, notes) = expanded(&(children.to_vec(), spec.clone()));
    assert!(out.len() <= 2000, "{}", out.len());
    assert!(notes.iter().any(|n| n == "blend-steps-capped"));
    // Keys that are groups are not interpolated
    // Groups cannot be interpolated
    let groups = blend_between(
        json!({ "spacing": { "steps": 2 } }),
        group(&[boxed(0.0, 0.0, 10.0, 10.0, &[red()])]),
        group(&[boxed(50.0, 0.0, 60.0, 10.0, &[red()])]),
    );
    let (kept, notes) = expanded(&groups);
    assert_eq!(kept.len(), 2);
    assert!(notes.iter().any(|n| n == "blend-key:group"), "{notes:?}");
}

/// A 20-point red square.
fn dot(x: f64, y: f64) -> Value {
    boxed(x, y, x + 20.0, y + 20.0, &[red()])
}

fn repeated(kind: Value, source: &[Value]) -> Value {
    node(json!({ "type": "repeat", "kind": kind, "source": source }), &[])
}

/// Which of the points are red.
fn reds(b: &Bitmap, points: &[(u32, u32)]) -> Vec<bool> {
    points.iter().map(|&(x, y)| near(at(b, x, y), RED, 3)).collect()
}

// Ported: packages/engine-ts/test/vector-live.test.ts "F-VEC-12 repeats and symbols > [F-VEC-12] places radial copies around the centre, a quarter turn apart"
#[test]
fn f_vec_12_places_radial_copies_around_the_centre() {
    let kind = json!({ "type": "radial", "instances": 4, "radius": 50, "center": [100, 100], "startAngle": 0, "endAngle": 360 });
    // Four copies 50 from the centre: top, right, bottom and left
    let b = draw(&[repeated(kind, &[dot(90.0, 40.0)])]);
    assert_eq!(reds(&b, &[(100, 50), (150, 100), (100, 150), (50, 100)]), [true; 4]);
    assert!(near(at(&b, 100, 100), WHITE, 3));
}

// Ported: packages/engine-ts/test/vector-live.test.ts "F-VEC-12 repeats and symbols > [F-VEC-12] places grid copies on the source box plus spacing, and mirrored copies across a line"
#[test]
fn f_vec_12_places_grid_and_mirrored_copies() {
    let grid = json!({ "type": "grid", "hSpacing": 10, "vSpacing": 10, "rows": 2, "cols": 3 });
    // A 3 × 2 grid with 10 spacing
    let b = draw(&[repeated(grid, &[dot(10.0, 10.0)])]);
    assert_eq!(reds(&b, &[(20, 20), (50, 20), (80, 20), (20, 50), (80, 50)]), [true; 5]);
    assert!(near(at(&b, 35, 20), WHITE, 3) && near(at(&b, 20, 80), WHITE, 3));
    // The mirror about x = 100 reflects the square at 120..140 to 60..80
    let mirror = json!({ "type": "mirror", "angle": 90, "center": [100, 100] });
    let m = draw(&[repeated(mirror, &[dot(120.0, 40.0)])]);
    assert_eq!(reds(&m, &[(130, 50), (70, 50)]), [true, true]);
    assert!(near(at(&m, 100, 50), WHITE, 3));
}

// Ported: packages/engine-ts/test/vector-live.test.ts "F-VEC-12 repeats and symbols > [F-VEC-12] computes the placements of a radial repeat (rotation about the centre, reversed overlap, partial sweep)"
#[test]
fn f_vec_12_computes_the_placements_of_a_radial_repeat() {
    let kind = |reverse| VRepeat::Radial {
        instances: 3,
        radius: 50.0,
        cx: 100.0,
        cy: 100.0,
        reverse_overlap: reverse,
        start: 0.0,
        end: 180.0,
    };
    // The same source box for both orders
    let source = Some([90.0, 40.0, 110.0, 60.0]);
    // The source centre (100, 50) turned by 0, 90 and 180 degrees: top, right, bottom
    let points: Vec<_> = repeat_transforms(&kind(false), source).iter().map(|m| apply_matrix(m, 100.0, 50.0)).collect();
    assert_eq!(points.len(), 3);
    for (got, want) in points.iter().zip([(100.0, 50.0), (150.0, 100.0), (100.0, 150.0)]) {
        assert!((got.0 - want.0).abs() < 1e-6 && (got.1 - want.1).abs() < 1e-6, "{got:?} {want:?}");
    }
    // Reverse overlap reverses the order
    let first = repeat_transforms(&kind(true), source)[0];
    assert!((apply_matrix(&first, 100.0, 50.0).1 - 150.0).abs() < 1e-6);
}

// Ported: packages/engine-ts/test/vector-live.test.ts "F-VEC-12 repeats and symbols > [F-VEC-12] draws symbol instances under their matrix and survives a symbol that contains itself"
#[test]
fn f_vec_12_draws_symbol_instances_and_survives_a_recursive_symbol() {
    let instance = |name: &str, x: f64, y: f64| {
        node(json!({ "type": "symbolinstance", "symbol": name, "xf": [1, 0, 0, 1, x, y] }), &[])
    };
    // The art is moved by the instance matrix
    let symbols = json!({ "symbols": [{ "name": "sq", "art": boxed(0.0, 0.0, 40.0, 40.0, &[red()]) }] });
    let b = draw_with(&[instance("sq", 100.0, 100.0)], symbols);
    assert!(near(at(&b, 120, 120), RED, 3));
    assert!(near(at(&b, 20, 20), WHITE, 3));
    // A symbol that instances itself stops at a depth bound and is reported
    let again = group(&[instance("loop", 10.0, 0.0), boxed(0.0, 0.0, 10.0, 10.0, &[red()])]);
    let h = vector(&of(&[instance("loop", 0.0, 0.0)], json!({ "symbols": [{ "name": "loop", "art": again }] })));
    assert!(near(at(&render(h.as_ref(), 0, 1.0), 5, 5), RED, 3));
    assert!(warned(h.as_ref(), WarningCode::FeatureNotSupported));
}

/// An envelope of one content node.
fn enveloped(content: Value, kind: Value) -> Value {
    node(json!({ "type": "envelope", "content": [content], "kind": kind, "fidelity": 50 }), &[])
}

/// A warp of a red rectangle.
fn warp(style: &str, bend: i32) -> Value {
    let kind = json!({ "type": "warp", "style": style, "bend": bend, "h": 0, "v": 0, "horizontal": true });
    enveloped(boxed(40.0, 80.0, 160.0, 120.0, &[red()]), kind)
}

// Ported: packages/engine-ts/test/vector-live.test.ts "F-VEC-13 envelope warps > [F-VEC-13] bends the content by a warp style: the flag waves the rectangle's edges"
#[test]
fn f_vec_13_the_flag_warp_waves_the_edges() {
    // Full bend moves the right quarter down and the left quarter up by about 10 points
    let b = draw(&[warp("flag", 100)]);
    assert!(near(at(&b, 130, 127), RED, 10));
    assert!(near(at(&b, 70, 73), RED, 10));
    assert!(near(at(&b, 70, 127), WHITE, 10));
    assert!(near(at(&b, 100, 100), RED, 10));
    assert!(near(at(&draw(&[warp("flag", 0)]), 130, 127), WHITE, 3));
}

// Ported: packages/engine-ts/test/vector-live.test.ts "F-VEC-13 envelope warps > [F-VEC-13] draws other warp styles, and leaves envelopes of other kinds undistorted with a warning"
#[test]
fn f_vec_13_draws_other_styles_and_reports_other_envelope_kinds() {
    // Arc bends the box, so many pixels differ from the flat one
    let (arc, flat) = (draw(&[warp("arc", 100)]), draw(&[warp("arc", 0)]));
    let differing = arc.rgba.chunks(4).zip(flat.rgba.chunks(4)).filter(|(a, b)| a[1] != b[1]).count();
    assert!(differing > 1000, "{differing}");
    assert!(near(at(&arc, 100, 100), RED, 10));
    // A mesh envelope keeps the content as it is and is reported
    let mesh = json!({ "type": "mesh", "rows": 2, "cols": 2, "points": [] });
    let h = open(&[enveloped(boxed(40.0, 80.0, 160.0, 120.0, &[red()]), mesh)]);
    assert!(near(at(&render(h.as_ref(), 0, 1.0), 100, 100), RED, 3));
    assert!(warned(h.as_ref(), WarningCode::FeatureNotSupported));
}

#[test]
fn f_vec_13_every_warp_style_changes_the_shape() {
    // Each style moves some pixel of a diamond at full bend and none is reported. A diamond, because the radial
    // styles leave the edges of the content's box where they are
    let diamond = |style: &str, bend: i32| {
        let kind = json!({ "type": "warp", "style": style, "bend": bend, "h": 0, "v": 0, "horizontal": true });
        let shape = poly(&[(100.0, 40.0), (160.0, 100.0), (100.0, 160.0), (40.0, 100.0)], true);
        enveloped(path(shape, &[red()]), kind)
    };
    let flat = draw(&[diamond("arc", 0)]);
    // Every style name the reader knows
    let styles = [
        "arc",
        "arcLower",
        "arcUpper",
        "arch",
        "bulge",
        "shellLower",
        "shellUpper",
        "flag",
        "wave",
        "fish",
        "rise",
        "fisheye",
        "inflate",
        "squeeze",
        "twist",
    ];
    for style in styles {
        // Full bend against the flat picture
        let h = open(&[diamond(style, 100)]);
        let bent = render(h.as_ref(), 0, 1.0);
        assert!(bent.rgba != flat.rgba, "{style}");
        assert!(!warned(h.as_ref(), WarningCode::FeatureNotSupported), "{style}");
    }
}

/// How many rows of the picture hold ink.
fn inked_rows(b: &Bitmap) -> usize {
    (0..b.height).filter(|&y| (0..b.width).any(|x| at(b, x, y)[0] < 128)).count()
}

// Ported: packages/engine-ts/test/vector-live.test.ts "F-VEC-13 envelope warps > [F-VEC-13] bends text in the envelope too: its letters are converted to outlines first"
#[test]
fn f_vec_13_bends_text_as_outlines() {
    // The same word, flat and bent
    let word = |bend: i32| {
        let kind = json!({ "type": "warp", "style": "flag", "bend": bend, "h": 0, "v": 0, "horizontal": true });
        enveloped(text(30.0, 120.0, "HHHH", 60.0), kind)
    };
    // The bent letters span more rows than the flat ones
    let (flat, bent) = (inked_rows(&draw(&[word(0)])), inked_rows(&draw(&[word(100)])));
    assert!(flat > 30, "{flat}");
    assert!(bent > flat + 10, "{bent} {flat}");
}

// Ported: packages/engine-ts/test/vector-live.test.ts "F-VEC-13 envelope warps > [F-VEC-13] keeps curves smooth by cutting segments into pieces before mapping"
#[test]
fn f_vec_13_keeps_curves_smooth_under_a_warp() {
    let kind = json!({ "type": "warp", "style": "bulge", "bend": 50, "h": 0, "v": 0, "horizontal": true });
    // A circle stays a closed shape: the centre is filled, the far corner is empty
    let b = draw(&[enveloped(path(circle(100.0, 100.0, 40.0), &[red()]), kind)]);
    assert!(near(at(&b, 100, 100), RED, 3));
    assert!(near(at(&b, 20, 20), WHITE, 3));
}

/// The x of the three steps between two dots 100 points apart, placed along the line through them.
fn eased(kind: &str, ramp: f64) -> Vec<f64> {
    let spec =
        json!({ "spacing": { "steps": 3 }, "orientation": "alignToPath", "ease": { "kind": kind, "ramp": ramp } });
    let found = blend_between(spec, dot(0.0, 0.0), dot(100.0, 0.0));
    let (nodes, _) = expanded(&found);
    // The keys are the first and last
    nodes[1..4].iter().map(|n| centre(n).0 - 10.0).collect()
}

#[test]
fn f_vec_11_eases_the_steps_along_the_spine() {
    let same = |got: Vec<f64>, want: [f64; 3]| got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-9);
    // The four curves of the Blend panel at a quarter, half and three quarters
    assert!(same(eased("in", 1.0), [6.25, 25.0, 56.25]));
    assert!(same(eased("out", 1.0), [43.75, 75.0, 93.75]));
    assert!(same(eased("inOut", 1.0), [15.625, 50.0, 84.375]));
    assert!(same(eased("outIn", 1.0), [37.5, 50.0, 62.5]));
    // Half a ramp goes half of the way from even spacing
    assert!(same(eased("in", 0.5), [15.625, 37.5, 65.625]));
}

#[test]
fn f_vec_11_shifts_the_colours_towards_either_key() {
    // The red share of the middle step of a blend from red to blue
    let red_share = |shift: i32| {
        let (nodes, _) = expanded(&blend_of(json!({ "spacing": { "steps": 1 }, "colorShift": shift })));
        match &nodes[1].items[0].paint {
            VPaint::Solid(rgb) => rgb[0],
            _ => panic!("not solid"),
        }
    };
    assert!((red_share(0) - 0.5).abs() < 1e-9);
    // u^(1 / 2) towards the second key, u^2 towards the first
    assert!((red_share(50) - (1.0 - 0.5f64.powf(0.5))).abs() < 1e-9);
    assert!((red_share(-50) - 0.75).abs() < 1e-9);
}

#[test]
fn f_vec_11_scales_the_steps_to_exactly_the_cap() {
    // Two gaps of 1000 steps each must share the 1997 places beside three keys
    let keys = [dot(0.0, 0.0), dot(50.0, 0.0), dot(100.0, 0.0)];
    let spec = json!({ "spacing": { "steps": 1000 } });
    let found = nodes_of(&[node(json!({ "type": "blend", "children": keys, "spec": spec }), &[])]);
    let VKind::Blend { children, spec } = &found[0].kind else { panic!("not a blend") };
    let (nodes, notes) = expanded(&(children.to_vec(), spec.clone()));
    // 998 steps a gap
    assert_eq!(nodes.len(), 3 + 2 * 998);
    assert!(notes.iter().any(|n| n == "blend-steps-capped"));
}

#[test]
fn f_vec_12_mirrors_alternate_rows_and_columns_of_a_grid() {
    let grid = |rows: bool, cols: bool| {
        let kind = json!({ "type": "grid", "rows": 2, "cols": 2, "flipRows": rows, "flipCols": cols });
        let found = nodes_of(&[repeated(kind, &[dot(0.0, 0.0)])]);
        let VKind::Repeat { repeat, .. } = &found[0].kind else { panic!("not a repeat") };
        let all = repeat_transforms(repeat.as_ref().unwrap(), Some([0.0, 0.0, 20.0, 10.0]));
        // The x and y scale of each copy, row by row
        all.iter().map(|m| (m[0].round() as i32, m[3].round() as i32)).collect::<Vec<_>>()
    };
    // Columns mirror left to right, rows top to bottom
    assert_eq!(grid(false, true), [(1, 1), (-1, 1), (1, 1), (-1, 1)]);
    assert_eq!(grid(true, false), [(1, 1), (1, 1), (1, -1), (1, -1)]);
}

#[test]
fn f_vec_12_draws_exactly_5000_repeat_copies() {
    let grid = json!({ "type": "grid", "rows": 50, "cols": 100 });
    let all = repeated(grid, &[boxed(0.0, 0.0, 1.0, 1.0, &[red()])]);
    let once = json!({ "type": "radial", "instances": 1, "center": [100, 100] });
    let extra = repeated(once, &[dot(0.0, 0.0)]);
    // Warnings are those of the artboard once it is lowered
    let capped = |nodes: &[Value]| {
        let h = open(nodes);
        h.text_runs(0);
        warned(h.as_ref(), WarningCode::FeatureNotSupported) || warned(h.as_ref(), WarningCode::ObjectNotDrawn)
    };
    // The grid alone fills the cap; one copy more is left out
    assert!(!capped(std::slice::from_ref(&all)));
    assert!(capped(&[all, extra]));
}

#[test]
fn f_vec_12_nests_8_symbols_and_no_more() {
    // `count` symbols, each holding the next; the last holds the box
    let chain = |count: usize| {
        let instance = |i: usize| node(json!({ "type": "symbolinstance", "symbol": format!("s{i}") }), &[]);
        let symbols: Vec<Value> = (0..count)
            .map(|i| {
                let art = if i + 1 == count { dot(0.0, 0.0) } else { instance(i + 1) };
                json!({ "name": format!("s{i}"), "art": art })
            })
            .collect();
        let h = vector(&of(&[instance(0)], json!({ "symbols": symbols })));
        (at(&render(h.as_ref(), 0, 1.0), 5, 5), !h.warnings().is_empty())
    };
    // The ninth level is not drawn
    assert_eq!(chain(8), (RED, false));
    assert_eq!(chain(9), (WHITE, true));
}
