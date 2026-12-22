//! Which pages to mount, which is current and where to scroll (`$SRC` `viewer-ui/viewport.ts`).

use vd_paged_view::layout::{PagedLayout, VisiblePages, page_at, scroll_top_for, visible_range};
pub use vd_paged_view::viewport::anchored_scroll_top;

/// Pages mounted beyond the visible range on each side.
pub const PAGE_BUFFER: u32 = 2;
/// Space above a page whose top is scrolled to.
const PAGE_TOP_GAP_CSS: f64 = 16.0;

/// What the scroll position implies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewportState {
    /// Pages in the viewport; `None` when it shows only gaps.
    pub visible: Option<VisiblePages>,
    /// The page under the middle, or the first visible one.
    pub current: Option<u32>,
}

/// The visible range and current page of a scroll position.
#[must_use]
pub fn compute_viewport_state(layout: &PagedLayout, scroll_top_css: f64, viewport_height_css: f64) -> ViewportState {
    let visible = visible_range(layout, scroll_top_css, viewport_height_css);
    // The page under the middle is the one being read; in a gap, the first visible one
    let current = visible.map(|v| page_at(layout, scroll_top_css + viewport_height_css / 2.0).unwrap_or(v.first));
    ViewportState { visible, current }
}

/// The pages to keep mounted: the visible range plus the buffer, of those the layout places.
#[must_use]
pub fn mounted_pages(layout: &PagedLayout, visible: Option<VisiblePages>) -> Vec<u32> {
    let Some(visible) = visible else { return Vec::new() };
    let range = visible.first.saturating_sub(PAGE_BUFFER)..=visible.last.saturating_add(PAGE_BUFFER);
    // Walking the placed pages bounds the work whatever the range says
    layout.pages.iter().map(|p| p.index).filter(|i| range.contains(i)).collect()
}

/// The scroll offset for a request: the page top, or a point inside the page a third below the viewport top.
#[must_use]
pub fn scroll_target_for(
    layout: &PagedLayout,
    page: u32,
    viewport_height_css: f64,
    offset_in_page_css: Option<f64>,
) -> Option<f64> {
    let top = scroll_top_for(layout, page)?;
    // Without an offset the page top meets the viewport top, with the gap above it
    let target = match offset_in_page_css {
        None => top - PAGE_TOP_GAP_CSS,
        Some(offset) => top + offset - viewport_height_css / 3.0,
    };
    Some(target.max(0.0))
}
