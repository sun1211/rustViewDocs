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
    todo!()
}

/// Bitmap size of a page at `scale`, rounded up to whole pixels.
#[must_use]
pub fn bitmap_size(width_pt: f64, height_pt: f64, scale: f64) -> BitmapSize {
    todo!()
}

/// The bitmap of a page at `scale`, planned so that it can be shown 1:1.
#[must_use]
pub fn plan_bitmap(width_pt: f64, height_pt: f64, scale: f64) -> BitmapPlan {
    todo!()
}

/// A length in CSS px moved to the nearest device pixel boundary.
#[must_use]
pub fn snap_to_device(css: f64, device_pixel_ratio: f64) -> f64 {
    todo!()
}

/// A device-pixel point inside a page bitmap → a page point.
#[must_use]
pub fn px_to_pt(p: PointPx, scale: f64) -> PointPt {
    todo!()
}

/// A page rectangle in points → a device-pixel rectangle inside the page bitmap.
#[must_use]
pub fn rect_pt_to_px(r: RectPt, scale: f64) -> RectPx {
    todo!()
}
