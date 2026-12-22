//! Card P4-02 Test 2: ranges never leave the bounds.

use proptest::prelude::*;
use vd_contracts::{CellRange, Freeze, SheetGeometry};
use vd_grid_view::metrics::{GridMetrics, GridViewport};
use vd_grid_view::selection::{CellAddress, MoveKey, move_cell};
use vd_grid_view::window::plan_grid_window;

const ROWS: u32 = 1_048_576;
const COLS: u32 = 16_384;

fn inside(r: CellRange) -> bool {
    r.first_row <= r.last_row && r.first_col <= r.last_col && r.last_row < ROWS && r.last_col < COLS
}

fn key() -> impl Strategy<Value = MoveKey> {
    use MoveKey::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, End, Home, PageDown, PageUp};
    prop::sample::select(vec![ArrowUp, ArrowDown, ArrowLeft, ArrowRight, PageUp, PageDown, Home, End])
}

proptest! {
    #[test]
    fn visible_and_frozen_ranges_stay_inside_the_grid(
        widths in prop::collection::vec(0.0f32..300.0, 0..20),
        heights in prop::collection::vec(0.0f32..100.0, 0..20),
        hidden in prop::collection::vec(0u32..30, 0..5),
        freeze in (0u32..5, 0u32..5),
        x in -1e9f64..1e9, y in -1e9f64..1e9, w in 0.0f64..5000.0, h in 0.0f64..5000.0,
    ) {
        let m = GridMetrics::new(SheetGeometry {
            col_widths_css: widths, row_heights_css: heights,
            default_col_width_css: 64.0, default_row_height_css: 20.0,
            hidden_cols: hidden.clone(), hidden_rows: hidden,
            freeze: Some(Freeze { rows: freeze.0, cols: freeze.1 }),
            merges: vec![], show_gridlines: true, show_headings: true, right_to_left: false,
            zoom: 1.0, used_rows: 20, used_cols: 20,
        });
        let v = GridViewport { scroll_x_css: x, scroll_y_css: y, width_css: w, height_css: h };
        prop_assert!(inside(m.visible_range(&v)));
        prop_assert!(m.frozen_ranges(&v).into_iter().all(inside));
        if let Some((row, col)) = m.hit_test(&v, w, h) {
            prop_assert!(row < ROWS && col < COLS);
        }
    }

    #[test]
    fn a_fetch_window_stays_inside_the_grid(
        row in 0u32..ROWS, col in 0u32..COLS, rows in 0u32..1000, cols in 0u32..100,
        margin_rows in any::<u32>(), margin_cols in any::<u32>(), cap in 1u64..1_000_000,
    ) {
        let visible = CellRange { first_row: row, first_col: col, last_row: (row + rows).min(ROWS - 1), last_col: (col + cols).min(COLS - 1) };
        let w = plan_grid_window(visible, margin_rows, margin_cols, cap);
        prop_assert!(inside(w));
        // The cap holds unless even one row of the visible columns exceeds it
        let area = u64::from(w.last_row - w.first_row + 1) * u64::from(w.last_col - w.first_col + 1);
        prop_assert!(area <= cap || w.first_row == w.last_row);
    }

    #[test]
    fn a_move_stays_inside_the_used_area(
        row in any::<u32>(), col in any::<u32>(), key in key(), page in any::<u32>(),
        used_rows in any::<u32>(), used_cols in any::<u32>(),
    ) {
        let to = move_cell(CellAddress { row, col }, key, page, used_rows, used_cols);
        // The axis the key moves along is clamped; the other one is kept
        prop_assert!(to.row == row || to.row < used_rows.clamp(1, ROWS));
        prop_assert!(to.col == col || to.col < used_cols.clamp(1, COLS));
    }
}
