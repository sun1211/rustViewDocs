//! The only place that converts between points and device or CSS pixels (`$SRC` `paged-view/coordinates.ts`).

use vd_contracts::{PointPt, PointPx, RectPt, RectPx};

/// A hair under 1: a size that is an exact whole number of pixels must not round up to one more.
const SCALE_GUARD: f64 = 1.0 - 1e-9;

/// A whole-page bitmap in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BitmapSize {
    pub w: u32,
    pub h: u32,
}

/// What a page occupies on screen in whole device pixels, and the scale that makes the engine return exactly that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BitmapPlan {
    pub scale: f64,
    pub w: u32,
    pub h: u32,
}

/// Device pixels per point for a zoom and device pixel ratio (1 pt at zoom 1 is 96/72 CSS px).
#[must_use]
pub fn render_scale_for(zoom: f64, device_pixel_ratio: f64) -> f64 {
    // Points → CSS px is 96/72; CSS px → device px is the device pixel ratio
    (zoom * device_pixel_ratio * 96.0) / 72.0
}

/// Bitmap size of a page at `scale`, rounded up to whole pixels.
#[must_use]
pub fn bitmap_size(width_pt: f64, height_pt: f64, scale: f64) -> BitmapSize {
    // Round up so the page edge is never cut off; at least one pixel. `as` clamps what does not fit a u32
    let side = |pt: f64| (pt * scale).ceil().max(1.0) as u32;
    BitmapSize { w: side(width_pt), h: side(height_pt) }
}

/// The bitmap of a page at `scale`, planned so that it can be shown 1:1.
#[must_use]
pub fn plan_bitmap(width_pt: f64, height_pt: f64, scale: f64) -> BitmapPlan {
    // 1. Plan at a hair below the wanted scale, so a whole-number size stays that number
    let scale = scale * SCALE_GUARD;
    // 2. The engine's own rounding gives the size
    let size = bitmap_size(width_pt, height_pt, scale);
    BitmapPlan { scale, w: size.w, h: size.h }
}

/// A length in CSS px moved to the nearest device pixel boundary.
#[must_use]
pub fn snap_to_device(css: f64, device_pixel_ratio: f64) -> f64 {
    // `Math.round` of JavaScript takes a half upwards, also for negative numbers
    let px = css * device_pixel_ratio;
    let below = px.floor();
    let rounded = if px - below >= 0.5 { below + 1.0 } else { below };
    rounded / device_pixel_ratio
}

/// A device-pixel point inside a page bitmap → a page point.
#[must_use]
pub fn px_to_pt(p: PointPx, scale: f64) -> PointPt {
    PointPt { x: p.x / scale, y: p.y / scale }
}

/// A page rectangle in points → a device-pixel rectangle inside the page bitmap.
#[must_use]
pub fn rect_pt_to_px(r: RectPt, scale: f64) -> RectPx {
    RectPx { x: r.x * scale, y: r.y * scale, w: r.w * scale, h: r.h * scale }
}
