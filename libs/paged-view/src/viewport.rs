//! Scroll anchoring (`$SRC` `viewer-ui/viewport.ts`, `anchoredScrollTop`).

/// The scroll position after the content height changed (zoom): the same relative point stays in view.
#[must_use]
pub fn anchored_scroll_top(old_scroll_top: f64, old_height: f64, new_height: f64) -> f64 {
    // Nothing to preserve for an empty old document
    if old_height <= 0.0 {
        return 0.0;
    }
    (old_scroll_top / old_height) * new_height
}
