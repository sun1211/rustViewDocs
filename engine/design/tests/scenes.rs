//! One small document per option of the format, against what v1.0 drew and reported (`data/generate-scenes.ts`).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::*;
use serde_json::{Value, json};
use vd_engine_base::image::{JpegScale, decode_image};
use vd_engine_vector::read::base64_decode;
use vd_test_support::images::{D5_LEVELS, compare_images};
use vd_test_support::oracle::differences;

fn bytes_of(v: &Value) -> Vec<u8> {
    base64_decode(v.as_str().unwrap(), 1 << 24).unwrap()
}

/// What differs between one scene here and in v1.0.
fn compare(name: &str, scene: &Value, picture: &[u8]) -> Vec<String> {
    // The document as a zip with the shared picture
    let h = design(&archive(&scene["doc"], &[("pic", picture)]));
    let b = render(h.as_ref(), 0, 1.0);
    let mut out = Vec::new();
    // Every pixel, two levels apart being the same
    let expected = decode_image(&bytes_of(&scene["png"]), 1 << 24, JpegScale::Full).unwrap();
    let diff = compare_images(&expected, &b, D5_LEVELS);
    if diff.percent() > 0.0 {
        out.push(format!("{name}: {}% of the pixels differ", diff.percent()));
    }
    // Then everything the handle reports
    let got = json!({
        "size": h.page_size(0).unwrap(),
        "warnings": h.warnings(),
        "runs": h.text_runs(0),
        "outline": h.outline(),
    });
    for key in ["size", "warnings", "runs", "outline"] {
        out.extend(differences(&scene[key], &got[key]).iter().map(|d| format!("{name} {key}: {d}")));
    }
    out
}

// Written for P3-06: one scene per option of the reader, the shapes, paints, strokes, effects, booleans and text
#[test]
fn f_fig_draws_every_scene_as_v1() {
    let file: Value = serde_json::from_str(include_str!("data/scenes.json")).unwrap();
    let picture = bytes_of(&file["images"]["pic"]);
    let scenes = file["scenes"].as_object().unwrap();
    let wrong: Vec<String> = scenes.iter().flat_map(|(name, scene)| compare(name, scene, &picture)).collect();
    // All scenes at once, so one failure does not hide another
    assert!(wrong.is_empty(), "{} differences\n{}", wrong.len(), wrong.join("\n"));
    assert_eq!(scenes.len(), 182);
}
