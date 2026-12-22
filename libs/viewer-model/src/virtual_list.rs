//! Prefix sums for virtual lists of items of different heights (`$SRC` `viewer-ui/virtual-list.ts`).

/// Inclusive item indices; an empty list is `0..=-1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemRange {
    pub first: i64,
    pub last: i64,
}

/// Start offsets of the items with `gap` after each; the last entry is the total height.
#[must_use]
pub fn build_offsets(heights: &[f64], gap: f64) -> Vec<f64> {
    todo!()
}

/// The item holding offset `y`, kept inside the list.
#[must_use]
pub fn index_at_offset(offsets: &[f64], y: f64) -> usize {
    todo!()
}

/// The items in the viewport, widened by `overscan` on each side.
#[must_use]
pub fn visible_items(offsets: &[f64], scroll_top: f64, viewport_height: f64, overscan: usize) -> ItemRange {
    todo!()
}
