//! Zoom bounds, steps and fits (`$SRC` `paged-view/zoom.ts`).

use vd_contracts::SizePt;

/// Smallest zoom.
pub const MIN_ZOOM: f64 = 0.1;
/// Largest zoom.
pub const MAX_ZOOM: f64 = 8.0;
/// Zoom presets used by zoom in and out.
pub const ZOOM_STEPS: [f64; 12] = [0.1, 0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];
/// Margin kept on both sides by the fits, in CSS px.
pub const FIT_MARGIN_CSS: f64 = 16.0;
/// Points → CSS px at zoom 1.
pub const CSS_PER_PT: f64 = 96.0 / 72.0;

/// A zoom clamped into range; a number that is not finite becomes 1.
#[must_use]
pub fn clamp_zoom(zoom: f64) -> f64 {
    todo!()
}

/// The next larger preset.
#[must_use]
pub fn next_zoom_step(zoom: f64) -> f64 {
    todo!()
}

/// The next smaller preset.
#[must_use]
pub fn previous_zoom_step(zoom: f64) -> f64 {
    todo!()
}

/// The zoom that fits the page width into the viewport (CSS px), with `margin_css` on both sides.
#[must_use]
pub fn fit_width_zoom(page: SizePt, viewport_width_css: f64, margin_css: f64) -> f64 {
    todo!()
}

/// The zoom that fits the whole page into the viewport.
#[must_use]
pub fn fit_page_zoom(page: SizePt, viewport_width_css: f64, viewport_height_css: f64, margin_css: f64) -> f64 {
    todo!()
}
