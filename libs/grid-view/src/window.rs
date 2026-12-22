//! A visible range → a fetch window with a prefetch margin, capped by `max_cell_window` (`$SRC`
//! `grid-view/window.ts`).

use vd_contracts::CellRange;
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS, range_area};

/// Expands the visible range by a margin and shrinks it until it fits the cell cap.
#[must_use]
pub fn plan_grid_window(visible: CellRange, margin_rows: u32, margin_cols: u32, max_cells: u64) -> CellRange {
    // Prefetch margin on every side, clamped to the grid
    let mut window = CellRange {
        first_row: visible.first_row.saturating_sub(margin_rows),
        last_row: visible.last_row.saturating_add(margin_rows).min(MAX_ROWS - 1),
        first_col: visible.first_col.saturating_sub(margin_cols),
        last_col: visible.last_col.saturating_add(margin_cols).min(MAX_COLS - 1),
    };
    // Drop the margin when even the visible part is huge
    if range_area(&window) > max_cells {
        window = visible;
    }
    // Then clip rows so the window never exceeds the cap (at least one row stays)
    if range_area(&window) > max_cells {
        let cols = u64::from(window.last_col.saturating_sub(window.first_col)) + 1;
        let rows = (max_cells / cols).saturating_sub(1);
        window.last_row = window.first_row.saturating_add(u32::try_from(rows).unwrap_or(u32::MAX));
    }
    window
}
