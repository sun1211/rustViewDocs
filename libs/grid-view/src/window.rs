//! A visible range → a fetch window with a prefetch margin, capped by `max_cell_window` (`$SRC`
//! `grid-view/window.ts`).

use vd_contracts::CellRange;
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS, range_area};

/// Expands the visible range by a margin and shrinks it until it fits the cell cap.
#[must_use]
pub fn plan_grid_window(visible: CellRange, margin_rows: u32, margin_cols: u32, max_cells: u64) -> CellRange {
    todo!()
}
