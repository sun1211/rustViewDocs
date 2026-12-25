//! The cases of `$SRC` `raster.test.ts`, `picture-cache.test.ts`, the canvas and picture parts of
//! `jpeg-reduced.test.ts` and `perf-equivalence.test.ts`, and hostile input.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used)]

mod common;
#[path = "common/scenes.rs"]
mod scenes;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use vd_contracts::{Bitmap, CancelToken, PaperTheme};
use vd_engine_base::image::{JpegScale, Owner, PictureCache, Scope, decode_image, reduction_for, reduction_of};
use vd_engine_base::raster::canvas::{Canvas, ClipBox, MAX_CANVAS_PIXELS, Paint, Placement, Rgba, parse_color};
use vd_engine_base::raster::path::Polyline;
use vd_engine_base::scene::{BoxPt, FontSpec, ImageCache, RenderError, RenderOptions, Scene, rasterise_scene};

fn render(value: &Value, options: &RenderOptions) -> Bitmap {
    let scene = scenes::scene(value, &|_| Arc::from([]));
    rasterise_scene(&scene, options, &scenes::fonts(), &ImageCache::default()).unwrap()
}

fn pixel(b: &Bitmap, x: usize, y: usize) -> [u8; 4] {
    let at = (y * b.width as usize + x) * 4;
    b.rgba[at..at + 4].try_into().unwrap()
}

fn white(width: usize, height: usize) -> Canvas {
    Canvas::new(width, height, Some(Rgba { r: 255.0, g: 255.0, b: 255.0, a: 1.0 }))
}

/// A canvas seen as a picture, to read pixels.
fn bitmap(c: Canvas) -> Bitmap {
    Bitmap { width: c.width as u32, height: c.height as u32, rgba: c.rgba.into() }
}

/// An opaque grey picture from the generator of `$SRC`, the same on every run.
fn noise(side: u32) -> Bitmap {
    let mut seed: u64 = 12345;
    let grey = |_| {
        // The multiplication is done in doubles there, then masked: the low bits round away
        let next = js_to_i32(seed as f64 * 1_103_515_245.0 + 12345.0) & 0x7fff_ffff;
        seed = u64::try_from(next).unwrap();
        let v = u8::try_from((seed >> 8) & 255).unwrap();
        [v, v, v, 255]
    };
    // Every pixel an independent grey level
    let rgba: Vec<u8> = (0..side * side).flat_map(grey).collect();
    Bitmap { width: side, height: side, rgba: rgba.into() }
}

fn js_to_i32(x: f64) -> i32 {
    vd_engine_base::js::to_i32(x)
}

#[test]
fn raster_fills_shapes_and_paints_gradients() {
    // A red square and a gradient-filled circle
    let scene = json!({ "width": 100, "height": 100, "background": "#ffffff", "items": [
        { "type": "rect", "x": 10, "y": 10, "w": 30, "h": 30, "fill": "#ff0000" },
        { "type": "path", "d": "M60 10 A20 20 0 1 0 60.1 10 Z",
          "fill": { "angle": 0, "stops": [{ "pos": 0, "color": "#000000" }, { "pos": 1, "color": "#ffffff" }] } },
    ] });
    let b = render(&scene, &RenderOptions::at(1.0));
    // Red inside the rectangle, white outside, and the gradient runs from dark to light
    assert_eq!(pixel(&b, 25, 25), [255, 0, 0, 255]);
    assert_eq!(pixel(&b, 5, 5), [255, 255, 255, 255]);
    assert!(pixel(&b, 45, 30)[0] < pixel(&b, 75, 30)[0]);
}

#[test]
fn raster_draws_text_and_measures_like_the_font() {
    let fonts = scenes::fonts();
    // Carlito stands in for Calibri
    let spec = |bold| FontSpec { family: "Calibri".into(), size: 20.0, bold, italic: false };
    let width = fonts.measure("Hello", &spec(false));
    assert!(width > 30.0 && width < 60.0);
    assert!(fonts.measure("Hello", &spec(true)) > width);
    // Dark pixels appear where the word is drawn
    let scene = json!({ "width": 80, "height": 30, "items": [{ "type": "text", "x": 2, "y": 22, "text": "Hello",
        "font": { "family": "Arial", "size": 20, "bold": false, "italic": false }, "color": "#000000", "width": 0 }] });
    let b = render(&scene, &RenderOptions::at(1.0));
    assert!(b.rgba.chunks(4).filter(|p| p[0] < 128).count() > 40);
    assert_eq!(fonts.missing(["Calibri", "Carlito"]), ["Calibri"]);
}

#[test]
fn raster_a_tile_equals_the_crop_of_the_full_page() {
    let scene = json!({ "width": 50, "height": 50, "background": "#ffffff",
        "items": [{ "type": "rect", "x": 5, "y": 5, "w": 40, "h": 40, "fill": "#0000ff" }] });
    let full = render(&scene, &RenderOptions::at(2.0));
    // The same page at the same scale, cut
    let area = BoxPt { x: 0.0, y: 0.0, w: 25.0, h: 25.0 };
    let tile = render(&scene, &RenderOptions { area: Some(area), ..RenderOptions::at(2.0) });
    assert_eq!((tile.width, tile.height), (50, 50));
    // Row by row: the top-left quarter of the full render
    for y in 0..50 {
        assert_eq!(tile.rgba[y * 200..(y + 1) * 200], full.rgba[y * 400..y * 400 + 200], "row {y}");
    }
}

#[test]
fn raster_dark_paper_maps_colours() {
    // Black becomes light, the white page dark
    let scene = json!({ "width": 10, "height": 10, "items": [{ "type": "rect", "x": 0, "y": 0, "w": 5, "h": 10, "fill": "#000000" }] });
    let b = render(&scene, &RenderOptions { paper: PaperTheme::Dark, ..RenderOptions::at(1.0) });
    assert!(pixel(&b, 8, 5)[0] < 60);
    assert!(pixel(&b, 2, 5)[0] > 200);
}

#[test]
fn raster_a_large_reduction_averages_every_source_pixel() {
    // 1,000 × 1,000 noise into 100 × 100: a hundred source pixels per output pixel
    let mut c = white(100, 100);
    c.draw_image(&noise(1000), Placement::new(0.0, 0.0, 100.0, 100.0), None);
    let values: Vec<f64> = c.rgba.chunks(4).map(|p| f64::from(p[0])).collect();
    let mean = values.iter().sum::<f64>() / 10_000.0;
    let deviation = (values.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / 10_000.0).sqrt();
    // The brightness is kept and the speckle is small
    assert!((mean - 127.5).abs() < 4.0, "{mean}");
    assert!(deviation < 12.0, "{deviation}");
}

#[test]
fn raster_reduction_is_per_axis_and_keeps_colours() {
    // A tall strip, black on the left and white on the right, reduced along its long side only
    let strip: Vec<u8> =
        (0..400).flat_map(|_| (0..40).flat_map(|x| if x < 20 { [0, 0, 0, 255] } else { [255; 4] })).collect();
    let mut a = white(40, 40);
    a.draw_image(&Bitmap { width: 40, height: 400, rgba: strip.into() }, Placement::new(0.0, 0.0, 40.0, 40.0), None);
    let a = bitmap(a);
    assert!(pixel(&a, 5, 20)[0] < 5 && pixel(&a, 35, 20)[0] > 250);
    // Every other pixel transparent: red over white stays pure red at half strength, with no dark fringe
    let red: Vec<u8> = (0..6400).flat_map(|i| [255, 0, 0, if i % 2 == 0 { 255 } else { 0 }]).collect();
    let mut b = white(20, 20);
    b.draw_image(&Bitmap { width: 80, height: 80, rgba: red.into() }, Placement::new(0.0, 0.0, 20.0, 20.0), None);
    let p = pixel(&bitmap(b), 10, 10);
    assert!(p[0] > 250 && p[1].abs_diff(128) < 6, "{p:?}");
    // At its own size nothing is reduced
    let mut small = vec![255u8; 400];
    small[220..223].fill(0);
    let mut c = white(10, 10);
    c.draw_image(&Bitmap { width: 10, height: 10, rgba: small.into() }, Placement::new(0.0, 0.0, 10.0, 10.0), None);
    assert!(pixel(&bitmap(c), 5, 5)[0] < 5);
}

/// Items on a 20 × 20 white page at scale 1.
fn page(items: &Value) -> Bitmap {
    render(&json!({ "width": 20, "height": 20, "items": items }), &RenderOptions::at(1.0))
}

#[test]
fn raster_a_plain_box_fills_whole_pixels_without_seams() {
    let b = page(&json!([{ "type": "rect", "x": 2.3, "y": 2.3, "w": 10.4, "h": 5.4, "fill": "#000000" }]));
    // Edges rounded to whole pixels: fully black inside, fully white outside
    for (x, y) in [(2, 2), (12, 7), (7, 5)] {
        assert_eq!(pixel(&b, x, y)[0], 0, "inside {x},{y}");
    }
    for (x, y) in [(1, 5), (13, 5), (7, 1), (7, 8)] {
        assert_eq!(pixel(&b, x, y)[0], 255, "outside {x},{y}");
    }
    // Two cells meeting at a fractional x leave no light column
    let seam = page(&json!([{ "type": "rect", "x": 0, "y": 0, "w": 6.5, "h": 10, "fill": "#000000" },
        { "type": "rect", "x": 6.5, "y": 0, "w": 6.5, "h": 10, "fill": "#000000" }]));
    assert!((0..13).all(|x| pixel(&seam, x, 4)[0] == 0));
}

#[test]
fn raster_thin_rules_are_crisp_and_slanted_content_is_not_snapped() {
    let line = |x1: f64, y1: f64, x2: f64, y2: f64| {
        page(&json!([{ "type": "line", "x1": x1, "y1": y1, "x2": x2, "y2": y2, "width": 1, "color": "#000000" }]))
    };
    let across = line(0.0, 5.3, 20.0, 5.3);
    assert_eq!([4, 5, 6].map(|y| pixel(&across, 10, y)[0]), [255, 0, 255]);
    let down = line(7.4, 0.0, 7.4, 20.0);
    assert_eq!([6, 7, 8].map(|x| pixel(&down, x, 10)[0]), [255, 0, 255]);
    // A rounded box keeps its anti-aliased outline
    let round =
        page(&json!([{ "type": "rect", "x": 2.5, "y": 2.5, "w": 10, "h": 10, "radius": 3, "fill": "#000000" }]));
    let edge = pixel(&round, 2, 8)[0];
    assert!(edge > 60 && edge < 200, "{edge}");
    // So does a diagonal line
    let diagonal = line(0.0, 0.0, 20.0, 10.0);
    assert!(diagonal.rgba.chunks(4).filter(|p| p[0] > 30 && p[0] < 225).count() > 5);
}

// v1.0: [F-PERF-03]
#[test]
fn raster_a_background_equals_compositing_the_colour_on_every_pixel() {
    let colours = ["#ffffff", "#2b2b2b", "#f4ecd8", "#336699cc", "#33669980", "#00000000", "#ff000001"];
    // Opaque, translucent and transparent, at awkward sizes
    for css in colours {
        for (w, h) in [(1, 1), (7, 3), (64, 48), (101, 77)] {
            let colour = parse_color(css, 1.0);
            let mut each = Canvas::new(w, h, None);
            each.fill_rect(0.0, 0.0, w as f64, h as f64, &move |_, _| colour);
            assert_eq!(Canvas::new(w, h, Some(colour)).rgba, each.rgba, "{css} {w}x{h}");
        }
    }
    // Drawing over the background still blends
    let mut c = Canvas::new(10, 10, Some(parse_color("#ffffff", 1.0)));
    c.fill_rect(2.0, 2.0, 6.0, 6.0, &|_, _| parse_color("#ff0000", 1.0));
    let b = bitmap(c);
    assert_eq!((pixel(&b, 3, 3), pixel(&b, 0, 0)), ([255, 0, 0, 255], [255; 4]));
}

// v1.0: [F-PERF-08]
#[test]
fn raster_a_non_finite_crop_paints_nothing() {
    let picture = noise(8);
    // NaN or infinity in the crop
    for crop in [[f64::NAN, 0.0, 0.0, 0.0], [0.0, f64::INFINITY, 0.0, 0.0]] {
        let mut c = white(8, 8);
        c.draw_image(&picture, Placement { crop, ..Placement::new(0.0, 0.0, 8.0, 8.0) }, None);
        assert!(c.rgba.iter().all(|&v| v == 255), "{crop:?}");
    }
}

/// A picture of `n` bytes of pixels.
fn sized(n: u32) -> Bitmap {
    Bitmap { width: n / 4, height: 1, rgba: vec![0; n as usize].into() }
}

fn owner() -> Owner {
    Arc::from([0u8; 1])
}

#[test]
fn picture_cache_never_holds_more_than_its_budget() {
    let mut cache = PictureCache::new(1000);
    // A seeded sequence, the same on every run
    let owners: Vec<Owner> = (0..40).map(|_| owner()).collect();
    let mut seed: u32 = 12345;
    let mut next = move || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345) & 0x7fff_ffff;
        seed >> 8
    };
    // Sizes up to above the whole budget, from many owners
    for _ in 0..2000 {
        let who = &owners[next() as usize % owners.len()];
        let tag = format!("t{}", next() % 3);
        let size = 4 * (1 + next() % 400);
        cache.keep(who, &tag, None, || Some(sized(size)));
        assert!(cache.bytes() <= 1000);
    }
    // The count is the sum of the entries, not a drifting counter
    assert!(cache.bytes() > 0 && !cache.is_empty());
    cache.clear();
    assert_eq!((cache.bytes(), cache.len()), (0, 0));
}

#[test]
fn picture_cache_evicts_the_least_recently_used() {
    let mut cache = PictureCache::new(300);
    let owners: [Owner; 4] = [owner(), owner(), owner(), owner()];
    let mut made = Vec::new();
    // Records which keeps had to make the picture
    let mut keep = |i: usize, name: &'static str| {
        cache.keep(&owners[i], "x", None, || {
            made.push(name);
            Some(sized(100))
        });
    };
    // Using `a` again makes `b` the oldest, so `d` pushes `b` out
    for (i, name) in [(0, "a"), (1, "b"), (2, "c"), (0, "a2"), (3, "d"), (0, "a3"), (2, "c2"), (3, "d2"), (1, "b2")] {
        keep(i, name);
    }
    assert_eq!(made, ["a", "b", "c", "d", "b2"]);
}

#[test]
fn picture_cache_skips_the_oversize_and_remembers_a_failure() {
    let mut cache = PictureCache::new(100);
    let (big, bad) = (owner(), owner());
    let mut made = 0;
    // Above the budget: handed back every time, held never
    // Twice, so a kept copy would show
    for _ in 0..2 {
        let picture = cache.keep(&big, "x", None, || {
            made += 1;
            Some(sized(400))
        });
        assert_eq!(picture.unwrap().rgba.len(), 400);
    }
    assert_eq!((made, cache.bytes()), (2, 0));
    // A make that gives nothing is not run again for that owner and tag, another tag is
    // Undecodable pictures
    let mut tried = 0;
    for _ in 0..2 {
        assert!(
            cache
                .keep(&bad, "decode", None, || {
                    tried += 1;
                    None
                })
                .is_none()
        );
    }
    assert!(
        cache
            .keep(&bad, "other", None, || {
                tried += 1;
                Some(sized(8))
            })
            .is_some()
    );
    assert_eq!(tried, 2);
}

#[test]
fn picture_cache_release_gives_back_one_document_only() {
    let mut cache = PictureCache::new(1000);
    let (mut a, mut b) = (Scope::default(), Scope::default());
    let (first, second, broken) = (owner(), owner(), owner());
    cache.keep(&first, "decode", Some(&mut a), || Some(sized(100)));
    cache.keep(&second, "decode", Some(&mut b), || Some(sized(200)));
    cache.keep(&broken, "decode", Some(&mut a), || None);
    // One scope is released
    cache.forget(&mut a);
    // The other document's picture stays, and the failed one lets go of its bytes
    assert_eq!((cache.bytes(), cache.len()), (200, 1));
    assert_eq!(Arc::strong_count(&broken), 1);
    cache.forget(&mut a);
    assert_eq!(cache.bytes(), 200);
}

/// An image cache over the given budget whose decoder records the reductions asked for.
fn counting(budget: u64) -> (ImageCache, Arc<Mutex<Vec<usize>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    // The decoder is shared with the caller through the log
    let log = Arc::clone(&asked);
    let decode = move |bytes: &[u8], scale: JpegScale| {
        log.lock().unwrap().push(scale.denominator());
        decode_image(bytes, u64::MAX, scale)
    };
    // A cache of its own with the budget
    let pictures = Arc::new(Mutex::new(PictureCache::new(budget)));
    (ImageCache::with_decoder(pictures, true, Box::new(decode)), asked)
}

/// The test picture: 77 × 53 baseline JPEG.
fn jpeg() -> Owner {
    std::fs::read(common::data("scene-picture.jpg")).unwrap().into()
}

#[test]
fn picture_reduction_follows_the_size_on_screen() {
    // Source pixels per device pixel against the divisor, from `$SRC`
    let table = [
        (1.0, 1),
        (1.99, 1),
        (2.0, 1),
        (4.0, 1),
        (6.0, 1),
        (7.99, 1),
        (8.0, 8),
        (8.99, 8),
        (9.0, 1),
        (10.0, 2),
        (11.0, 1),
        (12.0, 4),
        (13.0, 1),
        (14.0, 2),
        (16.0, 8),
        (17.0, 1),
        (24.0, 8),
        (50.0, 2),
    ];
    for (per_pixel, denominator) in table {
        assert_eq!(reduction_of(per_pixel, per_pixel).denominator(), denominator, "{per_pixel}");
    }
    // Both axes must allow it
    for ((x, y), denominator) in [((8.0, 3.0), 1), ((8.0, 16.0), 8), ((12.0, 20.0), 4), ((4.0, 16.0), 1)] {
        assert_eq!(reduction_of(x, y).denominator(), denominator, "{x} {y}");
    }
    let b = jpeg();
    let of = |w: f64, h: f64, crop| reduction_for(&b, w, h, crop).denominator();
    // 77 × 53 into an eighth, a tenth and a page-sized axis
    assert_eq!(of(77.0 / 8.0, 53.0 / 8.0, [0.0; 4]), 8);
    assert_eq!(of(7.7, 5.3, [0.0; 4]), 2);
    assert_eq!(of(7.7, 53.0, [0.0; 4]), 1);
    assert_eq!(of(77.0, 53.0, [0.0; 4]), 1);
    // A crop counts only what shows
    assert_eq!(of(77.0 / 20.0, 53.0 / 20.0, [0.0; 4]), 4);
    assert_eq!(of(77.0 / 20.0, 53.0 / 20.0, [0.25, 0.0, 0.25, 0.0]), 2);
    // No size to draw at, and what is not a JPEG
    assert_eq!((of(0.0, 10.0, [0.0; 4]), of(10.0, -1.0, [0.0; 4])), (1, 1));
    assert_eq!(reduction_for(&[0xff, 0xd8, 0xff], 10.0, 10.0, [0.0; 4]).denominator(), 1);
}

#[test]
fn picture_copies_are_kept_per_reduction() {
    let (cache, asked) = counting(1 << 20);
    let first = jpeg();
    let half = cache.get(&first, JpegScale::Half).unwrap();
    let again = cache.get(&first, JpegScale::Half).unwrap();
    let full = cache.get(&first, JpegScale::Full).unwrap();
    // Reduced first: decoded once per size, and hit again
    assert_eq!(*asked.lock().unwrap(), [2, 1]);
    assert_eq!((half.width, full.width), (39, 77));
    assert!(Arc::ptr_eq(&half.rgba, &again.rgba));
    // Full first: every later size is the full picture
    asked.lock().unwrap().clear();
    let second = jpeg();
    let whole = cache.get(&second, JpegScale::Full).unwrap();
    for scale in [JpegScale::Eighth, JpegScale::Half] {
        assert!(Arc::ptr_eq(&cache.get(&second, scale).unwrap().rgba, &whole.rgba));
    }
    assert_eq!(*asked.lock().unwrap(), [1]);
}

#[test]
fn picture_reduced_decoding_can_be_turned_off() {
    // The same picture and size, with and without
    let pictures = Arc::new(Mutex::new(PictureCache::new(1)));
    let off = ImageCache::new(pictures, false);
    assert_eq!(off.reduction_for(&jpeg(), 7.0, 5.0, [0.0; 4]), JpegScale::Full);
    assert_eq!(ImageCache::default().reduction_for(&jpeg(), 77.0 / 8.0, 53.0 / 8.0, [0.0; 4]), JpegScale::Eighth);
}

#[test]
fn picture_evicted_is_decoded_again_to_equal_pixels() {
    // A budget for one decoded 77 × 53 picture (16,324 bytes)
    let (cache, asked) = counting(20_000);
    let (one, two) = (jpeg(), jpeg());
    let first = cache.get(&one, JpegScale::Full).unwrap();
    cache.get(&two, JpegScale::Full).unwrap();
    assert_eq!(asked.lock().unwrap().len(), 2);
    let again = cache.get(&one, JpegScale::Full).unwrap();
    assert_eq!(asked.lock().unwrap().len(), 3);
    assert!(!Arc::ptr_eq(&first.rgba, &again.rgba));
    assert_eq!(first.rgba, again.rgba);
    // Closing the document gives the pictures back; they are made again when needed
    cache.release();
    cache.get(&one, JpegScale::Full).unwrap();
    assert_eq!(asked.lock().unwrap().len(), 4);
}

fn empty(width: f64, height: f64) -> Scene {
    Scene { width, height, background: None, items: Vec::new() }
}

#[test]
fn scene_a_bitmap_over_the_limit_is_refused() {
    let fonts = scenes::fonts();
    let images = ImageCache::default();
    // One pixel over, absurd, NaN and infinite
    let side = (MAX_CANVAS_PIXELS as f64).sqrt();
    for (w, h) in [(side + 1.0, side), (1e12, 1e12), (f64::NAN, 10.0), (f64::INFINITY, 1.0)] {
        let got = rasterise_scene(&empty(w, h), &RenderOptions::at(1.0), &fonts, &images);
        assert_eq!(got.err(), Some(RenderError::TooLarge), "{w} {h}");
    }
    // A scene without a size still gives a pixel
    let b = rasterise_scene(&empty(0.0, -5.0), &RenderOptions::at(1.0), &fonts, &images).unwrap();
    assert_eq!((b.width, b.height), (1, 1));
}

#[test]
fn scene_a_cancelled_render_stops() {
    // The token is looked at every 200 items
    let rect = json!({ "type": "rect", "x": 0, "y": 0, "w": 1, "h": 1, "fill": "#000000" });
    let value = json!({ "width": 4, "height": 4, "items": vec![rect; 200] });
    let scene = scenes::scene(&value, &|_| Arc::from([]));
    // Cancelled before it starts
    let cancel = CancelToken::default();
    cancel.cancel();
    let options = RenderOptions { cancel: Some(&cancel), ..RenderOptions::at(1.0) };
    let got = rasterise_scene(&scene, &options, &scenes::fonts(), &ImageCache::default());
    assert_eq!(got.err(), Some(RenderError::Cancelled));
}

#[test]
fn scene_hostile_sizes_finish_in_time() {
    // Huge blur, glow and soft edge radii, a huge dashed line and endless wavy underline; v1.0 hangs on the first and the dash
    let value = json!({ "width": 60, "height": 40, "items": [
        { "type": "rect", "x": 5, "y": 5, "w": 20, "h": 10, "fill": "#000000", "shadow": { "dx": 1, "dy": 1, "blur": 1e12, "color": "#000000" } },
        { "type": "rect", "x": 5, "y": 5, "w": 20, "h": 10, "fill": "#000000", "glow": { "radius": 1e12, "color": "#ff0000" },
          "softEdge": 1e12, "reflection": { "blur": 1e12, "startA": 1, "endA": 0, "endPos": 1, "dist": 1e12, "scale": 1e12 } },
        { "type": "line", "x1": -1e12, "y1": 3, "x2": 1e12, "y2": 3, "width": 1, "color": "#000000", "dash": true },
        { "type": "text", "x": 1, "y": 20, "text": "a", "font": { "family": "Arial", "size": 10, "bold": false, "italic": false },
          "color": "#000000", "width": 1e12, "underline": true, "underlineStyle": "wavy", "stretch": 1e9 },
        { "type": "path", "d": "M0 0 A1e300 1e300 0 1 1 5 5 C 9e307 9e307 -9e307 -9e307 1 1", "stroke": "#000000" },
    ] });
    // On a thread, so a hang fails instead of stalling the run
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || done.send(render(&value, &RenderOptions::at(1.0)).rgba.len()));
    assert_eq!(wait.recv_timeout(Duration::from_secs(20)), Ok(60 * 40 * 4));
}

#[test]
fn raster_a_box_inside_an_effect_layer_is_snapped_too() {
    // Invisible shadow and glow: the box is drawn into a layer without its shadow, so it fills whole pixels there
    let b = page(&json!([{ "type": "rect", "x": 2.3, "y": 2.0, "w": 10.4, "h": 6.0, "fill": "#000000",
        "shadow": { "dx": 0, "dy": 0, "blur": 0, "color": "#00000000" }, "glow": { "radius": 1, "color": "#00000000" } }]));
    assert_eq!([1, 2, 12, 13].map(|x| pixel(&b, x, 4)[0]), [255, 0, 0, 255]);
}

#[test]
fn picture_reduced_copies_do_not_stand_in_for_each_other() {
    // One picture reduced by two factor pairs through the cache draws as it does without one
    let cache = ImageCache::default();
    let picture = noise(64);
    let owner: Owner = Arc::clone(&picture.rgba);
    // Kept copies are told apart by their factors, so the same size drawn twice and a different one in between agree
    for (w, h) in [(16.0, 16.0), (16.0, 32.0), (32.0, 16.0), (16.0, 16.0)] {
        let to = Placement::new(0.0, 0.0, w, h);
        let (mut kept, mut fresh) = (white(32, 32), white(32, 32));
        kept.draw_image(&picture, to, Some(&cache.copies(&owner, "64x64".to_owned())));
        fresh.draw_image(&picture, to, None);
        assert_eq!(kept.rgba, fresh.rgba, "{w}x{h}");
    }
}

#[test]
fn raster_a_plain_fill_gives_the_bytes_of_the_general_one() {
    // One colour, colours that change with each pixel, translucent ones, and values no byte can hold
    let one = |_: f64, _: f64| Rgba { r: 12.5, g: 99.4, b: 200.6, a: 1.0 };
    let changing = |x: f64, y: f64| Rgba { r: x * 7.0, g: y * 9.0, b: 255.0 - x, a: 1.0 };
    let every_third =
        |x: f64, _: f64| Rgba { r: 200.0, g: 10.0, b: 30.0, a: if (x as u32).is_multiple_of(3) { 0.4 } else { 1.0 } };
    let odd = |x: f64, _: f64| Rgba { r: if x < 9.0 { f64::NAN } else { 300.0 }, g: -20.0, b: 1.0, a: 1.0 };
    let paints: [&Paint; 4] = [&one, &changing, &every_third, &odd];
    let triangle = [Polyline { pts: vec![1.0, 1.0, 18.3, 4.2, 6.7, 19.0], closed: true }];
    for (index, paint) in paints.iter().enumerate() {
        // A clip as large as the canvas changes nothing but the way there
        let [plain, general] = [None, Some(ClipBox { x0: 0.0, y0: 0.0, x1: 20.0, y1: 20.0 })].map(|clip_box| {
            let mut canvas = Canvas::new(20, 20, Some(Rgba { r: 255.0, g: 255.0, b: 255.0, a: 1.0 }));
            canvas.clip_box = clip_box;
            // Whole pixels inside, parts of a pixel at the edges
            canvas.fill_rect(2.5, 3.0, 15.0, 12.25, *paint);
            canvas.fill_polylines(&triangle, *paint, false);
            canvas.rgba
        });
        assert_eq!(plain, general, "paint {index}");
    }
}
