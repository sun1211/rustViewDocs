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
    // One entry more than items: the first starts at 0
    let mut at = 0.0;
    // Each item starts where the previous one ended plus the gap
    std::iter::once(0.0)
        .chain(heights.iter().map(|h| {
            at += h + gap;
            at
        }))
        .collect()
}

/// The item holding offset `y`, kept inside the list.
#[must_use]
pub fn index_at_offset(offsets: &[f64], y: f64) -> usize {
    // The total at the end is not an item
    let items = offsets.get(..offsets.len().saturating_sub(1)).unwrap_or_default();
    // The last item that starts at or before y; before the list it is the first
    items.partition_point(|&start| start <= y).saturating_sub(1)
}

/// The items in the viewport, widened by `overscan` on each side.
#[must_use]
pub fn visible_items(offsets: &[f64], scroll_top: f64, viewport_height: f64, overscan: usize) -> ItemRange {
    let count = offsets.len().saturating_sub(1);
    if count == 0 {
        return ItemRange { first: 0, last: -1 };
    }
    // Overscan keeps neighbours mounted so a short scroll finds them ready
    let first = index_at_offset(offsets, scroll_top).saturating_sub(overscan);
    let end = index_at_offset(offsets, scroll_top + viewport_height).saturating_add(overscan);
    let last = end.min(count.saturating_sub(1));
    // Indices of an in-memory list fit
    ItemRange { first: i64::try_from(first).unwrap_or(i64::MAX), last: i64::try_from(last).unwrap_or(i64::MAX) }
}
