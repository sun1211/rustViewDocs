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
    // 1. One device pixel in CSS px: the smallest excess anyone could see
    let tolerance = 1.0 / device_pixel_ratio.unwrap_or(1.0);
    // 2. Pages rounded up to whole pixels may exceed a fitting width by less than that: no scrollbar for it
    if needed_css - viewport_css < tolerance { viewport_css } else { needed_css }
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
        let size = self.sizes.get(index).copied().unwrap_or_default();
        // Pixel exact: as many device pixels as the bitmap the engine returns
        match self.device {
            Some((dpr, scale)) => {
                let plan = plan_bitmap(size.w, size.h, scale);
                (f64::from(plan.w) / dpr, f64::from(plan.h) / dpr)
            }
            // Without a ratio: points → CSS px at the zoom
            None => (size.w * self.k, size.h * self.k),
        }
    }

    /// A position, on a device pixel when a ratio is known.
    fn snap(&self, value: f64) -> f64 {
        self.device.map_or(value, |(dpr, _)| snap_to_device(value, dpr))
    }
}

/// The rows of a mode: one page each, or spreads of two with the first page alone like a book cover.
fn rows_of(count: usize, mode: PageLayoutMode) -> Vec<Vec<usize>> {
    // Continuous: a column of single pages
    if mode != PageLayoutMode::Facing {
        return (0..count).map(|i| vec![i]).collect();
    }
    // Facing: the cover, then pairs; an odd last page is alone
    let mut rows = vec![vec![0]];
    for i in (1..count).step_by(2) {
        rows.push(if i + 1 < count { vec![i, i + 1] } else { vec![i] });
    }
    rows
}

/// Lays out pages: continuous column, single page, or two-page spreads with a cover.
#[must_use]
pub fn layout_pages(sizes: &[SizePt], o: &PagedOptions) -> PagedLayout {
    // No pages: an empty layout as wide as the viewport
    if sizes.is_empty() {
        return PagedLayout { pages: Vec::new(), width_css: o.viewport_width_css, height_css: 0.0 };
    }
    // Zoom is clamped first so every size below stays sane
    let zoom = clamp_zoom(o.zoom);
    // A ratio that is not a positive number cannot be divided by
    let dpr = o.device_pixel_ratio.filter(|v| v.is_finite() && *v > 0.0);
    let placer = Placer { sizes, k: zoom * CSS_PER_PT, device: dpr.map(|d| (d, render_scale_for(zoom, d))) };
    let pad = o.gap_css;
    // Page counts are bounded by `max_pages`; `as` saturates the impossible rest
    let index_of = |i: usize| i as u32;

    if o.mode == PageLayoutMode::Single {
        // Only the current page, centred with a margin
        let i = (o.current.unwrap_or(0) as usize).min(sizes.len().saturating_sub(1));
        let (w, h) = placer.size(i);
        let width = content_width(o.viewport_width_css, w + pad * 2.0, dpr);
        let rect = RectCss { x: placer.snap((width - w) / 2.0), y: pad, w, h };
        let pages = vec![PlacedPage { index: index_of(i), rect }];
        return PagedLayout { pages, width_css: width, height_css: h + pad * 2.0 };
    }

    let rows = rows_of(sizes.len(), o.mode);
    // A lone page in facing mode reserves the empty slot, so spreads stay aligned
    let row_width = |row: &[usize]| match row {
        [only] if o.mode == PageLayoutMode::Facing => 2.0 * placer.size(*only).0 + pad,
        _ => row.iter().map(|&i| placer.size(i).0).sum::<f64>() + pad * (row.len() as f64 - 1.0),
    };
    // At least the viewport, so narrow pages centre, and the widest row when that is clearly more
    let needed = rows.iter().map(|row| row_width(row) + pad * 2.0).fold(f64::NEG_INFINITY, f64::max);
    let width = content_width(o.viewport_width_css, needed, dpr);
    let mut pages = Vec::with_capacity(sizes.len());
    let mut y = pad;
    for row in &rows {
        // A row is as tall as its tallest page; pages are centred horizontally
        let row_height = row.iter().map(|&i| placer.size(i).1).fold(f64::NEG_INFINITY, f64::max);
        let mut x = placer.snap((width - row_width(row)) / 2.0);
        // The cover sits in the right-hand slot of the first spread
        if o.mode == PageLayoutMode::Facing && row.as_slice() == [0] {
            x += placer.size(0).0 + pad;
        }
        // Left to right, one gap after each page
        for &i in row {
            let (w, h) = placer.size(i);
            pages.push(PlacedPage { index: index_of(i), rect: RectCss { x, y, w, h } });
            x += w + pad;
        }
        y += row_height + pad;
    }
    PagedLayout { pages, width_css: width, height_css: y }
}

/// The pages that intersect the viewport; pages are ordered by y, so the first is found by binary search.
#[must_use]
pub fn visible_range(layout: &PagedLayout, scroll_top_css: f64, viewport_height_css: f64) -> Option<VisiblePages> {
    let pages = &layout.pages;
    let bottom = scroll_top_css + viewport_height_css;
    // First page whose bottom edge is below the viewport top
    let first = pages.partition_point(|p| p.rect.y + p.rect.h <= scroll_top_css);
    // Nothing intersects: no pages, scrolled past the end, or the viewport is inside a gap
    let start = pages.get(first).filter(|p| p.rect.y < bottom)?;
    // Extend while the next page still starts above the viewport bottom
    let last = pages.iter().skip(first).take_while(|p| p.rect.y < bottom).last().unwrap_or(start);
    Some(VisiblePages { first: start.index, last: last.index })
}

/// The page at a content-space y, for the "page n of m" indicator.
#[must_use]
pub fn page_at(layout: &PagedLayout, y_css: f64) -> Option<u32> {
    // A linear scan is enough: called when scrolling ends, not per frame
    layout.pages.iter().find(|p| y_css >= p.rect.y && y_css <= p.rect.y + p.rect.h).map(|p| p.index)
}

/// The scroll offset that puts a page's top at the viewport top; `None` for a page that is not placed.
#[must_use]
pub fn scroll_top_for(layout: &PagedLayout, page: u32) -> Option<f64> {
    // Single mode places one page only, so the lookup is by index, not position
    layout.pages.iter().find(|p| p.index == page).map(|p| p.rect.y)
}
