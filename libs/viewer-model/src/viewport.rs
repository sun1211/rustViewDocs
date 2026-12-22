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
    todo!()
}

/// The pages to keep mounted: the visible range plus the buffer, of those the layout places.
#[must_use]
pub fn mounted_pages(layout: &PagedLayout, visible: Option<VisiblePages>) -> Vec<u32> {
    todo!()
}

/// The scroll offset for a request: the page top, or a point inside the page a third below the viewport top.
#[must_use]
pub fn scroll_target_for(
    layout: &PagedLayout,
    page: u32,
    viewport_height_css: f64,
    offset_in_page_css: Option<f64>,
) -> Option<f64> {
    todo!()
}
