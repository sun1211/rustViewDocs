//! Zoom of the fit modes (`$SRC` `viewer-ui/{fit,fit-mode}.ts`).

use vd_contracts::{PageLayoutMode, SizePt};
use vd_paged_view::zoom::{FIT_MARGIN_CSS, clamp_zoom, fit_page_zoom, fit_width_zoom};

/// A fixed zoom, or one recomputed from the viewport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitMode {
    None,
    Width,
    Page,
}

/// The zoom to show; `custom` is the user's own. `fixed_width_css` does not scale (the gap of a spread).
/// `viewport` is (width, height) in CSS px.
#[must_use]
pub fn zoom_for_fit(
    fit: FitMode,
    custom: f64,
    page: Option<SizePt>,
    viewport: (f64, f64),
    fixed_width_css: f64,
) -> f64 {
    todo!()
}

/// The first of the widest pages.
fn widest_page(sizes: &[SizePt]) -> Option<SizePt> {
    todo!()
}

/// The page a fit is computed from: the widest for "fit width", the current one for "fit page"; in the two-page
/// layout, a stand-in as wide as two slots.
#[must_use]
pub fn fit_reference_page(fit: FitMode, sizes: &[SizePt], current: i64, mode: PageLayoutMode) -> Option<SizePt> {
    todo!()
}

/// What a fit must show in the two-page layout.
fn spread_reference(fit: FitMode, sizes: &[SizePt], index: usize) -> Option<SizePt> {
    todo!()
}

/// The label of the zoom menu: "Fit width", "Fit page" or "125%".
#[must_use]
pub fn zoom_label(fit: FitMode, zoom: f64, width_label: &str, page_label: &str) -> String {
    todo!()
}
