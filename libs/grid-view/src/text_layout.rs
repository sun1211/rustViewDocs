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
    todo!()
}

/// Excel shows "####" when a number does not fit its column (text is clipped instead).
#[must_use]
pub fn should_show_hashes(cell: &CellView, text_width_css: f64, col_width_css: f64) -> bool {
    todo!()
}

/// Alignment after Excel's "general" rule: numbers right, text left, booleans and errors centre.
#[must_use]
pub fn effective_align(cell: &CellView, style_align: &str) -> HorizontalAlign {
    todo!()
}
