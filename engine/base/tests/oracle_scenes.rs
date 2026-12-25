//! The 13 scenes of the v1.0 export, random scenes and canvas operations against what `$SRC` drew.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used)]

mod common;
#[path = "common/scenes.rs"]
mod scenes;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use vd_contracts::Bitmap;
use vd_engine_base::crypto::sha256;
use vd_engine_base::raster::blur::{alpha_plane, blur_plane, blur_rgba, morph};
use vd_engine_base::raster::canvas::{BlendFn, Canvas, ClipBox, Placement, parse_color};
use vd_engine_base::raster::path::{Transform, flatten_path};
use vd_engine_base::scene::{ImageCache, RenderOptions, ShapeState, rasterise_scene};
use vd_test_support::images::{compare_images, read_png};
use vd_test_support::oracle::compared_picture;

fn short_hash(bytes: &[u8]) -> String {
    sha256(bytes).iter().take(12).map(|b| format!("{b:02x}")).collect()
}

#[test]
fn scene_oracle_exported_scenes_are_within_the_bar() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let oracle = root.join("fixtures/oracle/scenes");
    let images = root.join("engine/base/tests/data/scene-picture.jpg");
    let picture: Arc<[u8]> = std::fs::read(images).unwrap().into();
    let fonts = scenes::fonts();
    let names: Vec<String> = std::fs::read_dir(&oracle)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().to_str()?.strip_suffix(".json").map(str::to_owned))
        .collect();
    assert_eq!(names.len(), 13);
    let mut report = Vec::new();
    // Every scene at both exported scales
    for name in &names {
        let value: Value =
            serde_json::from_slice(&std::fs::read(oracle.join(format!("{name}.json"))).unwrap()).unwrap();
        // The export records the picture by its hash
        // The export records the picture by hash and length; `export.ts` used this file
        let scene = scenes::scene(&value, &|item| {
            assert_eq!(item["bytes"]["length"], picture.len());
            picture.clone()
        });
        // The one animated scene, as `export.ts` animates it
        let state = json!({ "visible": true, "opacity": 0.7, "dx": 8, "dy": -4, "sx": 1.1, "sy": 0.9, "rotate": 12,
            "mask": { "kind": "circle", "frac": 0.75 } });
        let animate = |_: u32| -> Option<ShapeState> { (name == "state").then(|| scenes::state(&state)) };
        for scale in [1, 2] {
            let options = RenderOptions { state: Some(&animate), ..RenderOptions::at(f64::from(scale)) };
            let got = rasterise_scene(&scene, &options, &fonts, &ImageCache::default()).unwrap();
            let want = read_png(&oracle.join(format!("{name}@{scale}.png"))).unwrap();
            let diff = compare_images(&got, &want, 2);
            compared_picture(&format!("scenes/{name}@{scale}"), diff.percent());
            if !diff.within_d5() {
                report.push(format!("{name}@{scale}: {diff}"));
            }
        }
    }
    assert!(report.is_empty(), "{report:?}");
}

/// Every recorded case: the committed sample, or the file named by `VD_RASTER_CASES`.
fn cases(kind: &str) -> Vec<Value> {
    // An empty variable is not used: unset means the sample
    let full = std::env::var("VD_RASTER_CASES").ok();
    let text = std::fs::read_to_string(full.map_or_else(|| common::data("raster.jsonl"), Into::into)).unwrap();
    let parsed = text.lines().map(|line| serde_json::from_str::<Value>(line).unwrap());
    parsed.filter(|case| case["kind"] == kind).collect()
}

#[test]
fn scene_random_scenes_match_v1_byte_for_byte() {
    let fonts = scenes::fonts();
    let recorded = &cases("pictures")[0]["pictures"];
    let names = recorded.as_object().unwrap().keys();
    let pictures: HashMap<&str, Arc<[u8]>> =
        names.map(|n| (n.as_str(), common::field_bytes(recorded, n).into())).collect();
    // The pictures are recorded once, the scenes name them
    let found = cases("scene");
    assert!(found.len() > 400);
    let mut differences = Vec::new();
    // Size and a hash of the pixels: any differing byte shows
    for (index, case) in found.iter().enumerate() {
        let scene = scenes::scene(&case["scene"], &|item| pictures[item["picture"].as_str().unwrap()].clone());
        // The same options as the generator passed
        let options = &case["options"];
        let state = |shape: u32| case["states"].get(shape as usize).map(scenes::state);
        let area = options.get("area").map(|a| {
            let n = |k: &str| a[k].as_f64().unwrap();
            vd_engine_base::scene::BoxPt { x: n("x"), y: n("y"), w: n("w"), h: n("h") }
        });
        let render = RenderOptions {
            area,
            paper: scenes::paper(options),
            state: Some(&state),
            ..RenderOptions::at(options["scale"].as_f64().unwrap())
        };
        // A fresh picture cache per case, as the generator had
        let got = rasterise_scene(&scene, &render, &fonts, &ImageCache::default()).unwrap();
        let got = json!([got.width, got.height, short_hash(&got.rgba)]);
        if got != case["want"] {
            differences.push(format!("case {index}: {got} want {} {}", case["want"], case["scene"]));
        }
    }
    let shown = &differences[..differences.len().min(5)];
    assert!(differences.is_empty(), "{} of {}: {shown:#?}", differences.len(), found.len());
}

#[test]
fn raster_canvas_operations_match_v1_byte_for_byte() {
    let identity = Transform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    let blends: [Option<BlendFn>; 3] = [None, Some(|b, s| b * s), Some(|b, s| b + s - b * s)];
    // The operations run in the order the generator ran them, on one canvas
    let found = cases("canvas");
    assert!(found.len() > 100);
    let mut differences = Vec::new();
    for (index, case) in found.iter().enumerate() {
        let n = |key: &str| case[key].as_f64().unwrap();
        let (w, h) = (n("w") as usize, n("h") as usize);
        let background = case["background"].as_str().map(|c| parse_color(c, 1.0));
        let mut c = Canvas::new(w, h, background);
        c.blend_fn = blends[n("blend") as usize];
        // The path as a coverage mask, optionally clipping what follows
        let even = case["even"] == true;
        let polys = flatten_path(case["path"].as_str().unwrap(), identity);
        let mask = c.coverage_mask(&polys, even);
        let mask_value = mask.as_ref().map(|m| json!([m.x0, m.y0, m.w, m.h, short_hash(&m.data)]));
        if case["useMask"] == true {
            c.clip_mask = mask;
        }
        // A shaded triangle, then a straight-alpha layer, then a translucent fill
        let list =
            |key: &str| -> Vec<f64> { case[key].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect() };
        let (p, q) = (list("corners"), list("colours"));
        let corners = [(p[0], p[1]), (p[2], p[3]), (p[4], p[5])];
        let colours = [[q[0], q[1], q[2]], [q[3], q[4], q[5]], [q[6], q[7], q[8]]];
        c.fill_triangle(corners, colours, n("opacity"));
        let at = list("at");
        c.draw_layer(&common::field_bytes(case, "layer"), at[0] as i64, at[1] as i64, 12, 9, n("opacity"));
        let fill = parse_color("#3366cc80", 1.0);
        c.fill_polylines(&polys, &move |_, _| fill, even);
        // The blurs and the growth or shrink of the alpha plane
        let mut plane = alpha_plane(&c.rgba, w, h);
        blur_plane(&mut plane, w, h, n("sigma"));
        let shaped = morph(plane, w, h, n("radius"));
        let floats: Vec<u8> = shaped.iter().flat_map(|v| v.to_le_bytes()).collect();
        // Pixels, the shaped plane and the blurred image
        let got = json!([short_hash(&c.rgba), short_hash(&floats), short_hash(&blur_rgba(&c.rgba, w, h, n("sigma")))]);
        if got != case["want"] || mask_value.unwrap_or(Value::Null) != case["mask"] {
            differences.push(format!("case {index}: {got} want {} {}", case["want"], case["path"]));
        }
    }
    let shown = &differences[..differences.len().min(5)];
    assert!(differences.is_empty(), "{} of {}: {shown:#?}", differences.len(), found.len());
}

// v1.0: [F-PERF-08]
#[test]
fn raster_draw_image_matches_v1_byte_for_byte() {
    let blends: [Option<BlendFn>; 3] = [None, Some(|b, s| b * s), Some(|b, s| b + s - b * s)];
    let found = cases("image");
    assert!(found.len() > 50);
    let mut differences = Vec::new();
    // Placement, crop, flips, opacity, clip box and blend function as recorded
    for (index, case) in found.iter().enumerate() {
        let n = |v: &Value| v.as_f64().unwrap();
        let background = case["background"].as_str().map(|c| parse_color(c, 1.0));
        let mut c = Canvas::new(n(&case["w"]) as usize, n(&case["h"]) as usize, background);
        c.blend_fn = blends[n(&case["blend"]) as usize];
        c.clip_box =
            case["clip"].as_array().map(|b| ClipBox { x0: n(&b[0]), y0: n(&b[1]), x1: n(&b[2]), y1: n(&b[3]) });
        // The picture drawn
        let (width, height) = (n(&case["pw"]) as u32, n(&case["ph"]) as u32);
        let picture = Bitmap { width, height, rgba: common::field_bytes(case, "pixels").into() };
        // No crop when the case has none
        let at = &case["at"];
        let to = Placement {
            crop: ["l", "t", "r", "b"].map(|k| case["crop"][k].as_f64().unwrap_or(0.0)),
            opacity: n(&case["opacity"]),
            flip_h: case["flipH"] == true,
            flip_v: case["flipV"] == true,
            ..Placement::new(n(&at[0]), n(&at[1]), n(&at[2]), n(&at[3]))
        };
        c.draw_image(&picture, to, None);
        // The whole canvas, pixel for pixel
        if short_hash(&c.rgba) != case["want"] {
            differences.push(format!("case {index}: {} {} {}", case["at"], case["crop"], case["clip"]));
        }
    }
    let shown = &differences[..differences.len().min(5)];
    assert!(differences.is_empty(), "{} of {}: {shown:#?}", differences.len(), found.len());
}
