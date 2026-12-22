//! Card P0-04: the three chosen scenes against the oracle with the D5 bar (ARCHITECTURE §17.3), at scales 1 and 2.
//! `text` covers fonts and text decorations, `path` curves, gradient and stroke, `shadow` the blur.

use spike_c::{SceneError, font::FontDb, math::Source, render};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

const SCENES: [&str; 3] = ["text", "path", "shadow"];
const SCALES: [u32; 2] = [1, 2];

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fonts() -> FontDb {
    FontDb::from_pack(&repo().join("packages/fonts")).expect("font pack")
}

fn scene(name: &str) -> serde_json::Value {
    let bytes = std::fs::read(repo().join(format!("fixtures/oracle/scenes/{name}.json"))).expect("scene");
    serde_json::from_slice(&bytes).expect("scene json")
}

fn oracle(name: &str, scale: u32) -> (usize, usize, Vec<u8>) {
    let file = File::open(repo().join(format!("fixtures/oracle/scenes/{name}@{scale}.png"))).expect("png");
    let mut reader = png::Decoder::new(BufReader::new(file)).read_info().expect("png header");
    let mut rgba = vec![0; reader.output_buffer_size().expect("png size")];
    let info = reader.next_frame(&mut rgba).expect("png data");
    assert_eq!((info.color_type, info.bit_depth), (png::ColorType::Rgba, png::BitDepth::Eight));
    (info.width as usize, info.height as usize, rgba)
}

/// Pixels with any channel more than 2 levels apart, and pixels that differ at all.
fn differing(a: &[u8], b: &[u8]) -> (usize, usize) {
    let (mut over, mut any) = (0, 0);
    for (p, q) in a.chunks(4).zip(b.chunks(4)) {
        over += usize::from(p.iter().zip(q).any(|(x, y)| x.abs_diff(*y) > 2));
        any += usize::from(p != q);
    }
    (over, any)
}

#[test]
fn three_scenes_meet_the_oracle_bar_at_both_scales() {
    let fonts = fonts();
    let mut failures = Vec::new();
    for name in SCENES {
        for scale in SCALES {
            let got = render(&scene(name), f64::from(scale), &fonts, Source::Libm).expect("drawn");
            let (w, h, want) = oracle(name, scale);
            assert_eq!((got.width, got.height), (w, h), "{name}@{scale} size");
            let (over, any) = differing(&got.rgba, &want);
            println!("{name}@{scale}: {w}x{h}, {over} pixels over 2 levels, {any} differ at all");
            // At most 0.1 % of the pixels
            if over * 1000 > w * h {
                failures.push(format!("{name}@{scale}: {over} of {}", w * h));
            }
        }
    }
    assert!(failures.is_empty(), "over the D5 bar: {failures:?}");
}

#[test]
fn std_and_libm_give_the_same_pixels() {
    let fonts = fonts();
    for name in SCENES {
        for scale in SCALES {
            let draw = |m| render(&scene(name), f64::from(scale), &fonts, m).expect("drawn").rgba;
            assert_eq!(differing(&draw(Source::Std), &draw(Source::Libm)), (0, 0), "{name}@{scale}");
        }
    }
}

#[test]
fn what_the_spike_does_not_draw_is_an_error() {
    let fonts = fonts();
    let draw = |json: &str| render(&serde_json::from_str(json).expect("json"), 1.0, &fonts, Source::Libm).err();
    let image = r#"{"width":10,"height":10,"items":[{"type":"image"}]}"#;
    assert!(matches!(draw(image), Some(SceneError::Unsupported(_))), "unknown item");
    let glow = r#"{"width":10,"height":10,"items":[{"type":"rect","glow":{}}]}"#;
    assert_eq!(draw(glow), Some(SceneError::Unsupported("glow".into())));
    let empty = r#"{}"#;
    assert_eq!(draw(empty), Some(SceneError::Invalid("width".into())));
}

#[test]
fn a_bitmap_over_the_pixel_limit_is_refused_before_allocating() {
    let fonts = fonts();
    let draw = |w: u32| {
        let json = serde_json::json!({ "width": w, "height": 4096, "items": [] });
        render(&json, 1.0, &fonts, Source::Libm).map(|b| b.width)
    };
    // 16 Mi pixels is the limit: 4096 × 4096 is drawn, one column more is not
    assert_eq!(draw(4096), Ok(4096));
    assert_eq!(draw(4097), Err(SceneError::Invalid("size".into())));
}
