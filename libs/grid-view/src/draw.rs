//! Chart and shape drawings as safe paint primitives (the checks of `$SRC` `draw/svg.ts`, without the SVG text).
//! The primitives come from untrusted documents, so a painter gets only finite numbers, plain hex colours, path
//! data of path characters and raster pictures. Path data stays text, as in the engine's scene.

use vd_contracts::{DrawCrop, DrawFont, DrawItem, DrawXform, Drawing, RectCss};
use vd_doc_rules::find::is_js_space;

/// Picture types a painter decodes.
const RASTER_MIME: [&str; 5] = ["image/png", "image/jpeg", "image/gif", "image/bmp", "image/webp"];
/// The colour of lines and text whose own colour is unusable.
const BLACK: &str = "#000";
/// The smallest part of a picture a crop keeps, so the enlargement stays finite.
const MIN_KEPT_FRACTION: f64 = 0.01;

/// "#" and three to eight hex digits.
fn is_color(color: &str) -> bool {
    todo!()
}

/// Commands, numbers, separators and spaces only.
fn is_path_data(d: &str) -> bool {
    todo!()
}

/// NaN and infinity become 0.
fn finite(n: f64) -> f64 {
    todo!()
}

/// A stroke and its width; without a usable colour there is no stroke.
fn safe_stroke(stroke: &Option<String>, width: Option<f64>) -> (Option<String>, Option<f64>) {
    todo!()
}

/// A flip or rotation with sane numbers; `None` when there is nothing to apply.
fn safe_xform(xf: Option<DrawXform>) -> Option<DrawXform> {
    todo!()
}

/// A crop with sane numbers; `None` when the picture fills its box.
fn safe_crop(crop: Option<DrawCrop>) -> Option<DrawCrop> {
    todo!()
}

/// Where the whole picture is drawn so that the kept part fills `target`; the painter clips to `target`.
#[must_use]
pub fn cropped_image_rect(target: RectCss, crop: DrawCrop) -> RectCss {
    todo!()
}

/// One primitive made safe; `None` when it cannot be drawn safely.
fn safe_item(item: &DrawItem) -> Option<DrawItem> {
    todo!()
}

/// A drawing a painter can use as it is.
#[must_use]
pub fn safe_drawing(drawing: &Drawing) -> Drawing {
    todo!()
}
