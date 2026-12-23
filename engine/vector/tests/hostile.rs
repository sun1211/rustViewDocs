//! Hostile `VectorCraft` files (F-VEC-20): size and decompression caps, nesting, object and anchor counts, blend and
//! repeat explosions, wrong-typed fields, damaged data, a seeded mutation fuzz, linked and placed content, page
//! truncation. Opening must end in a typed error or a handle whose pages render.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use common::*;
use serde_json::{Value, json};
use vd_contracts::{CancelToken, EngineError, OpenLimits, PageRenderRequest, VectorHandle, WarningCode};
use vd_engine_vector::budget::Budget;
use vd_engine_vector::read::gunzip_bounded;

/// Opens and renders every artboard.
fn draw_all(data: &[u8], limits: OpenLimits) -> Result<Box<dyn VectorHandle>, EngineError> {
    let h = try_vector(data, limits)?;
    // Every page is rendered, so lowering and drawing run too
    for page in 0..h.page_count() {
        h.render(&PageRenderRequest { page, scale: 1.0 }, &CancelToken::default())?;
    }
    Ok(h)
}

/// The limit an error names.
fn limit_of(e: Option<EngineError>) -> (String, Option<u64>) {
    // Any other outcome fails the test
    match e {
        Some(EngineError::Limit { limit, max, .. }) => (limit, max),
        other => panic!("{other:?}"),
    }
}

// Ported: packages/engine-ts/test/vector-hostile.test.ts "F-VEC-20 hostile input > [F-VEC-20] refuses a gzip bomb by its unpacked size, before it is held in memory"
#[test]
fn f_vec_20_refuses_a_gzip_bomb_by_its_unpacked_size() {
    // 3 MB of zeros packs to a few KB: unpacking is cut at the cap, directly and by the open limits
    let bomb = gzip(&vec![0; 3_000_000]);
    assert!(bomb.len() < 10_000);
    assert_eq!(limit_of(gunzip_bounded(&bomb, 1_000_000).err()).0, "maxUnpackedBytes");
    assert_eq!(gunzip_bounded(&bomb, 4_000_000).unwrap().len(), 3_000_000);
    assert_eq!(refused(&bomb), "CorruptDocumentError");
    // The open limits cap it below the default
    let small = OpenLimits { max_total_bytes: 1_000_000, ..limits() };
    assert_eq!(limit_of(try_vector(&bomb, small).err()), ("maxUnpackedBytes".to_owned(), Some(1_000_000)));
}

/// `count` groups inside one another around a box.
fn nested(count: usize) -> Value {
    (0..count).fold(boxed(0.0, 0.0, 10.0, 10.0, &[red()]), |inner, _| group(&[inner]))
}

/// A document of one layer holding `count` empty groups.
fn many_nodes(count: usize) -> Vec<u8> {
    let nodes = vec![r#"{"kind":{"type":"group","children":[]}}"#; count].join(",");
    // Written as text, to keep the memory small
    format!(
        r#"{{"format":"vectorcraft","document":{{"layers":[{{"kind":{{"type":"layer","children":[{nodes}]}}}}]}}}}"#
    )
    .into_bytes()
}

// Ported: packages/engine-ts/test/vector-hostile.test.ts "F-VEC-20 hostile input > [F-VEC-20] caps nesting depth and the number of objects"
#[test]
fn f_vec_20_caps_nesting_depth_and_the_number_of_objects() {
    // 80 nested groups pass the depth cap of 64; 200 100 empty groups pass the object cap of 200 000
    assert_eq!(refused(&of(&[nested(80)], json!({}))), "CorruptDocumentError");
    assert_eq!(refused(&many_nodes(200_100)), "CorruptDocumentError");
}

#[test]
fn f_vec_20_accepts_exactly_the_depth_and_object_caps_and_refuses_one_more() {
    // The layer is depth 0, so 63 groups put the box at depth 64
    assert!(try_vector(&of(&[nested(63)], json!({})), limits()).is_ok());
    assert_eq!(refused(&of(&[nested(64)], json!({}))), "CorruptDocumentError");
    // The layer counts as an object
    assert!(try_vector(&many_nodes(199_999), limits()).is_ok());
    assert_eq!(refused(&many_nodes(200_000)), "CorruptDocumentError");
}

/// A document of one path with `count` anchors.
fn many_anchors(count: usize) -> Vec<u8> {
    let anchors = vec![r#"{"p":[1,1]}"#; count].join(",");
    // Written as text, to keep the memory small
    format!(
        r#"{{"format":"vectorcraft","document":{{"layers":[{{"kind":{{"type":"layer","children":[{{"kind":{{"type":"path","path":{{"subpaths":[{{"anchors":[{anchors}],"closed":true}}]}}}}}}]}}}}]}}}}"#
    )
    .into_bytes()
}

// Ported: packages/engine-ts/test/vector-hostile.test.ts "F-VEC-20 hostile input > [F-VEC-20] caps the number of anchors in a document"
#[test]
fn f_vec_20_caps_the_number_of_anchors() {
    // Two million anchors is the cap: exactly that opens, one more is refused
    assert!(try_vector(&many_anchors(2_000_000), limits()).is_ok());
    assert_eq!(refused(&many_anchors(2_000_001)), "CorruptDocumentError");
}

// Ported: packages/engine-ts/test/vector-hostile.test.ts "F-VEC-20 hostile input > [F-VEC-20] caps blend steps and repeat instances and still draws"
#[test]
fn f_vec_20_caps_blend_steps_and_repeat_instances_and_still_draws() {
    // A thousand steps between ten keys and a 200 × 200 grid are cut to the caps, reported and drawn in seconds
    let keys: Vec<Value> =
        (0..10).map(|i| boxed(f64::from(i) * 18.0, 90.0, f64::from(i) * 18.0 + 10.0, 110.0, &[red()])).collect();
    let started = Instant::now();
    let blend = node(json!({ "type": "blend", "children": keys, "spec": { "spacing": { "steps": 1000 } } }), &[]);
    let grid = json!({ "type": "grid", "hSpacing": 0, "vSpacing": 0, "rows": 200, "cols": 200 });
    let source = [boxed(0.0, 0.0, 1.0, 1.0, &[red()])];
    let repeat = node(json!({ "type": "repeat", "kind": grid, "source": source }), &[]);
    // Both caps are met in one page
    let h = draw_all(&of(&[blend, repeat], json!({})), limits()).unwrap();
    assert_eq!(count_of(h.as_ref(), WarningCode::FeatureNotSupported), 2);
    assert!(started.elapsed() < Duration::from_secs(15), "{:?}", started.elapsed());
}

// Ported: packages/engine-ts/test/vector-hostile.test.ts "F-VEC-20 hostile input > [F-VEC-20] reads wrong-typed and out-of-range fields as their defaults"
#[test]
fn f_vec_20_reads_wrong_typed_and_out_of_range_fields_as_their_defaults() {
    // Strings for numbers, huge and negative numbers, unknown names, missing paint: opens, draws, never fails
    let anchors =
        json!([{ "p": [0, 0] }, { "p": ["x", 5] }, { "p": [100, 0] }, { "p": [1e308, 1e308] }, { "p": [100, 100] }]);
    let kind = json!({ "type": "path", "path": { "subpaths": [{ "anchors": anchors, "closed": "yes" }] }, "rule": 7 });
    let items = [
        json!({ "kind": "fill", "paint": { "type": "solid", "color": { "model": "cmyk", "c": 9, "m": -3, "y": "a", "k": 1e9 } }, "opacity": "half", "blend": "Bogus" }),
        json!({ "kind": "stroke", "paint": { "type": "gradient", "gradient": { "kind": "Linear", "stops": [] } }, "width": -5, "cap": "Flat", "dash": { "pattern": [-1, "a"] } }),
        json!({ "kind": "tassel" }),
    ];
    // The wrong types again on the node itself
    let odd = with(node(kind, &items), json!({ "opacity": 5, "blend": 3, "visible": "no", "effects": "none" }));
    let boards = json!([
        artboard(0.0, 0.0, 200.0, 200.0, "Artboard 1"),
        artboard(5.0, 5.0, 5.0, 50.0, "Artboard 1"),
        { "id": "x", "rect": { "x0": "a" } }
    ]);
    // A good box beside the odd node
    let data = of(&[odd, boxed(10.0, 10.0, 60.0, 60.0, &[red()])], json!({ "artboards": boards }));
    assert_eq!(draw_all(&data, limits()).unwrap().page_count(), 1);
}

/// Where a member of a JSON value sits.
#[derive(Clone)]
enum Step {
    Key(String),
    Index(usize),
}

/// Every member of every object and array, as a place that can be overwritten.
fn places(v: &Value, at: &[Step], out: &mut Vec<Vec<Step>>) {
    // Objects by key, arrays by index
    let members: Vec<(Step, &Value)> = match v {
        Value::Object(o) => o.iter().map(|(k, v)| (Step::Key(k.clone()), v)).collect(),
        Value::Array(a) => a.iter().enumerate().map(|(i, v)| (Step::Index(i), v)).collect(),
        _ => Vec::new(),
    };
    // Each member, then what it holds
    for (step, child) in members {
        let here = [at, &[step]].concat();
        out.push(here.clone());
        places(child, &here, out);
    }
}

/// Puts `new` (absent: removes a key, nulls an array element) at `path`, when the path still leads somewhere.
fn overwrite(doc: &mut Value, path: &[Step], new: Option<&Value>) {
    let Some((last, parents)) = path.split_last() else { return };
    // Walk to the parent
    let mut here = doc;
    for step in parents {
        // An earlier mutation may have removed the way
        let next = match step {
            Step::Key(k) => here.get_mut(k.as_str()),
            Step::Index(i) => here.get_mut(*i),
        };
        let Some(next) = next else { return };
        here = next;
    }
    // The last step is the member to change
    match (here, last) {
        (Value::Object(o), Step::Key(k)) => match new {
            Some(v) => drop(o.insert(k.clone(), v.clone())),
            None => drop(o.remove(k)),
        },
        (Value::Array(a), Step::Index(i)) if *i < a.len() => a[*i] = new.cloned().unwrap_or(Value::Null),
        _ => {}
    }
}

// Ported: packages/engine-ts/test/vector-hostile.test.ts "F-VEC-20 hostile input > [F-VEC-20] never throws for mutated documents (seeded fuzz): a typed error or a page that renders"
#[test]
fn f_vec_20_never_panics_for_mutated_documents() {
    // 150 mutations of a document with every feature: each outcome is a typed error or a drawn page
    // A gradient and a dashed stroke
    let stops = [(0.0, rgb(255, 0, 0), 1.0), (1.0, rgb(0, 0, 255), 1.0)];
    let dashed = with(stroke(solid(rgb(0, 0, 0)), 4.0), json!({ "dash": { "pattern": [4, 2], "offset": 1 } }));
    let appearance = json!({ "items": [red()], "effects": [effect("blur.gaussian", json!({ "radius": 4 }))] });
    let shape = with(
        path(circle(100.0, 100.0, 50.0), &[fill(gradient("Radial", &stops, 0.0)), dashed]),
        json!({ "opacity": 0.8, "appearance": appearance }),
    );
    // Live objects of each kind
    let keys = [boxed(0.0, 0.0, 10.0, 10.0, &[red()]), boxed(100.0, 0.0, 110.0, 10.0, &[red()])];
    let radial = json!({ "type": "radial", "instances": 3, "radius": 20, "center": [50, 50] });
    let warp = json!({ "type": "warp", "style": "wave", "bend": 50 });
    let nodes = [
        shape,
        node(json!({ "type": "blend", "children": keys, "spec": { "spacing": { "steps": 3 } } }), &[]),
        node(json!({ "type": "repeat", "kind": radial, "source": [boxed(0.0, 0.0, 5.0, 5.0, &[red()])] }), &[]),
        node(
            json!({ "type": "envelope", "content": [boxed(0.0, 0.0, 50.0, 20.0, &[red()])], "kind": warp, "fidelity": 50 }),
            &[],
        ),
        text(10.0, 150.0, "Fuzz text", 16.0),
    ];
    // A symbol in the table too
    let symbols = json!([{ "name": "s", "art": boxed(0.0, 0.0, 5.0, 5.0, &[red()]) }]);
    let base = doc(&[layer(&nodes)], json!({ "symbols": symbols }));
    // The generator `$SRC` seeds, so the choices are the same kind
    let mut seed: u64 = 12_345;
    let mut rnd = |n: usize| {
        seed = (seed * 1_664_525 + 1_013_904_223) & 0xffff_ffff;
        usize::try_from(seed).unwrap() % n
    };
    // Values of the wrong type or range
    let values: [Option<Value>; 12] = [
        None,
        Some(json!("x")),
        Some(json!(-1)),
        Some(json!(0)),
        Some(json!(1e308)),
        Some(json!([])),
        Some(json!({})),
        Some(json!([1, 2, 3])),
        Some(json!(true)),
        Some(json!({ "type": "path" })),
        Some(json!("NaN")),
        Some(json!(9_007_199_254_740_992_u64)),
    ];
    let (mut typed, mut drawn) = (0, 0);
    // Each round starts from the whole document
    for _ in 0..150 {
        let mut mutated = base.clone();
        let mut all = Vec::new();
        places(&mutated["document"], &[Step::Key("document".to_owned())], &mut all);
        // Three members replaced
        for _ in 0..3 {
            let place = all[rnd(all.len())].clone();
            overwrite(&mut mutated, &place, values[rnd(values.len())].as_ref());
        }
        // Runs, find and copy are walked too
        match draw_all(&bytes(&mutated), limits()) {
            Ok(h) => {
                h.text_runs(0);
                find(h.as_ref(), "a", false);
                h.text(None);
                drawn += 1;
            }
            Err(_) => typed += 1,
        }
    }
    assert_eq!(typed + drawn, 150);
    assert!(drawn > 50, "{drawn} drawn");
}

// Ported: packages/engine-ts/test/vector-hostile.test.ts "F-VEC-20 hostile input > [F-VEC-20] reads no linked files, opens no placed documents, runs no plug-in effects, and truncates pages to the limit"
#[test]
fn f_vec_20_follows_no_links_runs_no_plugins_and_truncates_pages() {
    // A linked image without data, a placed document and a plug-in effect are reported; extra pages are dropped
    let linked = json!({ "type": "image", "key": "k", "width": 10, "height": 10, "xf": [1, 0, 0, 1, 0, 0], "link": { "path": "/etc/passwd" } });
    let placed = node(json!({ "type": "placeddocument", "path": "/etc/hosts" }), &[]);
    let appearance = json!({ "items": [red()], "effects": [effect("plugin.exec", json!({ "cmd": "rm -rf /" }))] });
    let plugged = with(boxed(0.0, 0.0, 10.0, 10.0, &[red()]), json!({ "appearance": appearance }));
    // Five artboards against a limit of two
    let boards: Vec<Value> = (0..5)
        .map(|i| artboard(0.0, f64::from(i) * 300.0, 100.0, f64::from(i) * 300.0 + 100.0, &format!("B{i}")))
        .collect();
    let data = of(&[node(linked, &[]), placed, plugged], json!({ "artboards": boards }));
    let h = draw_all(&data, OpenLimits { max_pages: 2, ..limits() }).unwrap();
    assert_eq!(h.page_count(), 2);
    let mut codes: Vec<String> =
        h.warnings().iter().map(|w| serde_json::to_value(w.code).unwrap().as_str().unwrap().to_owned()).collect();
    codes.sort();
    assert_eq!(codes, ["effect-not-drawn", "feature-not-supported", "image-skipped", "pages-truncated"]);
}

/// A pattern whose tile is 35 by 20 and whose art is `art`.
fn pattern(name: &str, art: &[Value]) -> Value {
    json!({ "name": name, "tile": { "x1": 35, "y1": 20 }, "art": art })
}

/// A fill with the pattern of that name.
fn patterned(name: &str) -> Value {
    fill(json!({ "type": "pattern", "pattern": name }))
}

/// True when drawing the one artboard leaves something out for a limit.
fn capped(nodes: &[Value], patterns: &[Value]) -> bool {
    let data = of(nodes, json!({ "patterns": patterns }));
    let h = draw_all(&data, limits()).unwrap();
    warned(h.as_ref(), WarningCode::ObjectNotDrawn)
}

/// `count` boxes filled with the patterns in turn, each on a layer of its own.
fn isolated(count: usize, names: &[&str]) -> Vec<Value> {
    (0..count)
        .map(|i| {
            let tile = boxed(0.0, 0.0, 4.0, 4.0, &[patterned(names[i % names.len()])]);
            // An isolated group is drawn on its own layer
            with(group(&[tile]), json!({ "isolate": true }))
        })
        .collect()
}

#[test]
fn f_vec_20_bounds_a_pattern_that_holds_itself_through_a_blend() {
    // Each level of the pattern paints two blend steps with it again, every step on a layer of its own
    let line = |items: &[Value]| path(poly(&[(20.0, 202.0), (75.0, -8.0)], false), items);
    let looped = stroke(json!({ "type": "pattern", "pattern": "p0" }), 1.0);
    let grey = stroke(solid(json!({ "model": "gray", "k": 0.5 })), 1.0);
    let faded = with(line(std::slice::from_ref(&grey)), json!({ "opacity": 0.5 }));
    let keys = [line(&[looped, grey]), faded];
    // Twelve steps between the keys; the first six carry the pattern
    let spec = json!({ "spacing": { "steps": 12 } });
    let blend = node(json!({ "type": "blend", "children": keys, "spec": spec }), &[]);
    let start = Instant::now();
    let shape = boxed(10.0, 10.0, 100.0, 100.0, &[patterned("p0")]);
    assert!(capped(&[shape], &[pattern("p0", &[blend])]));
    // Without the bound this runs for many minutes
    assert!(start.elapsed() < Duration::from_secs(15));
}

/// Whether an artboard with these nodes and patterns goes over a limit before anything is drawn.
fn capped_unseen(nodes: &[Value], patterns: &[Value]) -> bool {
    let h = vector(&of(nodes, json!({ "patterns": patterns })));
    // Lowering alone raises the warning
    h.text_runs(0);
    warned(h.as_ref(), WarningCode::ObjectNotDrawn)
}

/// A pattern of one box whose cell has the largest size drawn.
fn wide_pattern(name: &str) -> Value {
    json!({ "name": name, "tile": { "x1": 3000, "y1": 3000 }, "art": [boxed(0.0, 0.0, 2.0, 2.0, &[red()])] })
}

#[test]
fn f_vec_15_keeps_the_hatch_of_many_translucent_shapes() {
    // Each shape is a layer of its own, so its small cell is drawn again; v1.0 draws them all
    let hatch = pattern("h", &[boxed(0.0, 0.0, 35.0, 20.0, &[red()])]);
    let h = vector(&of(&isolated(5000, &["h"]), json!({ "patterns": [hatch] })));
    assert_eq!(at(&render(h.as_ref(), 0, 1.0), 2, 2), RED);
    assert!(!warned(h.as_ref(), WarningCode::ObjectNotDrawn));
}

#[test]
fn f_vec_20_draws_16_billion_pattern_cell_pixels_and_no_more() {
    // 2048 x 2048 pixels each time
    let patterns = [wide_pattern("p")];
    assert!(!capped_unseen(&isolated(3814, &["p"]), &patterns));
    assert!(capped_unseen(&isolated(3815, &["p"]), &patterns));
}

#[test]
fn f_vec_20_draws_4_000_000_pattern_cell_objects_and_no_more() {
    let art: Vec<Value> = (0..2000).map(|_| boxed(0.0, 0.0, 0.5, 0.5, &[red()])).collect();
    let patterns = [pattern("p", &art)];
    // Each render counts its 2000 objects and one more: 3 999 999 in all, then over
    assert!(!capped_unseen(&isolated(1999, &["p"]), &patterns));
    assert!(capped_unseen(&isolated(2000, &["p"]), &patterns));
}

#[test]
fn f_vec_20_counts_every_use_once_a_layer_holds_more_than_8_patterns() {
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];
    let patterns: Vec<Value> = names.iter().map(|n| wide_pattern(n)).collect();
    // All on one layer: 8 cells stay cached, 9 push each other out
    // A layer is one list of ops, however many shapes are on it
    let uses = |kinds: usize| -> Vec<Value> {
        (0..4500).map(|i| boxed(0.0, 0.0, 4.0, 4.0, &[patterned(names[i % kinds])])).collect()
    };
    assert!(!capped_unseen(&uses(8), &patterns));
    assert!(capped_unseen(&uses(9), &patterns));
}

#[test]
fn f_vec_20_charges_long_names_each_time_they_are_read() {
    // 27 000 visits of one node that names something with 5 MB of text: an envelope's kind, then a symbol
    let long = "x".repeat(5_000_000);
    let envelope = node(
        json!({ "type": "envelope", "content": [boxed(0.0, 0.0, 9.0, 9.0, &[red()])], "kind": { "type": long } }),
        &[],
    );
    let instance = |name: &str| node(json!({ "type": "symbolinstance", "symbol": name }), &[]);
    for leaf in [envelope, instance(&long)] {
        let level = |name: &str, art: Value| json!({ "name": name, "art": art });
        // Three symbols of 30 instances each, then the node
        let fan = |name: &str, next: &str| level(name, group(&vec![instance(next); 30]));
        let symbols = [fan("a", "b"), fan("b", "c"), fan("c", "d"), level("d", leaf)];
        let data = of(&[instance("a")], json!({ "symbols": symbols }));
        let h = draw_all(&data, limits()).unwrap();
        assert!(warned(h.as_ref(), WarningCode::ObjectNotDrawn));
    }
}

#[test]
fn f_vec_20_a_cancelled_budget_gives_nothing() {
    let cancel = CancelToken::default();
    let mut budget = Budget { cancel: Some(cancel.clone()), ..Budget::default() };
    assert!(budget.geometry(1) && budget.visit(1) && budget.blend_work(1));
    // Every loop that asks for more stops
    cancel.cancel();
    assert!(!budget.geometry(1) && !budget.visit(1) && !budget.blend_work(1));
}

#[test]
fn f_vec_20_keeps_1000_artboards_and_sides_of_200_000() {
    // Only the artboard list differs between the cases
    let boards = |list: Vec<Value>| vector(&of(&[], json!({ "artboards": list })));
    let many = (0..1001).map(|i| artboard(0.0, 0.0, 10.0, 10.0, &format!("{i}"))).collect();
    assert_eq!(boards(many).page_count(), 1000);
    // A side over the limit leaves the artboard out
    let sides = vec![artboard(0.0, 0.0, 200_000.0, 10.0, "a"), artboard(0.0, 0.0, 200_001.0, 10.0, "b")];
    let h = boards(sides);
    assert_eq!(h.page_count(), 1);
    assert_eq!(h.page_size(0).unwrap().w, 200_000.0);
}

#[test]
fn f_vec_20_accepts_meshes_of_64_patches_a_side() {
    // A grid of red points, one more each way than the patches
    let drawn = |rows: usize, cols: usize| {
        let points: Vec<Value> = (0..(rows + 1) * (cols + 1))
            .map(|i| json!({ "p": [(i % (cols + 1)) as f64, (i / (cols + 1)) as f64], "color": rgb(255, 0, 0) }))
            .collect();
        let mesh = node(json!({ "type": "mesh", "rows": rows, "cols": cols, "points": points }), &[]);
        let h = open(&[mesh]);
        h.text_runs(0);
        h.warnings().is_empty()
    };
    // Over the side limit in either direction is noted
    assert!(drawn(64, 64));
    assert!(!drawn(65, 1));
    assert!(!drawn(1, 65));
}

#[test]
fn f_vec_20_refuses_a_version_after_4() {
    assert!(try_vector(&of(&[], json!({ "version": 4 })), limits()).is_ok());
    assert_eq!(refused(&of(&[], json!({ "version": 4.5 }))), "UnsupportedFormatError");
}

#[test]
fn f_vec_20_reads_20_000_images_and_no_more() {
    // One more entry than the cap, all the same picture
    let data = b64(&png(1, 1, |_, _| [255, 0, 0, 255]));
    let images: serde_json::Map<String, Value> =
        (0..20_001).map(|i| (format!("i{i}"), json!({ "data": data }))).collect();
    let skipped = |key: &str| {
        let image = node(json!({ "type": "image", "key": key, "width": 10, "height": 10 }), &[]);
        let h = vector(&of(&[image], json!({ "images": images })));
        h.text_runs(0);
        warned(h.as_ref(), WarningCode::ImageSkipped)
    };
    // The entry after the cap counts as missing
    assert!(!skipped("i19999"));
    assert!(skipped("i20000"));
}

#[test]
fn f_vec_20_draws_300_000_objects_and_no_more() {
    // 5000 copies of a box with 60 fills
    let fills: Vec<Value> = (0..60).map(|_| red()).collect();
    let grid = json!({ "type": "grid", "rows": 50, "cols": 100 });
    let source = [boxed(0.0, 0.0, 1.0, 1.0, &fills)];
    let all = node(json!({ "type": "repeat", "kind": grid, "source": source }), &[]);
    // Lowering alone raises the warning
    let capped = |nodes: &[Value]| {
        let h = open(nodes);
        h.text_runs(0);
        warned(h.as_ref(), WarningCode::ObjectNotDrawn)
    };
    assert!(!capped(std::slice::from_ref(&all)));
    assert!(capped(&[all, boxed(0.0, 0.0, 1.0, 1.0, &[red()])]));
}

/// True when lowering `count` instances of a symbol that holds `art` leaves something out.
fn capped_instances(art: &Value, count: usize) -> bool {
    let instance = node(json!({ "type": "symbolinstance", "symbol": "s" }), &[]);
    let data = of(&vec![instance; count], json!({ "symbols": [{ "name": "s", "art": art }] }));
    let h = vector(&data);
    // Lowering alone raises the warning
    h.text_runs(0);
    warned(h.as_ref(), WarningCode::ObjectNotDrawn)
}

#[test]
fn f_vec_20_draws_8_000_000_anchors_and_no_more() {
    // Each instance takes 99 999 anchors and one for the subpath
    let points: Vec<(f64, f64)> = (0..99_999).map(|i| (f64::from(i % 100), f64::from(i % 7))).collect();
    let art = path(poly(&points, false), &[red()]);
    assert!(!capped_instances(&art, 80));
    assert!(capped_instances(&art, 81));
}

#[test]
fn f_vec_20_counts_the_hidden_members_a_visit_passes_over() {
    // 10 000 hidden boxes are walked at every instance, so 201 instances pass 2 000 000 visits
    let hidden = with(boxed(0.0, 0.0, 1.0, 1.0, &[red()]), json!({ "visible": false }));
    let art = group(&vec![hidden; 10_000]);
    assert!(!capped_instances(&art, 199));
    assert!(capped_instances(&art, 201));
}
