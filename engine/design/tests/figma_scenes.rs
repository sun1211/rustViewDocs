//! One small `.fig` file per option of the format, against what v1.0 drew and reported
//! (`data/generate-figma-scenes.ts`).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::*;
use serde_json::{Value, json};
use vd_contracts::DesignHandle;
use vd_engine_base::image::{JpegScale, decode_image};
use vd_engine_vector::read::base64_decode;
use vd_test_support::images::{D5_LEVELS, compare_images};
use vd_test_support::oracle::differences;

fn bytes_of(v: &Value) -> Vec<u8> {
    base64_decode(v.as_str().unwrap(), 1 << 24).unwrap()
}

/// Everything a handle reports, screen by screen; the pictures are compared here.
fn answers(name: &str, h: &dyn DesignHandle, scene: &Value, out: &mut Vec<String>) -> Value {
    let (mut sizes, mut runs) = (Vec::new(), Vec::new());
    let expected = scene["pictures"].as_array().unwrap();
    for page in 0..h.page_count() {
        sizes.push(json!(h.page_size(page).unwrap()));
        let b = render(h, page, 1.0);
        // Every pixel, two levels apart being the same
        if let Some(png) = expected.get(page as usize) {
            let want = decode_image(&bytes_of(png), 1 << 24, JpegScale::Full).unwrap();
            let diff = compare_images(&want, &b, D5_LEVELS);
            if diff.percent() > 0.0 {
                out.push(format!("{name} page {page}: {}% of the pixels differ", diff.percent()));
            }
        }
        runs.push(json!(h.text_runs(page)));
    }
    // The warnings last: drawing a screen adds to them
    json!({ "sizes": sizes, "runs": runs, "warnings": h.warnings(), "outline": h.outline() })
}

/// What differs between one scene here and in v1.0.
fn compare(name: &str, scene: &Value) -> Vec<String> {
    let mut out = Vec::new();
    // The very bytes v1.0 was given
    let bytes = bytes_of(&scene["file"]);
    let got = match try_design(&bytes, limits()) {
        Ok(h) => answers(name, h.as_ref(), scene, &mut out),
        Err(e) => json!({ "error": e.class_name() }),
    };
    // Then everything the handle reports
    for key in ["error", "sizes", "warnings", "runs", "outline"] {
        let (want, got) = (&scene[key], &got[key]);
        out.extend(differences(want, got).iter().map(|d| format!("{name} {key}: {d}")));
    }
    out
}

// Written for P3-07: one scene per option of the Figma reader, set and left out: paints, strokes, outlines, effects,
// node settings, shapes, pages, text with and without a stored layout, instances and component properties
#[test]
fn f_fig_draws_every_figma_scene_as_v1() {
    let file: Value = serde_json::from_str(include_str!("data/figma-scenes.json")).unwrap();
    let scenes = file.as_object().unwrap();
    let wrong: Vec<String> = scenes.iter().flat_map(|(name, scene)| compare(name, scene)).collect();
    // All scenes at once, so one failure does not hide another
    assert!(wrong.is_empty(), "{} differences\n{}", wrong.len(), wrong.join("\n"));
    assert_eq!(scenes.len(), 312);
}
