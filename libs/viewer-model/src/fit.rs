//! Zoom of the fit modes (`$SRC` `viewer-ui/{fit,fit-mode}.ts`).

use serde::{Deserialize, Serialize};
use vd_contracts::{PageLayoutMode, SizePt};
use vd_paged_view::zoom::{FIT_MARGIN_CSS, clamp_zoom, fit_page_zoom, fit_width_zoom};

/// A fixed zoom, or one recomputed from the viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FitMode {
    #[default]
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
    let (width, height) = viewport;
    // Without a page or a measured viewport there is nothing to fit to
    let Some(page) = page.filter(|_| width > 0.0 && height > 0.0) else { return clamp_zoom(custom) };
    // The room left for the scaled pages
    let room = width - fixed_width_css;
    match fit {
        FitMode::None => clamp_zoom(custom),
        FitMode::Width => fit_width_zoom(page, room, FIT_MARGIN_CSS),
        FitMode::Page => fit_page_zoom(page, room, height, FIT_MARGIN_CSS),
    }
}

/// The first of the widest pages.
fn widest_page(sizes: &[SizePt]) -> Option<SizePt> {
    sizes.iter().copied().reduce(|widest, s| if s.w > widest.w { s } else { widest })
}

/// The page a fit is computed from: the widest for "fit width", the current one for "fit page"; in the two-page
/// layout, a stand-in as wide as two slots.
#[must_use]
pub fn fit_reference_page(fit: FitMode, sizes: &[SizePt], current: i64, mode: PageLayoutMode) -> Option<SizePt> {
    if sizes.is_empty() {
        return None;
    }
    // An index outside the document means its nearest end
    let index = usize::try_from(current.max(0)).unwrap_or(usize::MAX).min(sizes.len().saturating_sub(1));
    if mode == PageLayoutMode::Facing {
        return spread_reference(fit, sizes, index);
    }
    // Fitting a narrower page would scroll a landscape section sideways
    if fit == FitMode::Width {
        return widest_page(sizes);
    }
    sizes.get(index).copied()
}

/// What a fit must show in the two-page layout.
fn spread_reference(fit: FitMode, sizes: &[SizePt], index: usize) -> Option<SizePt> {
    // Fit width: two slots of the widest page
    if fit == FitMode::Width {
        return widest_page(sizes).map(|s| SizePt { w: 2.0 * s.w, h: s.h });
    }
    // Fit page: the spread of the current page (page 1 is alone, then 2-3, 4-5, …)
    let first = if index == 0 || index % 2 == 1 { index } else { index - 1 };
    let count = if index == 0 { 1 } else { 2 };
    let row = sizes.get(first..).unwrap_or_default().iter().take(count);
    // Two slots of the wider page, as tall as the taller one
    let (w, h) = row.fold((f64::NEG_INFINITY, f64::NEG_INFINITY), |(w, h), s| (w.max(s.w), h.max(s.h)));
    Some(SizePt { w: 2.0 * w, h })
}

/// The label of the zoom menu: "Fit width", "Fit page" or "125%".
#[must_use]
pub fn zoom_label(fit: FitMode, zoom: f64, width_label: &str, page_label: &str) -> String {
    match fit {
        FitMode::Width => width_label.to_owned(),
        FitMode::Page => page_label.to_owned(),
        // `Math.round`: halves go up
        FitMode::None => format!("{}%", (zoom * 100.0 + 0.5).floor()),
    }
}
