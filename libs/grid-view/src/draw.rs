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
    color
        .strip_prefix('#')
        .is_some_and(|hex| (3..=8).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Commands, numbers, separators and spaces only.
fn is_path_data(d: &str) -> bool {
    d.chars().all(|c| "MLHVCSQTAZmlhvcsqtaz0123456789eE.,-".contains(c) || is_js_space(c))
}

/// NaN and infinity become 0.
fn finite(n: f64) -> f64 {
    if n.is_finite() { n } else { 0.0 }
}

/// A stroke and its width; without a usable colour there is no stroke.
fn safe_stroke(stroke: &Option<String>, width: Option<f64>) -> (Option<String>, Option<f64>) {
    let color = stroke.clone().filter(|c| is_color(c));
    // The default width is 1
    let width = color.as_ref().map(|_| finite(width.unwrap_or(1.0)));
    (color, width)
}

/// A flip or rotation with sane numbers; `None` when there is nothing to apply.
fn safe_xform(xf: Option<DrawXform>) -> Option<DrawXform> {
    let xf = xf.filter(|x| (x.rot != 0.0 && !x.rot.is_nan()) || x.flip_h || x.flip_v)?;
    Some(DrawXform { rot: finite(xf.rot), cx: finite(xf.cx), cy: finite(xf.cy), ..xf })
}

/// A crop with sane numbers; `None` when the picture fills its box.
fn safe_crop(crop: Option<DrawCrop>) -> Option<DrawCrop> {
    // Each edge is checked alone, so one bad number does not drop the others
    let c = crop?;
    let c = DrawCrop { l: finite(c.l), t: finite(c.t), r: finite(c.r), b: finite(c.b) };
    (c.l != 0.0 || c.t != 0.0 || c.r != 0.0 || c.b != 0.0).then_some(c)
}

/// Where the whole picture is drawn so that the kept part fills `target`; the painter clips to `target`.
#[must_use]
pub fn cropped_image_rect(target: RectCss, crop: DrawCrop) -> RectCss {
    // The picture is enlarged by the share that is cut away
    let w = target.w / (1.0 - crop.l - crop.r).max(MIN_KEPT_FRACTION);
    let h = target.h / (1.0 - crop.t - crop.b).max(MIN_KEPT_FRACTION);
    RectCss { x: target.x - crop.l * w, y: target.y - crop.t * h, w, h }
}

/// One primitive made safe; `None` when it cannot be drawn safely.
fn safe_item(item: &DrawItem) -> Option<DrawItem> {
    // Every arm names all fields, so a new field fails to compile until it is checked
    Some(match item {
        // Boxes: a colour that is not hex is dropped, so that part is not painted
        DrawItem::Rect { x, y, w, h, fill, stroke, stroke_width, radius, dash, xf } => {
            // Width goes with the stroke colour
            let (stroke, stroke_width) = safe_stroke(stroke, *stroke_width);
            DrawItem::Rect {
                x: finite(*x),
                y: finite(*y),
                w: finite(*w),
                h: finite(*h),
                fill: fill.clone().filter(|c| is_color(c)),
                stroke,
                stroke_width,
                radius: radius.map(finite).filter(|r| *r != 0.0),
                dash: *dash,
                xf: safe_xform(*xf),
            }
        }
        // Lines always have a colour
        DrawItem::Line { x1, y1, x2, y2, color, width, dash } => DrawItem::Line {
            x1: finite(*x1),
            y1: finite(*y1),
            x2: finite(*x2),
            y2: finite(*y2),
            color: if is_color(color) { color.clone() } else { BLACK.into() },
            width: finite(*width),
            dash: *dash,
        },
        // Path data outside the strict character set is dropped
        DrawItem::Path { d, fill, stroke, stroke_width, dash, xf } => {
            if !is_path_data(d) {
                return None;
            }
            let (stroke, stroke_width) = safe_stroke(stroke, *stroke_width);
            let fill = fill.clone().filter(|c| is_color(c));
            DrawItem::Path { d: d.clone(), fill, stroke, stroke_width, dash: *dash, xf: safe_xform(*xf) }
        }
        // Text is drawn as glyphs, never read as markup; the font name loses quotes and backslashes
        DrawItem::Text { x, y, text, font, color, width, anchor } => DrawItem::Text {
            x: finite(*x),
            y: finite(*y),
            text: text.clone(),
            font: DrawFont {
                family: font.family.chars().filter(|c| !matches!(c, '\'' | '"' | '\\')).collect(),
                size: finite(font.size),
                bold: font.bold,
                italic: font.italic,
            },
            color: if is_color(color) { color.clone() } else { BLACK.into() },
            width: finite(*width),
            anchor: *anchor,
        },
        // Only raster picture types are painted
        DrawItem::Image { x, y, w, h, mime, bytes, crop, xf } => {
            // A vector or markup type could carry active content
            if !RASTER_MIME.contains(&mime.as_str()) {
                return None;
            }
            // The bytes are shared, not copied
            DrawItem::Image {
                x: finite(*x),
                y: finite(*y),
                w: finite(*w),
                h: finite(*h),
                mime: mime.clone(),
                bytes: bytes.clone(),
                crop: safe_crop(*crop),
                xf: safe_xform(*xf),
            }
        }
    })
}

/// A drawing a painter can use as it is.
#[must_use]
pub fn safe_drawing(drawing: &Drawing) -> Drawing {
    // Unsafe items are left out; the order of the rest is the paint order
    Drawing {
        width: finite(drawing.width),
        height: finite(drawing.height),
        items: drawing.items.iter().filter_map(safe_item).collect(),
    }
}
