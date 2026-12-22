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
    // NaN and infinity would poison every size computed from the zoom
    if !zoom.is_finite() {
        return 1.0;
    }
    zoom.clamp(MIN_ZOOM, MAX_ZOOM)
}

/// The next larger preset.
#[must_use]
pub fn next_zoom_step(zoom: f64) -> f64 {
    // The tolerance stops a zoom that already is a step from stepping to itself
    ZOOM_STEPS.iter().copied().find(|step| *step > zoom + 1e-6).unwrap_or(MAX_ZOOM)
}

/// The next smaller preset.
#[must_use]
pub fn previous_zoom_step(zoom: f64) -> f64 {
    // Searched from the top, with the same tolerance
    ZOOM_STEPS.iter().rev().copied().find(|step| *step < zoom - 1e-6).unwrap_or(MIN_ZOOM)
}

/// The zoom that fits the page width into the viewport (CSS px), with `margin_css` on both sides.
#[must_use]
pub fn fit_width_zoom(page: SizePt, viewport_width_css: f64, margin_css: f64) -> f64 {
    // The page width in CSS px at zoom 1 is w × 96/72
    clamp_zoom((viewport_width_css - margin_css * 2.0) / ((page.w * 96.0) / 72.0))
}

/// The zoom that fits the whole page into the viewport.
#[must_use]
pub fn fit_page_zoom(page: SizePt, viewport_width_css: f64, viewport_height_css: f64, margin_css: f64) -> f64 {
    // The tighter of the two directions wins
    let across = (viewport_width_css - margin_css * 2.0) / (page.w * CSS_PER_PT);
    let down = (viewport_height_css - margin_css * 2.0) / (page.h * CSS_PER_PT);
    clamp_zoom(across.min(down))
}
