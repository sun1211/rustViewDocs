//! Page arrangement: positions, visible range, current page (`$SRC` `paged-view/layout.ts`).

use crate::coordinates::{plan_bitmap, render_scale_for, snap_to_device};
use crate::zoom::{CSS_PER_PT, clamp_zoom};
use vd_contracts::{PageLayoutMode, RectCss, SizePt};

/// One page placed in layout space (CSS px at the given zoom).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedPage {
    pub index: u32,
    pub rect: RectCss,
}

/// The positions of the placed pages and the size of the content.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PagedLayout {
    pub pages: Vec<PlacedPage>,
    pub width_css: f64,
    pub height_css: f64,
}

/// Inputs of [`layout_pages`].
#[derive(Clone, Copy, Debug)]
pub struct PagedOptions {
    pub zoom: f64,
    pub gap_css: f64,
    pub viewport_width_css: f64,
    pub mode: PageLayoutMode,
    /// The page shown in single mode; the first when absent.
    pub current: Option<u32>,
    /// When given, every page takes whole device pixels and sits on a device pixel boundary.
    pub device_pixel_ratio: Option<f64>,
}

/// Inclusive page indices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisiblePages {
    pub first: u32,
    pub last: u32,
}

/// The width of the content: the viewport, or what the pages need when that is clearly more.
fn content_width(viewport_css: f64, needed_css: f64, device_pixel_ratio: Option<f64>) -> f64 {
    todo!()
}

/// Sizes and positions of one layout run.
struct Placer<'a> {
    sizes: &'a [SizePt],
    /// Points → CSS px at the zoom.
    k: f64,
    /// Device pixel ratio and device pixels per point, when pages are pixel exact.
    device: Option<(f64, f64)>,
}

impl Placer<'_> {
    /// Width and height of a page in CSS px.
    fn size(&self, index: usize) -> (f64, f64) {
        todo!()
    }

    /// A position, on a device pixel when a ratio is known.
    fn snap(&self, value: f64) -> f64 {
        todo!()
    }
}

/// The rows of a mode: one page each, or spreads of two with the first page alone like a book cover.
fn rows_of(count: usize, mode: PageLayoutMode) -> Vec<Vec<usize>> {
    todo!()
}

/// Lays out pages: continuous column, single page, or two-page spreads with a cover.
#[must_use]
pub fn layout_pages(sizes: &[SizePt], o: &PagedOptions) -> PagedLayout {
    todo!()
}

/// The pages that intersect the viewport; pages are ordered by y, so the first is found by binary search.
#[must_use]
pub fn visible_range(layout: &PagedLayout, scroll_top_css: f64, viewport_height_css: f64) -> Option<VisiblePages> {
    todo!()
}

/// The page at a content-space y, for the "page n of m" indicator.
#[must_use]
pub fn page_at(layout: &PagedLayout, y_css: f64) -> Option<u32> {
    todo!()
}

/// The scroll offset that puts a page's top at the viewport top; `None` for a page that is not placed.
#[must_use]
pub fn scroll_top_for(layout: &PagedLayout, page: u32) -> Option<f64> {
    todo!()
}
