//! Cell text decisions: overflow into empty neighbours and "####" for numbers (`$SRC` `grid-view/text-layout.ts`).

use crate::metrics::GridMetrics;
use vd_contracts::CellView;
use vd_doc_rules::a1::MAX_COLS;

/// Horizontal alignment of a cell's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HorizontalAlign {
    Left,
    Center,
    Right,
}

/// How many empty columns to the right a left-aligned, unwrapped text spills into.
#[must_use]
pub fn overflow_columns(
    metrics: &GridMetrics,
    row: u32,
    col: u32,
    text_width_css: f64,
    is_empty: impl Fn(u32, u32) -> bool,
) -> u32 {
    let mut available = metrics.col_w(col);
    let mut n = 0u32;
    // Borrow empty neighbours until the text fits, a filled cell stops it or the grid ends
    while available < text_width_css {
        let next = col.saturating_add(n).saturating_add(1);
        if next >= MAX_COLS || !is_empty(row, next) {
            break;
        }
        // A hidden column has no width but is still crossed
        n += 1;
        available += metrics.col_w(next);
    }
    n
}

/// Excel shows "####" when a number does not fit its column (text is clipped instead).
#[must_use]
pub fn should_show_hashes(cell: &CellView, text_width_css: f64, col_width_css: f64) -> bool {
    cell.numeric && text_width_css > col_width_css
}

/// Alignment after Excel's "general" rule: numbers right, text left, booleans and errors centre.
#[must_use]
pub fn effective_align(cell: &CellView, style_align: &str) -> HorizontalAlign {
    // An explicit alignment wins over the default of the value's type
    match style_align {
        "left" => return HorizontalAlign::Left,
        "center" | "centerContinuous" | "distributed" => return HorizontalAlign::Center,
        "right" => return HorizontalAlign::Right,
        _ => {}
    }
    // An empty error text is no error
    let is_error = cell.error.as_deref().is_some_and(|e| !e.is_empty());
    if is_error || cell.text == "TRUE" || cell.text == "FALSE" {
        return HorizontalAlign::Center;
    }
    if cell.numeric { HorizontalAlign::Right } else { HorizontalAlign::Left }
}
