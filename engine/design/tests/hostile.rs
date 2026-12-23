//! Hostile `FigCraft` files (F-FIG-16) and every named limit at the limit and one past it: archive bombs, node count
//! and depth caps, cycles and shared children, wrong-typed fields, seeded mutation, page truncation, absurd sizes,
//! cancellation. Opening must end in a typed error or a handle whose screens render.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::*;
use serde_json::{Map, Value, json};
use vd_contracts::{
    AreaRenderRequest, CancelToken, CivilDateTime, DesignHandle, DocumentEngine, EngineError, EngineOpenRequest,
    FindOptions, OpenLimits, PageRenderRequest, Pos, RectPt, Warning, WarningCode,
};

fn design_with(bytes: &[u8], limits: OpenLimits) -> Vec<Warning> {
    try_design(bytes, limits).unwrap().warnings()
}

/// Opens and renders every screen.
fn draw_all(bytes: &[u8], limits: OpenLimits) -> Box<dyn DesignHandle> {
    let h = try_design(bytes, limits).unwrap();
    // Each screen once
    for i in 0..h.page_count() {
        render(h.as_ref(), i, 1.0);
    }
    h
}

/// A document of one white page with these screens.
fn screens(nodes: &[Spec]) -> Value {
    fig_doc(&[page("Page 1", rgba(255, 255, 255, 1.0), nodes)])
}

/// The bytes of one 10 × 10 screen holding these nodes.
fn small_screen(nodes: &[Spec]) -> Vec<u8> {
    fig_bytes(&screens(&[frame([0.0, 0.0, 10.0, 10.0], json!({}), nodes)]))
}

fn red_box(props: Value) -> Spec {
    rect([0.0, 0.0, 10.0, 10.0], solid(255, 0, 0), props)
}

/// The colour at the middle of the first 10 × 10 screen, with the warnings.
fn middle(bytes: &[u8]) -> (Rgb, Vec<Warning>) {
    let h = design(bytes);
    let b = render(h.as_ref(), 0, 1.0);
    (at(&b, 5, 5), h.warnings())
}

const CAPPED: Warning = Warning { code: WarningCode::ObjectNotDrawn, count: 1 };

// Ported: packages/engine-ts/test/design-hostile.test.ts "F-FIG-16 hostile input > [F-FIG-16] refuses an archive whose document.json would unpack past the limits"
#[test]
fn f_fig_16_refuses_an_archive_that_unpacks_past_the_limits() {
    // Five million zeros pack to a few kilobytes
    let zeros = vec![0u8; 5_000_000];
    let bomb = zip(&[("document.json", &zeros)], true);
    assert!(bomb.len() < 20_000);
    // The part limit, then the compression ratio
    let small = OpenLimits { max_part_bytes: 1_000_000, ..limits() };
    let part = EngineError::Limit { limit: "maxPartBytes".into(), value: Some(5_000_000), max: Some(1_000_000) };
    assert_eq!(refused(&bomb, small), part);
    let ratio = refused(&bomb, limits());
    assert!(matches!(&ratio, EngineError::Limit { limit, .. } if limit == "maxCompressionRatio"), "{ratio:?}");
}

// The document itself may be exactly as large as a part may be
#[test]
fn f_fig_16_holds_the_document_to_the_part_limit() {
    let doc = screens(&[red_box(json!({}))]);
    // The bare JSON is what the archive unpacks to
    let size = bare(&doc).len() as u64;
    let limit = |max_part_bytes| OpenLimits { max_part_bytes, ..limits() };
    assert!(try_design(&fig_bytes(&doc), limit(size)).is_ok());
    // One byte less than it needs
    let over = EngineError::Limit { limit: "maxPartBytes".into(), value: Some(size), max: Some(size - 1) };
    assert_eq!(refused(&fig_bytes(&doc), limit(size - 1)), over);
}

// Ported: packages/engine-ts/test/design-hostile.test.ts "F-FIG-16 hostile input > [F-FIG-16] caps the number of nodes"
#[test]
fn f_fig_16_caps_the_number_of_nodes() {
    // Nodes of nothing but an id and a type
    let document = |count: u32| {
        let nodes: Map<String, Value> =
            (1..=count).map(|i| (i.to_string(), json!({ "id": i, "type": "rectangle" }))).collect();
        bare(&json!({ "format": "figcraft", "version": 1, "name": "x", "pages": [], "nodes": nodes }))
    };
    // 200 000 is the cap: at it the document opens, one past it is refused
    assert_eq!(design(&document(200_000)).page_count(), 0);
    let many = EngineError::CorruptDocument { reason: "too many nodes".into() };
    assert_eq!(refused(&document(200_001), limits()), many);
    assert_eq!(refused(&document(200_100), limits()), many);
}

// Ported: packages/engine-ts/test/design-hostile.test.ts "F-FIG-16 hostile input > [F-FIG-16] survives cycles, shared children, missing ids and a chain deeper than the cap"
#[test]
fn f_fig_16_survives_cycles_shared_children_and_deep_chains() {
    // A frame that lists itself and the page, a child under two parents, an id that does not exist
    let mut doc = screens(&[
        frame([0.0, 0.0, 100.0, 100.0], json!({ "fills": [solid(255, 0, 0)] }), &[]),
        frame([0.0, 100.0, 100.0, 100.0], json!({}), &[]),
    ]);
    doc["nodes"]["2"]["children"] = json!([2, 1, 3, 9999]);
    doc["nodes"]["3"]["children"] = json!([2]);
    assert_eq!(draw_all(&fig_bytes(&doc), limits()).page_count(), 2);
    // A hundred frames inside each other
    let deep = (0..100).fold(red_box(json!({})), |inner, _| frame([0.0, 0.0, 100.0, 100.0], json!({}), &[inner]));
    assert_eq!(draw_all(&fig_bytes(&screens(&[deep])), limits()).page_count(), 1);
}

// Written for P3-06: two instances that hold each other
#[test]
fn f_fig_16_ends_an_instance_cycle() {
    // A screen whose only child starts the cycle
    let mut doc = screens(&[frame([0.0, 0.0, 10.0, 10.0], json!({}), &[])]);
    let instance = |id: u32, child: u32, fill: Value| {
        json!({ "id": id, "type": "instance", "width": 10, "height": 10, "fills": [fill], "component": child,
            "children": [child] })
    };
    doc["nodes"]["2"]["children"] = json!([10]);
    let half = |fill: Value| with(fill, json!({ "opacity": 0.5 }));
    doc["nodes"]["10"] = instance(10, 11, half(solid(0, 0, 255)));
    doc["nodes"]["11"] = instance(11, 10, half(solid(255, 0, 0)));
    // Each is drawn once, the second over the first: the walk stops where it would come round
    let (colour, warnings) = middle(&fig_bytes(&doc));
    assert_eq!((colour, warnings), ([192, 64, 128], vec![]));
}

// An operand group that holds itself, moving two points each time round, is walked once
#[test]
fn f_fig_16_ends_a_cycle_inside_a_boolean() {
    // The boolean holds a group that lists a box and itself
    let mut doc = screens(&[frame([0.0, 0.0, 10.0, 10.0], json!({}), &[])]);
    doc["nodes"]["2"]["children"] = json!([10]);
    doc["nodes"]["10"] = json!({ "id": 10, "type": "booleanOp", "width": 10, "height": 10, "children": [11],
        "fills": [solid(255, 0, 0)] });
    doc["nodes"]["11"] = json!({ "id": 11, "type": "group", "transform": moved(2.0, 0.0), "children": [12, 11] });
    doc["nodes"]["12"] = json!({ "id": 12, "type": "rectangle", "width": 2, "height": 10 });
    // Walked twice, the box would reach the second probe
    let h = design(&fig_bytes(&doc));
    let b = render(h.as_ref(), 0, 1.0);
    assert_eq!((at(&b, 3, 5), at(&b, 8, 5)), (RED, WHITE));
}

// A node at depth 64 is drawn, one at depth 65 is not (the screen is depth 0)
#[test]
fn f_fig_16_stops_at_the_depth_limit() {
    // Boxes of one type around a red one
    let chain = |node_type: &str, links: u32| {
        let inner = red_box(json!({}));
        (0..links).fold(inner, |inner, _| boxed(node_type, [0.0, 0.0, 10.0, 10.0], json!({}), &[inner]))
    };
    let colour = |node: Spec| middle(&fig_bytes(&screens(&[node]))).0;
    assert_eq!(colour(chain("frame", 64)), RED);
    assert_eq!(colour(chain("frame", 65)), WHITE);
    // Groups measured through their own walk stop at the same depth
    let framed = |links| frame([0.0, 0.0, 10.0, 10.0], json!({}), &[chain("group", links)]);
    assert_eq!(colour(framed(63)), RED);
    assert_eq!(colour(framed(64)), WHITE);
}

// Thirty groups that each list the next one twice would be a thousand million visits
#[test]
fn f_fig_16_ends_a_shared_child_bomb() {
    // A screen that lists the first group twice
    let mut doc = screens(&[frame([0.0, 0.0, 10.0, 10.0], json!({}), &[])]);
    doc["nodes"]["2"]["children"] = json!([100, 100]);
    for i in 100..130 {
        doc["nodes"][i.to_string()] = json!({ "id": i, "type": "group", "children": [i + 1, i + 1] });
    }
    doc["nodes"]["130"] = json!({ "id": 130, "type": "rectangle", "width": 10, "height": 10,
        "fills": [solid(255, 0, 0)] });
    assert_eq!(middle(&fig_bytes(&doc)), (RED, vec![CAPPED]));
    // With nothing to draw at the bottom, only the count of visits ends it
    doc["nodes"]["130"]["fills"] = json!([]);
    assert_eq!(middle(&fig_bytes(&doc)), (WHITE, vec![CAPPED]));
}

// Ported: packages/engine-ts/test/design-hostile.test.ts "F-FIG-16 hostile input > [F-FIG-16] reads wrong-typed and out-of-range fields as their defaults"
#[test]
fn f_fig_16_reads_wrong_typed_fields_as_defaults() {
    // Strings where numbers belong, huge sizes, broken transforms, unknown paint and effect kinds
    let odd = fig(
        "rectangle",
        json!({
            "width": "wide", "height": 1e308, "transform": [1, "x", 0, 1],
            "fills": [{ "type": "solid", "color": "red", "opacity": "half" }, { "type": "plaid" }, 7,
                gradient("linear", &[], [0.0, 0.0], [0.0, 0.0], [0.0, 0.0])],
            "strokes": "none",
            "stroke": { "weight": -5, "align": "diagonal", "sides": [1], "dashes": [-1, "a"] },
            "effects": [{ "type": "fireworks" },
                drop_shadow(rgba(0, 0, 0, 1.0), 1e9, 1e9, 1e9, json!({ "spread": 1e12 }))],
            "blend": "bogus", "corners": { "radii": ["a"] },
        }),
        &[],
    );
    // A healthy node beside the odd one
    let inner = rect([10.0, 10.0, 40.0, 40.0], solid(255, 0, 0), json!({}));
    let h = draw_all(&fig_bytes(&screens(&[frame([0.0, 0.0, 100.0, 100.0], json!({}), &[odd, inner])])), limits());
    assert_eq!(h.page_count(), 1);
    // Three features by name, and one effect
    let found = [
        Warning { code: WarningCode::FeatureNotSupported, count: 2 },
        Warning { code: WarningCode::EffectNotDrawn, count: 1 },
    ];
    assert_eq!(h.warnings(), found);
}

/// Every member of every object and array under `v`, as JSON pointers.
fn places(v: &Value, at: &str, out: &mut Vec<(String, String)>) {
    let members: Vec<(String, &Value)> = match v {
        Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Value::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
        _ => return,
    };
    // Parent first, then what is under it
    // Objects by key, arrays by position
    for (k, member) in members {
        out.push((at.to_owned(), k.clone()));
        places(member, &format!("{at}/{k}"), out);
    }
}

/// A document with every feature.
// The sweep of 6.28 is the value v1.0 uses
#[allow(clippy::approx_constant)]
fn everything() -> Value {
    // A gradient with strokes, dashes and corners
    let radial = gradient(
        "radial",
        &[(0.0, rgba(255, 0, 0, 1.0)), (1.0, rgba(0, 0, 255, 1.0))],
        [0.5, 0.5],
        [0.5, 1.0],
        [1.0, 0.5],
    );
    let black = || solid(0, 0, 0);
    let outlined = json!({ "strokes": [black()], "stroke": stroke_of(3.0, "outside", json!({ "dashes": [4, 2] })),
        "corners": { "radii": [8, 8, 8, 8], "smoothing": 0 } });
    // A boolean of two squares
    let operand = |x: f64| rect([x, x, 50.0, 50.0], black(), json!({}));
    // A triangle as a vector network
    let segment = |a: u32, b: u32| json!({ "a": a, "b": b, "ta": [0, 0], "tb": [0, 0] });
    let network = json!({ "vertices": [{ "x": 0, "y": 0 }, { "x": 80, "y": 0 }, { "x": 40, "y": 80 }],
        "segments": [segment(0, 1), segment(1, 2), segment(2, 0)],
        "regions": [{ "loops": [[0, 1, 2]], "winding": "nonZero" }] });
    // A clipping frame with a shadow holds them all
    let shadow = drop_shadow(rgba(0, 0, 0, 0.5), 0.0, 4.0, 8.0, json!({}));
    let props = json!({ "clip": true, "fills": [solid(255, 255, 255)], "effects": [shadow] });
    // Then text, a mask and a node it masks
    let children = [
        rect([10.0, 10.0, 80.0, 80.0], radial, outlined),
        boxed(
            "booleanOp",
            [100.0, 10.0, 80.0, 80.0],
            json!({ "op": "subtract", "fills": [solid(0, 128, 0)] }),
            &[operand(0.0), operand(25.0)],
        ),
        boxed("vector", [10.0, 100.0, 80.0, 80.0], json!({ "fills": [solid(255, 0, 0)], "network": network }), &[]),
        text_node([100.0, 110.0, 90.0, 60.0], "Fuzz text that wraps", 14.0, black(), json!({}), json!({})),
        boxed(
            "ellipse",
            [120.0, 120.0, 40.0, 40.0],
            json!({ "is_mask": true, "fills": [black()], "start": 0, "sweep": 6.28, "inner": 0.3 }),
            &[],
        ),
        rect([100.0, 100.0, 100.0, 100.0], solid(255, 0, 255), json!({})),
    ];
    screens(&[frame([0.0, 0.0, 200.0, 200.0], props, &children)])
}

// Ported: packages/engine-ts/test/design-hostile.test.ts "F-FIG-16 hostile input > [F-FIG-16] never throws for mutated documents (seeded fuzz): a typed error or a screen that renders"
#[test]
fn f_fig_16_never_fails_untyped_on_mutated_documents() {
    // The generator and the seed of v1.0
    let base = everything();
    let mut seed: u64 = 777;
    let mut rnd = |n: usize| {
        seed = (seed * 1_664_525 + 1_013_904_223) % (1 << 32);
        seed as usize % n
    };
    // `null` stands for the missing value
    let values = [
        Value::Null,
        json!("x"),
        json!(-1),
        json!(0),
        json!(1e308),
        json!([]),
        json!({}),
        json!([1, 2, 3]),
        json!(true),
        json!({ "type": "solid" }),
        json!("NaN"),
        json!(9_007_199_254_740_992_u64),
        json!([0, 0, 0, 0, 0, 0]),
    ];
    // Each document is opened and every answer asked for
    let (mut typed, mut drawn) = (0, 0);
    for _ in 0..120 {
        let mut doc = base.clone();
        let mut all = Vec::new();
        places(&doc["nodes"], "/nodes", &mut all);
        // Three members replaced; one that an earlier change removed is passed over
        for _ in 0..3 {
            let (parent, key) = all[rnd(all.len())].clone();
            let value = values[rnd(values.len())].clone();
            match doc.pointer_mut(&parent) {
                Some(Value::Object(o)) => drop(o.insert(key, value)),
                Some(Value::Array(a)) => {
                    if let Some(slot) = key.parse::<usize>().ok().and_then(|i| a.get_mut(i)) {
                        *slot = value;
                    }
                }
                _ => {}
            }
        }
        // Every outcome is a value: an error of the engine's type, or a handle that answers
        match try_design(&bare(&doc), limits()) {
            Ok(h) => {
                let cancel = CancelToken::default();
                let draw = |page| h.render(&PageRenderRequest { page, scale: 1.0 }, &cancel);
                // A screen that cannot be drawn counts as a typed error, as in v1.0
                if (0..h.page_count()).any(|page| draw(page).is_err()) {
                    typed += 1;
                    continue;
                }
                h.text_runs(0);
                h.find("a", &FindOptions::default(), &CancelToken::default()).unwrap();
                h.text(None);
                h.outline();
                drawn += 1;
            }
            Err(_) => typed += 1,
        }
    }
    // Most mutations still leave something to draw
    assert_eq!(typed + drawn, 120);
    assert!(drawn > 40, "{drawn}");
}

// Ported: packages/engine-ts/test/design-hostile.test.ts "F-FIG-16 hostile input > [F-FIG-16] truncates screens past the page limit, refuses absurd bitmaps, and makes no links from text"
#[test]
fn f_fig_16_truncates_refuses_absurd_bitmaps_and_makes_no_links() {
    // Five screens side by side under a limit of two
    let five: Vec<Spec> = (0..5).map(|i| frame([f64::from(i) * 300.0, 0.0, 100.0, 100.0], json!({}), &[])).collect();
    let h = draw_all(&fig_bytes(&screens(&five)), OpenLimits { max_pages: 2, ..limits() });
    assert_eq!(h.page_count(), 2);
    assert_eq!(h.warnings(), [Warning { code: WarningCode::PagesTruncated, count: 1 }]);
    let huge = design(&fig_bytes(&screens(&[frame([0.0, 0.0, 150_000.0, 100.0], json!({}), &[])])));
    let refused = huge.render(&PageRenderRequest { page: 0, scale: 1.0 }, &CancelToken::default());
    let over = EngineError::Limit { limit: "maxBitmapSide".into(), value: Some(150_000), max: Some(16_384) };
    assert_eq!(refused, Err(over));
    // A link member on a text is not read
    let linked = json!({ "link": "https://example.org/" });
    let click = text_node([0.0, 0.0, 200.0, 50.0], "click", 20.0, solid(0, 0, 0), json!({}), linked);
    let link = design(&fig_bytes(&screens(&[frame([0.0, 0.0, 200.0, 50.0], json!({}), &[click])])));
    assert_eq!(link.links(0), []);
}

// The page limit: all at the limit, truncated one below, and one screen however low it is
#[test]
fn f_fig_16_counts_screens_against_the_page_limit() {
    // Three screens of one point
    let three: Vec<Spec> = (0..3).map(|i| frame([f64::from(i), 0.0, 1.0, 1.0], json!({}), &[])).collect();
    let open = |max_pages| try_design(&fig_bytes(&screens(&three)), OpenLimits { max_pages, ..limits() }).unwrap();
    let truncated = vec![Warning { code: WarningCode::PagesTruncated, count: 1 }];
    assert_eq!((open(3).page_count(), open(3).warnings()), (3, vec![]));
    assert_eq!((open(2).page_count(), open(2).warnings()), (2, truncated.clone()));
    assert_eq!((open(0).page_count(), open(0).warnings()), (1, truncated.clone()));
    // One screen under a limit of none is shown, and counts as cut
    let one = OpenLimits { max_pages: 0, ..limits() };
    assert_eq!(design_with(&small_screen(&[]), one), truncated);
}

// The pages' child lists are looked at up to 2 000 000 entries; a screen past them is left out
#[test]
fn f_fig_16_holds_the_search_for_screens_to_its_limit() {
    let document = |ids: usize| {
        // A page of ids that lead nowhere, listed twenty times, then a page with one screen
        let mut doc = screens(&[]);
        doc["nodes"]["1"]["children"] = json!(vec![999_999; ids]);
        doc["nodes"]["2"] = json!({ "id": 2, "type": "page", "children": [3] });
        doc["nodes"]["3"] = json!({ "id": 3, "type": "frame", "width": 1, "height": 1 });
        doc["pages"] = json!([vec![1; 20].as_slice(), &[2]].concat());
        let h = design(&bare(&doc));
        (h.page_count(), h.warnings())
    };
    // 20 × 99 999 + 1 entries, then 20 × 100 000 + 1
    assert_eq!(document(99_999), (1, vec![]));
    assert_eq!(document(100_000), (0, vec![Warning { code: WarningCode::PagesTruncated, count: 1 }]));
}

// A screen up to 200 000 points is one; the bitmap limit is met exactly and passed by one
#[test]
fn f_fig_16_holds_screen_and_bitmap_sizes() {
    let wide = |w: f64| design(&fig_bytes(&screens(&[frame([0.0, 0.0, w, 1.0], json!({}), &[])])));
    assert_eq!((wide(200_000.0).page_count(), wide(200_001.0).page_count()), (1, 0));
    let request = PageRenderRequest { page: 0, scale: 1.0 };
    let cancel = CancelToken::default();
    assert_eq!(wide(16_384.0).render(&request, &cancel).map(|b| b.width), Ok(16_384));
    let over = EngineError::Limit { limit: "maxBitmapSide".into(), value: Some(16_385), max: Some(16_384) };
    assert_eq!(wide(16_385.0).render(&request, &cancel), Err(over));
    // A scale that is nothing, negative or not a number draws nothing
    for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let h = wide(10.0);
        let refused = h.render(&PageRenderRequest { page: 0, scale }, &cancel);
        assert!(matches!(refused, Err(EngineError::Limit { .. })), "{scale}");
    }
    // A tile is measured by its area, not by the screen
    let area = RectPt { x: 0.0, y: 0.0, w: 10.0, h: 1.0 };
    let tile = wide(20_000.0).render_area(&AreaRenderRequest { page: 0, scale: 1.0, area }, &cancel);
    assert_eq!(tile.map(|b| b.width), Ok(10));
}

// A page number from outside is checked, however large
#[test]
fn f_fig_16_refuses_pages_that_do_not_exist() {
    // A document of one screen
    let h = design(&small_screen(&[]));
    let cancel = CancelToken::default();
    let missing = EngineError::Validation { field: "page".into() };
    for page in [1, u32::MAX] {
        assert_eq!(h.page_size(page), Err(missing.clone()));
        assert_eq!(h.render(&PageRenderRequest { page, scale: 1.0 }, &cancel), Err(missing.clone()));
        assert_eq!(h.text_runs(page), []);
    }
    // A selection to the far end stops after the last screen
    let pos = |page| Pos { page, run: 0, offset: 0 };
    assert_eq!(h.selection_rects(pos(0), pos(u32::MAX)), []);
    assert_eq!(h.text(Some((pos(0), pos(u32::MAX)))), "");
}

// Vertices and segments past 100 000 of a network are not read, nor loops past 1024 of a region
#[test]
fn f_fig_16_holds_networks_to_their_limits() {
    let stroked = |network: Value| {
        let props = json!({ "strokes": [solid(255, 0, 0)], "stroke": stroke_of(20.0, "center", json!({})),
            "network": network });
        middle(&small_screen(&[boxed("vector", [0.0, 0.0, 10.0, 10.0], props, &[])])).0
    };
    // Red shows only when the last part was read
    let segment = |a: usize, b: usize| json!({ "a": a, "b": b });
    // The second end of the line is the last vertex read, then the first one dropped
    let by_vertex = |last: usize| {
        let mut vertices = vec![json!({ "x": 0, "y": 5 }); last];
        vertices.push(json!({ "x": 10, "y": 5 }));
        stroked(json!({ "vertices": vertices, "segments": [segment(0, last)] }))
    };
    assert_eq!((by_vertex(99_999), by_vertex(100_000)), (RED, WHITE));
    // The line is the last segment read, then the first one dropped
    let by_segment = |before: usize| {
        let mut segments = vec![segment(7, 8); before];
        segments.push(segment(0, 1));
        stroked(json!({ "vertices": [{ "x": 0, "y": 5 }, { "x": 10, "y": 5 }], "segments": segments }))
    };
    assert_eq!((by_segment(99_999), by_segment(100_000)), (RED, WHITE));
    // A square loop after `before` empty ones
    let by_loop = |before: usize| {
        let mut loops = vec![json!([]); before];
        loops.push(json!([0, 1, 2, 3]));
        let corners = [(0, 0), (10, 0), (10, 10), (0, 10)].map(|(x, y)| json!({ "x": x, "y": y }));
        let network = json!({ "vertices": corners, "regions": [{ "loops": loops }],
            "segments": [segment(0, 1), segment(1, 2), segment(2, 3), segment(3, 0)] });
        let props = json!({ "fills": [solid(255, 0, 0)], "network": network });
        middle(&small_screen(&[boxed("vector", [0.0, 0.0, 10.0, 10.0], props, &[])])).0
    };
    assert_eq!((by_loop(1023), by_loop(1024)), (RED, WHITE));
}

// Sixty-four paints of a list are read, and thirty-two effects
#[test]
fn f_fig_16_holds_paint_lists_to_their_limit() {
    // Hidden paints count against the limit too
    let listed = |before: usize| {
        let mut fills = vec![with(solid(0, 0, 255), json!({ "visible": false })); before];
        fills.push(solid(255, 0, 0));
        middle(&small_screen(&[boxed("rectangle", [0.0, 0.0, 10.0, 10.0], json!({ "fills": fills }), &[])])).0
    };
    assert_eq!((listed(63), listed(64)), (RED, WHITE));
}

// 512 gradient stops and 12 dash lengths are read
#[test]
fn f_fig_16_holds_stops_and_dashes_to_their_limits() {
    // Stops first
    let stops = |before: usize| {
        let mut list = vec![(0.0, rgba(255, 0, 0, 1.0)); before];
        list.push((1.0, rgba(0, 0, 255, 1.0)));
        let paint = gradient("linear", &list, [0.0, 0.0], [1.0, 0.0], [0.0, 1.0]);
        middle(&small_screen(&[rect([0.0, 0.0, 10.0, 10.0], paint, json!({}))])).0 != RED
    };
    // The blue stop is the last one read, then the first one dropped
    assert_eq!((stops(511), stops(512)), (true, false));
    let dashed = |count: usize, x: u32| {
        let mut dashes = vec![2; count];
        dashes.push(100);
        let stroke = stroke_of(6.0, "center", json!({ "dashes": dashes }));
        let line = boxed("line", [0.0, 5.0, 80.0, 0.0], json!({ "strokes": [solid(0, 0, 0)], "stroke": stroke }), &[]);
        let h = design(&fig_bytes(&screens(&[frame([0.0, 0.0, 80.0, 10.0], json!({}), &[line])])));
        at(&render(h.as_ref(), 0, 1.0), x, 5)
    };
    // The long entry is read as the eleventh (a dash) and the twelfth (a gap), not as the thirteenth
    assert_eq!(dashed(10, 49), BLACK);
    assert_eq!(dashed(11, 49), WHITE);
    assert_eq!(dashed(12, 51), WHITE);
}

// A node keeps 100 000 child ids and a document 10 000 pages
#[test]
fn f_fig_16_holds_children_and_pages_to_their_limits() {
    // Ids that lead nowhere come before the real one
    let child = |before: usize| {
        let mut doc = screens(&[frame([0.0, 0.0, 10.0, 10.0], json!({}), &[red_box(json!({}))])]);
        let mut children = vec![999_999; before];
        children.push(3);
        doc["nodes"]["2"]["children"] = json!(children);
        middle(&bare(&doc)).0
    };
    assert_eq!((child(99_999), child(100_000)), (RED, WHITE));
    // The same page many times, then one of its own
    let last_page = |before: usize| {
        let mut doc = screens(&[frame([0.0, 0.0, 1.0, 1.0], json!({}), &[])]);
        doc["nodes"]["3"] = json!({ "id": 3, "type": "page", "name": "last", "children": [2] });
        let mut pages = vec![1; before];
        pages.push(3);
        doc["pages"] = json!(pages);
        let many = OpenLimits { max_pages: 20_000, ..limits() };
        let h = try_design(&bare(&doc), many).unwrap();
        (h.page_count(), h.outline().last().map(|o| o.title.clone()))
    };
    // Its name shows only when it was read
    assert_eq!(last_page(9_999), (10_000, Some("last".into())));
    assert_eq!(last_page(10_000), (10_000, Some("Page 1".into())));
}

// The 300 000th display op of a screen is drawn, the next is not
#[test]
fn f_fig_16_holds_a_screen_to_its_op_limit() {
    // One op for each fill
    let filled = |count: usize, props: Value| {
        let fills = vec![solid(0, 0, 255); count];
        rect([0.0, 0.0, 1.0, 1.0], solid(0, 0, 0), with(json!({ "fills": fills }), props))
    };
    let screen = |last: usize| {
        let mut nodes = vec![filled(64, json!({})); 4687];
        nodes.push(filled(last, json!({})));
        nodes.push(red_box(json!({})));
        middle(&small_screen(&nodes))
    };
    // 4687 × 64 = 299 968 ops come first
    assert_eq!(screen(31), (RED, vec![]));
    assert_eq!(screen(32), (WHITE, vec![CAPPED]));
}

// Many large outlines together pass the geometry budget: the screen is drawn partly and says so
#[test]
fn f_fig_16_holds_a_screen_to_its_geometry_budget() {
    // A network of 100 000 segments
    let corners = [(0, 0), (10, 0), (10, 10), (0, 10)].map(|(x, y)| json!({ "x": x, "y": y }));
    let segments: Vec<Value> = (0..100_000).map(|i| json!({ "a": i % 4, "b": (i + 1) % 4 })).collect();
    let network = json!({ "vertices": corners, "segments": segments, "regions": [] });
    let mut doc = screens(&[frame([0.0, 0.0, 10.0, 10.0], json!({}), &[red_box(json!({}))])]);
    doc["nodes"]["4"] = json!({ "id": 4, "type": "vector", "width": 10, "height": 10, "network": network,
        "strokes": [solid(0, 0, 0)], "stroke": stroke_of(1.0, "center", json!({})) });
    // The same node listed again and again under different groups
    let groups: Vec<u32> = (10..300).collect();
    for &g in &groups {
        doc["nodes"][g.to_string()] = json!({ "id": g, "type": "group", "children": [4] });
    }
    doc["nodes"]["2"]["children"] = json!([[3].as_slice(), &groups].concat());
    let h = design(&fig_bytes(&doc));
    render(h.as_ref(), 0, 1.0);
    assert_eq!(h.warnings(), [CAPPED]);
}

// A text keeps 100 000 units and lays out 20 000 characters
#[test]
fn f_fig_16_holds_text_to_its_limit() {
    // One line that does not wrap
    let lines = |count: usize| {
        let auto = json!({ "auto_resize": "widthAndHeight" });
        let node = text_node([0.0, 0.0, 10.0, 10.0], &"a".repeat(count), 10.0, solid(0, 0, 0), auto, json!({}));
        let h = design(&small_screen(&[node]));
        h.text_runs(0).iter().map(|r| r.text.len()).collect::<Vec<_>>()
    };
    // At the limit, one past it, and past what is kept
    assert_eq!(lines(20_000), [20_000]);
    assert_eq!(lines(20_001), [20_000]);
    assert_eq!(lines(100_005), [20_000]);
}

// An image is named by at most 128 plain characters; a member that cannot be read blanks the screen
#[test]
fn f_fig_16_reads_images_only_by_plain_names_and_within_the_limits() {
    let red = png(1, 1, |_, _| [255, 0, 0, 255]);
    let screen = |hash: &str| {
        let paint = json!({ "type": "image", "image": hash });
        let node = rect([0.0, 0.0, 10.0, 10.0], paint, json!({}));
        screens(&[frame([0.0, 0.0, 10.0, 10.0], json!({}), &[node])])
    };
    let skipped = vec![Warning { code: WarningCode::ImageSkipped, count: 1 }];
    // Names at and past the longest, then other characters
    let long = "a".repeat(129);
    for (hash, colour, warnings) in [
        (&long[1..], RED, vec![]),
        (&long[..], WHITE, skipped.clone()),
        ("Az_9-", RED, vec![]),
        ("a.b", WHITE, skipped.clone()),
        ("", WHITE, skipped.clone()),
    ] {
        assert_eq!(middle(&archive(&screen(hash), &[(hash, &red)])), (colour, warnings), "{hash}");
    }
    // The bare JSON has no images
    assert_eq!(middle(&bare(&screen("a"))), (WHITE, skipped));
    // A member whose deflate stream is damaged: the screen is blank and says so
    let mut damaged = archive(&screen("bad"), &[("bad", &red)]);
    let name = damaged.windows(10).position(|w| w == b"images/bad").unwrap();
    damaged[name + 10] = 0xff;
    assert_eq!(middle(&damaged), (WHITE, vec![CAPPED]));
    // The walk stops there: what comes after the picture leaves no note
    let mut followed = screen("bad");
    followed["nodes"]["9"] = json!({ "id": 9, "type": "rectangle", "width": 10, "height": 10,
        "fills": [{ "type": "image", "image": "gone" }] });
    followed["nodes"]["2"]["children"] = json!([3, 9]);
    let mut damaged = archive(&followed, &[("bad", &red)]);
    let name = damaged.windows(10).position(|w| w == b"images/bad").unwrap();
    damaged[name + 10] = 0xff;
    assert_eq!(middle(&damaged), (WHITE, vec![CAPPED]));
}

// A cancelled request answers so and leaves nothing behind
#[test]
fn f_fig_16_stops_when_cancelled() {
    let cancelled = CancelToken::default();
    cancelled.cancel();
    let today = CivilDateTime { year: 2026, month: 1, day: 1, hour: 0, minute: 0, second: 0 };
    let bytes = small_screen(&[red_box(json!({}))]);
    let request = EngineOpenRequest {
        name: "a.figcraft".into(),
        bytes: bytes.as_slice().into(),
        password: None,
        limits: limits(),
        today,
    };
    assert_eq!(engine().open(request, &cancelled).err(), Some(EngineError::Cancelled));
    // Drawing and searching are given up the same way
    let h = design(&bytes);
    let draw = PageRenderRequest { page: 0, scale: 1.0 };
    assert_eq!(h.render(&draw, &cancelled), Err(EngineError::Cancelled));
    // Before the page is even looked for
    assert_eq!(h.render(&PageRenderRequest { page: 9, scale: 1.0 }, &cancelled), Err(EngineError::Cancelled));
    let find = h.find("a", &FindOptions::default(), &cancelled);
    assert_eq!(find, Err(EngineError::Cancelled));
    // The next request draws the whole screen
    assert_eq!(at(&h.render(&draw, &CancelToken::default()).unwrap(), 5, 5), RED);
    assert_eq!(h.warnings(), []);
}
