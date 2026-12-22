//! `slides-effects.test.ts` [F-PERF-06]: what a transition draws once and when it lets go of it. v1.0 counted picture
//! lookups; here the held bitmaps are looked at, which is what that count stood for.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::sync::{Arc, Mutex};

use vd_contracts::{CancelToken, FontFile, FontStyle, ShowStartOptions, SlideShow};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::PictureCache;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_base::scene::{DEFAULT_PICTURE_BYTES, ImageCache};
use vd_formats::{LimitsProfile, limits_for};

use super::{Handle, SlidesDeps, build};

/// A corpus deck whose second slide enters with a split.
fn handle() -> Handle {
    // The deck and one face of the shipped pack
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let bytes = std::fs::read(root.join("fixtures/corpus/slides/a-1742f8e5.pptx")).unwrap();
    let face = std::fs::read(root.join("assets/fonts/files/Carlito-Regular.ttf")).unwrap();
    let mut fonts = FontDb::new();
    fonts.add(&[FontFile {
        id: "pack".into(),
        family: "Carlito".into(),
        style: FontStyle::Regular,
        bytes: face.into(),
    }]);
    // The same dependencies the engine hands over
    let limits = limits_for(LimitsProfile::Desktop);
    let deps = SlidesDeps {
        fonts: Arc::new(fonts),
        images: ImageCache::new(Arc::new(Mutex::new(PictureCache::new(DEFAULT_PICTURE_BYTES))), true),
        max_media_bytes: limits.max_media_bytes,
        max_search_results: limits.max_search_results,
        encrypted: false,
    };
    // The concrete handle, so its pair can be seen
    build(OpcPackage::open(bytes, limits).unwrap(), deps).unwrap().0
}

/// Where the two held bitmaps are, if a pair is held.
fn pair(h: &Handle) -> Option<(*const u8, *const u8)> {
    let held = h.pair.lock().unwrap();
    held.as_ref().map(|p| (p.from.rgba.as_ptr(), p.to.rgba.as_ptr()))
}

/// Starts the show and clicks until a slide arrives with a transition.
fn into_transition(h: &mut Handle) -> f64 {
    h.start(&ShowStartOptions::default()).unwrap();
    // Clicks on the first slide come before the move
    loop {
        let step = h.next().unwrap();
        // The first step that enters a later slide with a transition
        if let Some(t) = step.transition.filter(|_| step.slide > 0) {
            return t.duration_ms;
        }
    }
}

fn frame(h: &Handle, t: f64, scale: f64) -> vd_contracts::Bitmap {
    h.frame(t, scale, &CancelToken::default()).unwrap()
}

#[test]
fn slides_transition_draws_the_two_slides_once() {
    let mut h = handle();
    let duration = into_transition(&mut h);
    // Nothing is drawn before the first frame
    assert!(pair(&h).is_none());
    frame(&h, 0.0, 0.25);
    let first = pair(&h).unwrap();
    // Later frames mix the same two bitmaps
    for part in [0.25, 0.5, 0.75, 0.99] {
        frame(&h, part * duration, 0.25);
        assert_eq!(pair(&h).unwrap(), first);
    }
}

#[test]
fn slides_step_change_scale_and_end_of_transition_drop_the_cached_pair() {
    let mut h = handle();
    let duration = into_transition(&mut h);
    let first = frame(&h, 0.3 * duration, 0.25);
    // Another scale is another pair
    let small = frame(&h, 0.3 * duration, 0.125);
    assert!(small.width < first.width);
    assert_eq!(h.pair.lock().unwrap().as_ref().unwrap().scale, 0.125);
    // Going back and entering again rebuilds it, with the same pixels
    h.previous().unwrap();
    assert!(pair(&h).is_none());
    h.next().unwrap();
    assert!(frame(&h, 0.3 * duration, 0.25).rgba == first.rgba);
    // The settled frame is not a mix and lets the pair go
    assert_eq!(frame(&h, duration + 100.0, 0.25).width, first.width);
    assert!(pair(&h).is_none());
}
