//! The scene of a Figma file: screens and what they draw from the outlines the file stores, text from stored glyph
//! layouts, and component instances (override rows, derived layout, component properties). Screens are 200 × 200
//! points over a white frame, so a node at (x, y) is the device pixel (x, y).
// Ported: $SRC packages/engine-ts/test/figma-scene.test.ts
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::figma::{boxed_at, col, fig_zip, g, mat, msg, node, one_canvas, path_blob, rect_path, solid};
use common::{BLACK, BLUE, GREEN, RED, WHITE, at, design, near, render, with};
use serde_json::{Value, json};
use vd_contracts::{Bitmap, CancelToken, DesignHandle, FindHit, FindOptions, WarningCode};

/// Blob 0 is a 200 × 200 rectangle, blob 1 a 40 × 40 one, blob 2 an 80 × 40 one.
fn blobs() -> Vec<Vec<u8>> {
    vec![rect_path(200.0, 200.0), rect_path(40.0, 40.0), rect_path(80.0, 40.0)]
}

/// The blobs with an empty one (3) and the glyph box (4) behind them.
fn text_blobs() -> Vec<Vec<u8>> {
    let glyph = path_blob(&[&[1.0, 0.0, 0.0], &[2.0, 0.5, 0.0], &[2.0, 0.5, 0.7], &[2.0, 0.0, 0.7], &[0.0]]);
    [blobs(), vec![Vec::new(), glyph]].concat()
}

fn geom(blob: u32) -> Value {
    json!([{ "windingRule": "NONZERO", "commandsBlob": blob }])
}

fn red() -> Value {
    solid(255, 0, 0)
}

/// The screen: a white 200 × 200 frame (id 10) at the top of the page, holding `children`; `extra` nodes (components)
/// come after it.
fn doc(children: &[Value], extra: &[Value], blobs: &[Vec<u8>]) -> Value {
    // White, so what is not drawn shows as white
    let fields = json!({ "fillPaints": [solid(255, 255, 255)], "fillGeometry": geom(0) });
    let frame = boxed_at(10, 1, "FRAME", [0.0, 0.0, 200.0, 200.0], "!", fields);
    let nodes: Vec<Value> = std::iter::once(frame).chain(children.iter().cloned()).chain(extra.to_vec()).collect();
    one_canvas(&nodes, blobs)
}

/// The design handle of a message.
fn open(m: &Value) -> Box<dyn DesignHandle> {
    design(&fig_zip(m))
}

/// The first screen at scale 1.
fn draw(m: &Value) -> Bitmap {
    render(open(m).as_ref(), 0, 1.0)
}

/// A 40 × 40 rectangle shape with a stored outline, filled with `fill`, at (x, y) in `parent`.
fn sq(id: u32, parent: u32, [x, y]: [f64; 2], fill: Value, extra: Value) -> Value {
    let fields = with(json!({ "fillPaints": [fill], "fillGeometry": geom(1) }), extra);
    boxed_at(id, parent, "ROUNDED_RECTANGLE", [x, y, 40.0, 40.0], "!", fields)
}

fn warns(h: &dyn DesignHandle) -> bool {
    h.warnings().iter().any(|w| w.code == WarningCode::FeatureNotSupported)
}

fn texts(h: &dyn DesignHandle) -> Vec<String> {
    h.text_runs(0).into_iter().map(|r| r.text).collect()
}

// Ported: packages/engine-ts/test/figma-scene.test.ts "F-FIG-19 screens and drawing > [F-FIG-19] makes screens of top-level frames, looks through sections and skips the internal canvas"
#[test]
fn f_fig_19_makes_screens_of_top_level_frames() {
    let named = |id, parent, kind, box_, position, name: &str| {
        boxed_at(id, parent, kind, box_, position, json!({ "name": name }))
    };
    // A frame, a section holding two frames and a loose rectangle; plus an internal-only canvas
    let internal = json!({ "name": "Internal Only Canvas", "internalOnly": true, "visible": false });
    let m = one_canvas(
        &[
            named(10, 1, "FRAME", [0.0, 0.0, 100.0, 80.0], "!", "Home"),
            named(11, 1, "SECTION", [500.0, 300.0, 400.0, 400.0], "\"", "Flows"),
            named(12, 11, "FRAME", [10.0, 20.0, 50.0, 60.0], "!", "In section A"),
            named(13, 11, "FRAME", [100.0, 20.0, 70.0, 60.0], "\"", "In section B"),
            named(14, 1, "ROUNDED_RECTANGLE", [0.0, 500.0, 30.0, 30.0], "#", "loose"),
            node(2, Some(0), "CANVAS", "\"", internal),
            named(15, 2, "FRAME", [0.0, 0.0, 10.0, 10.0], "!", "cache"),
        ],
        &[],
    );
    let h = open(&m);
    // Three screens sized by their frames; the outline groups them under the page
    assert_eq!(h.page_count(), 3);
    // Sizes in order
    let sizes: Vec<Value> = (0..3).map(|i| json!(h.page_size(i).unwrap())).collect();
    assert_eq!(
        sizes,
        [json!({ "w": 100.0, "h": 80.0 }), json!({ "w": 50.0, "h": 60.0 }), json!({ "w": 70.0, "h": 60.0 })]
    );
    // The titles are the frame names
    let outline = h.outline();
    let titles: Vec<&str> = outline[0].children.iter().map(|o| o.title.as_str()).collect();
    assert_eq!((outline.len(), outline[0].title.as_str()), (1, "Page 1"));
    assert_eq!(titles, ["Home", "In section A", "In section B"]);
}

// Ported: packages/engine-ts/test/figma-scene.test.ts "F-FIG-19 screens and drawing > [F-FIG-19] draws stored fills at the node's place, clips children to a clipping frame and not to one that does not clip"
#[test]
fn f_fig_19_clips_children_to_a_clipping_frame() {
    let holder = |id, x, extra: Value| {
        let fields = with(json!({ "fillPaints": [solid(0, 0, 255)], "fillGeometry": geom(3) }), extra);
        boxed_at(id, 10, "FRAME", [x, 10.0, 60.0, 60.0], "!", fields)
    };
    // Two frames hold a rectangle that sticks out: the first clips (the default), the second does not
    let kids = [
        holder(20, 10.0, json!({})),
        sq(21, 20, [40.0, 40.0], red(), json!({})),
        holder(22, 110.0, json!({ "frameMaskDisabled": true })),
        sq(23, 22, [40.0, 40.0], red(), json!({})),
    ];
    let b = draw(&doc(&kids, &[], &[blobs(), vec![rect_path(60.0, 60.0)]].concat()));
    // Blue then red inside the first; past its box the red is cut. In the second the red spills out
    for (x, y, want) in [(20, 20, BLUE), (60, 60, RED), (85, 85, WHITE), (160, 60, RED), (175, 85, RED)] {
        assert!(near(at(&b, x, y), want, 3), "{x},{y}: {:?}", at(&b, x, y));
    }
}

// Ported: packages/engine-ts/test/figma-scene.test.ts "F-FIG-19 screens and drawing > [F-FIG-19] draws a stored stroke outline with the stroke paints, gradients through the paint transform and a drop shadow"
#[test]
fn f_fig_19_draws_stroke_outlines_gradients_and_shadows() {
    // A ring (outer and inner square, even-odd) as the stored stroke
    let ring = path_blob(&[
        &[1.0, 0.0, 0.0],
        &[2.0, 40.0, 0.0],
        &[2.0, 40.0, 40.0],
        &[2.0, 0.0, 40.0],
        &[0.0],
        &[1.0, 5.0, 5.0],
        &[2.0, 5.0, 35.0],
        &[2.0, 35.0, 35.0],
        &[2.0, 35.0, 5.0],
        &[0.0],
    ]);
    // Red on the left, blue on the right
    let stops = json!([{ "color": col(255, 0, 0), "position": 0 }, { "color": col(0, 0, 255), "position": 1 }]);
    let gradient = json!({ "type": "GRADIENT_LINEAR", "visible": true, "opacity": 1, "blendMode": "NORMAL",
        "transform": mat(0.0, 0.0), "stops": stops });
    let shadow = json!({ "type": "DROP_SHADOW", "color": col(0, 0, 0), "offset": { "x": 0, "y": 12 },
        "radius": 0, "spread": 0, "visible": true });
    let ringed = json!({ "fillPaints": [red()], "fillGeometry": geom(1), "strokePaints": [solid(0, 0, 255)],
        "strokeGeometry": [{ "windingRule": "ODD", "commandsBlob": 3 }] });
    let swept = json!({ "fillPaints": [gradient], "fillGeometry": geom(2) });
    let kids = [
        boxed_at(20, 10, "ROUNDED_RECTANGLE", [10.0, 10.0, 40.0, 40.0], "!", ringed),
        boxed_at(21, 10, "ROUNDED_RECTANGLE", [10.0, 100.0, 80.0, 40.0], "!", swept),
        sq(22, 10, [120.0, 20.0], solid(0, 255, 0), json!({ "effects": [shadow] })),
    ];
    // Three shapes on one screen
    let b = draw(&doc(&kids, &[], &[blobs(), vec![ring]].concat()));
    // The ring is blue and the middle stays red; the shadow shows below the square and not above it
    assert!(near(at(&b, 12, 30), BLUE, 3) && near(at(&b, 30, 30), RED, 3));
    let (left, right) = (at(&b, 12, 120), at(&b, 87, 120));
    assert!(i32::from(left[0]) > i32::from(right[0]) + 150, "{left:?} {right:?}");
    assert!(i32::from(right[2]) > i32::from(left[2]) + 150, "{left:?} {right:?}");
    assert!(near(at(&b, 140, 65), BLACK, 20) && near(at(&b, 140, 15), WHITE, 3));
}

// Ported: packages/engine-ts/test/figma-scene.test.ts "F-FIG-19 screens and drawing > [F-FIG-19] draws hidden nodes nowhere, applies opacity, and notes what it cannot draw"
#[test]
fn f_fig_19_hides_fades_and_notes() {
    // Hidden, half transparent and an unknown blend mode
    let kids = [
        sq(20, 10, [10.0, 10.0], red(), json!({ "visible": false })),
        sq(21, 10, [60.0, 10.0], red(), json!({ "opacity": 0.5 })),
        sq(22, 10, [110.0, 10.0], red(), json!({ "blendMode": "HUE" })),
    ];
    let h = open(&doc(&kids, &[], &blobs()));
    // Drawing adds the notes
    let b = render(h.as_ref(), 0, 1.0);
    assert!(near(at(&b, 20, 20), WHITE, 3) && near(at(&b, 120, 20), RED, 3));
    assert!(near(at(&b, 70, 20), [255, 128, 128], 4), "{:?}", at(&b, 70, 20));
    assert!(warns(h.as_ref()));
}

/// A text node with a stored layout: a 0.5 × 0.7 em box for each of "Hi" at 20 per em.
fn stored() -> Value {
    // One box glyph placed on the baseline
    let glyph = |x: u32, first: u32| json!({ "commandsBlob": 4, "position": { "x": x, "y": 25 }, "fontSize": 20, "firstCharacter": first });
    let baseline = json!({ "position": { "x": 0, "y": 25 }, "width": 22, "lineY": 0, "lineHeight": 30,
        "firstCharacter": 0, "endCharacter": 2 });
    let derived = json!({ "glyphs": [glyph(0, 0), glyph(12, 1)], "baselines": [baseline],
        "logicalIndexToCharacterOffsetMap": [0, 12] });
    // The node: black, its characters and the layout
    let fields = json!({ "fillPaints": [solid(0, 0, 0)], "fontSize": 20,
        "fontName": { "family": "Inter", "style": "Regular" }, "textData": { "characters": "Hi" },
        "derivedTextData": derived });
    boxed_at(20, 10, "TEXT", [10.0, 10.0, 60.0, 30.0], "!", fields)
}

// Ported: packages/engine-ts/test/figma-scene.test.ts "F-FIG-20 text > [F-FIG-20] draws the glyph outlines the file stores, and offers the lines for search, copy and selection"
#[test]
fn f_fig_20_draws_stored_glyphs_and_offers_their_lines() {
    let h = open(&doc(&[stored()], &[], &text_blobs()));
    let b = render(h.as_ref(), 0, 1.0);
    assert!(near(at(&b, 15, 28), BLACK, 3) && near(at(&b, 35, 28), WHITE, 3));
    // The run: text "Hi", one edge for each character and the end of the line
    let runs = h.text_runs(0);
    assert_eq!((runs.len(), runs[0].text.as_str()), (1, "Hi"));
    assert_eq!(runs[0].edges_pt, [10.0, 22.0, 32.0]);
    assert_eq!(h.text(None), "Hi");
    // Search works on the stored lines
    let hits = h.find("i", &FindOptions::default(), &CancelToken::default()).unwrap();
    let [FindHit::Paged { index, text, .. }] = hits.as_slice() else { panic!("{hits:?}") };
    assert_eq!((*index, text.as_str()), (0, "i"));
}

// Ported: packages/engine-ts/test/figma-scene.test.ts "F-FIG-20 text > [F-FIG-20] lays text out itself when the file stores no layout"
#[test]
fn f_fig_20_lays_text_out_without_a_stored_layout() {
    // No derived data at all
    let fields = json!({ "fillPaints": [solid(0, 0, 0)], "fontSize": 20,
        "fontName": { "family": "Inter", "style": "Regular" }, "textData": { "characters": "Hello" } });
    let h = open(&doc(&[boxed_at(20, 10, "TEXT", [10.0, 10.0, 120.0, 30.0], "!", fields)], &[], &blobs()));
    let b = render(h.as_ref(), 0, 1.0);
    // Dark pixels inside the text box
    let ink = (10..40).flat_map(|y| (10..130).map(move |x| (x, y))).filter(|&(x, y)| at(&b, x, y)[0] < 100);
    assert!(ink.count() > 50);
    assert_eq!(texts(h.as_ref()), ["Hello"]);
}

/// A component (id 40) holding a 40 × 40 red square (id 41); the screen holds an instance (id 30) of it at (10, 10).
fn with_instance(instance: Value, symbol: &[Value], square: Value) -> Value {
    let fields = with(json!({ "symbolData": { "symbolID": g(40) } }), instance);
    let shown = boxed_at(30, 10, "INSTANCE", [10.0, 10.0, 40.0, 40.0], "!", fields);
    // The component and its square come after the screen
    let main = boxed_at(40, 1, "SYMBOL", [300.0, 0.0, 40.0, 40.0], "\"", json!({}));
    let extra = [vec![main, sq(41, 40, [0.0, 0.0], red(), square)], symbol.to_vec()].concat();
    doc(&[shown], &extra, &blobs())
}

fn overriding(row: Value) -> Value {
    json!({ "symbolData": { "symbolID": g(40), "symbolOverrides": [row] } })
}

// Ported: packages/engine-ts/test/figma-scene.test.ts "F-FIG-21 component instances > [F-FIG-21] draws an instance from its main component"
#[test]
fn f_fig_21_draws_an_instance_from_its_main() {
    let b = draw(&with_instance(json!({}), &[], json!({})));
    assert!(near(at(&b, 20, 20), RED, 3) && near(at(&b, 60, 20), WHITE, 3));
}

// Ported: packages/engine-ts/test/figma-scene.test.ts "F-FIG-21 component instances > [F-FIG-21] applies override rows by id path (by current id or by the old override key) and derived layout rows"
#[test]
fn f_fig_21_applies_override_and_derived_rows() {
    let path = |id| json!({ "guids": [g(id)] });
    // By the layer's current id, then by its old key
    let by_id = overriding(json!({ "guidPath": path(41), "fillPaints": [solid(0, 0, 255)] }));
    assert!(near(at(&draw(&with_instance(by_id, &[], json!({}))), 20, 20), BLUE, 3));
    let by_key = overriding(json!({ "guidPath": path(900), "fillPaints": [solid(0, 255, 0)] }));
    let keyed = with_instance(by_key, &[], json!({ "overrideKey": g(900) }));
    assert!(near(at(&draw(&keyed), 20, 20), GREEN, 3));
    // The derived row replaces the layer's outline and place; the instance does not clip, so it shows
    let row = json!({ "guidPath": path(41), "transform": mat(20.0, 0.0), "size": { "x": 80, "y": 40 },
        "fillGeometry": geom(2) });
    let moved = json!({ "frameMaskDisabled": true, "derivedSymbolData": [row] });
    let b = draw(&with_instance(moved, &[], json!({})));
    assert!(near(at(&b, 15, 20), WHITE, 3) && near(at(&b, 100, 20), RED, 3));
}

// Ported: packages/engine-ts/test/figma-scene.test.ts "F-FIG-21 component instances > [F-FIG-21] follows nested instances (outer rows win), component properties, and ignores recursion and missing mains"
#[test]
fn f_fig_21_follows_nested_instances_and_properties() {
    let inner = |id, parent, position, box_, main| {
        boxed_at(id, parent, "INSTANCE", box_, position, json!({ "symbolData": { "symbolID": g(main) } }))
    };
    // 1. Component 50 holds an instance (51) of component 40; the screen's instance of 50 overrides [51, 41]
    let row = json!({ "guidPath": { "guids": [g(51), g(41)] }, "fillPaints": [solid(0, 255, 0)] });
    let outer = json!({ "symbolData": { "symbolID": g(50), "symbolOverrides": [row] } });
    let holder = boxed_at(50, 1, "SYMBOL", [400.0, 0.0, 40.0, 40.0], "#", json!({}));
    let nested = with_instance(outer, &[holder, inner(51, 50, "!", [0.0, 0.0, 40.0, 40.0], 40)], json!({}));
    assert!(near(at(&draw(&nested), 20, 20), GREEN, 3));
    // 2. A boolean property hides or shows the layer that refers to it
    let set = |on: bool| json!({ "componentPropAssignments": [{ "defID": g(500), "value": { "boolValue": on } }] });
    let refers = json!({ "componentPropRefs": [{ "defID": g(500), "componentPropNodeField": "VISIBLE" }] });
    for (on, want) in [(false, WHITE), (true, RED)] {
        let b = draw(&with_instance(set(on), &[], refers.clone()));
        assert!(near(at(&b, 20, 20), want, 3), "{on}: {:?}", at(&b, 20, 20));
    }
    // 3. A component that holds an instance of itself, and an instance of a missing component
    let itself = [inner(42, 40, "!", [0.0, 0.0, 10.0, 10.0], 40)];
    let looped = open(&with_instance(json!({}), &itself, json!({})));
    assert_eq!(render(looped.as_ref(), 0, 1.0).width, 200);
    let missing = open(&with_instance(json!({ "symbolData": { "symbolID": g(999) } }), &[], json!({})));
    assert!(near(at(&render(missing.as_ref(), 0, 1.0), 20, 20), WHITE, 3));
    assert!(warns(missing.as_ref()));
}

// Ported: packages/engine-ts/test/figma-scene.test.ts "F-FIG-21 component instances > [F-FIG-21] replaces the text of a text layer through a text property, and drops a stored layout that is stale"
#[test]
fn f_fig_21_replaces_text_and_drops_a_stale_layout() {
    let glyph = json!({ "commandsBlob": 4, "position": { "x": 0, "y": 25 }, "fontSize": 20, "firstCharacter": 0 });
    let baseline = json!({ "position": { "x": 0, "y": 25 }, "width": 12, "lineY": 0, "lineHeight": 30,
        "firstCharacter": 0, "endCharacter": 2 });
    // The main holds a text layer "Hi" with a stored layout and a text property
    let fields = json!({ "fillPaints": [solid(0, 0, 0)], "fontSize": 20,
        "fontName": { "family": "Inter", "style": "Regular" }, "textData": { "characters": "Hi" },
        "derivedTextData": { "glyphs": [glyph], "baselines": [baseline] },
        "componentPropRefs": [{ "defID": g(501), "componentPropNodeField": "TEXT_DATA" }] });
    let label = boxed_at(41, 40, "TEXT", [0.0, 0.0, 80.0, 30.0], "!", fields);
    let sets = json!({ "symbolData": { "symbolID": g(40) }, "componentPropAssignments":
        [{ "defID": g(501), "value": { "textValue": { "characters": "Yo" } } }] });
    let shown = boxed_at(30, 10, "INSTANCE", [10.0, 10.0, 80.0, 30.0], "!", sets);
    let main = boxed_at(40, 1, "SYMBOL", [300.0, 0.0, 80.0, 30.0], "\"", json!({}));
    let h = open(&doc(&[shown], &[main, label], &text_blobs()));
    // The stored glyphs no longer fit, so the engine lays "Yo" out itself
    assert_eq!(texts(h.as_ref()), ["Yo"]);
}

// A message with no canvas at all opens to no screen
#[test]
fn f_fig_19_a_message_without_nodes_has_no_screen() {
    let h = open(&msg(&[], &[]));
    assert_eq!((h.page_count(), h.outline().len(), h.warnings().len()), (0, 0, 0));
}
