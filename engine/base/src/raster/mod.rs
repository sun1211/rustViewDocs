//! The software rasteriser (`$SRC` `raster/*`): anti-aliased fills, strokes, pictures, blur and block reduction into
//! straight-alpha RGBA. Device space is pixels; drawing outside the canvas is dropped.

pub mod blur;
pub mod canvas;
pub mod path;
pub mod reduce;

/// `Math.min`: unlike `f64::min` it gives NaN when either side is NaN, so a bad coordinate paints nothing.
#[must_use]
pub(crate) fn jmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

/// `Math.max`, NaN when either side is NaN.
#[must_use]
pub(crate) fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}
