//! The cases of `$SRC` `packages/core/test/features/grid-view.test.ts`.

use vd_contracts::{CellRange, CellView, Freeze, RectCss, SheetGeometry};
use vd_grid_view::copy::to_tsv;
use vd_grid_view::formula_text::{MAX_FORMULA_CHARS, clip_formula_text};
use vd_grid_view::labels::{a1, col_label, parse_a1, parse_range_ref};
use vd_grid_view::metrics::{GridMetrics, GridViewport};
use vd_grid_view::text_layout::{HorizontalAlign, effective_align, overflow_columns, should_show_hashes};
use vd_grid_view::units::{default_col_css, row_pt_to_css};
use vd_grid_view::window::plan_grid_window;

/// Column 1 hidden, A2:C2 merged, one frozen row and column, headings hidden so viewport = sheet coordinates.
fn metrics() -> GridMetrics {
    // The `geo` fixture of the `$SRC` file
    // Sizes in CSS px
    GridMetrics::new(SheetGeometry {
        col_widths_css: vec![50.0, 0.0, 60.0],
        row_heights_css: vec![20.0, 20.0],
        default_col_width_css: 64.0,
        default_row_height_css: 20.0,
        hidden_cols: vec![1],
        hidden_rows: vec![],
        freeze: Some(Freeze { rows: 1, cols: 1 }),
        merges: vec![CellRange { first_row: 1, first_col: 0, last_row: 1, last_col: 2 }],
        // Headings off, so a viewport point is a sheet point
        show_gridlines: true,
        show_headings: false,
        right_to_left: false,
        zoom: 1.0,
        used_rows: 2,
        used_cols: 3,
    })
}

const VIEW: GridViewport = GridViewport { scroll_x_css: 0.0, scroll_y_css: 0.0, width_css: 500.0, height_css: 500.0 };

fn cell(row: u32, col: u32, text: &str, numeric: bool) -> CellView {
    CellView { row, col, text: text.into(), numeric, color: None, style_id: 0, cf: None, error: None }
}

fn range(first_row: u32, first_col: u32, last_row: u32, last_col: u32) -> CellRange {
    CellRange { first_row, first_col, last_row, last_col }
}

#[test]
fn f_core_06_computes_offsets_with_hidden_lines_and_defaults_beyond_the_data() {
    // Ported: packages/core/test/features/grid-view.test.ts "[F-CORE-06] computes offsets with hidden lines and defaults beyond the data"
    let m = metrics();
    assert_eq!(m.col_x(2), 50.0);
    assert_eq!(m.col_x(3), 110.0);
    assert_eq!(m.col_x(10), 110.0 + 7.0 * 64.0);
    assert_eq!(m.row_y(5), 100.0);
}

#[test]
fn f_sheet_03_spans_merges_from_the_anchor_and_empties_covered_cells() {
    // Ported: packages/core/test/features/grid-view.test.ts "[F-SHEET-03] spans merges from the anchor and empties covered cells"
    let m = metrics();
    assert_eq!(m.cell_rect(1, 0), RectCss { x: 0.0, y: 20.0, w: 110.0, h: 20.0 });
    assert_eq!(m.cell_rect(1, 2).w, 0.0);
    assert_eq!(m.hit_test(&VIEW, 90.0, 25.0), Some((1, 0)));
}

#[test]
fn f_sheet_03_keeps_frozen_strips_pinned_while_the_body_scrolls() {
    // Ported: packages/core/test/features/grid-view.test.ts "[F-SHEET-03] keeps frozen strips pinned while the body scrolls"
    let m = metrics();
    let v = GridViewport { scroll_x_css: 1000.0, scroll_y_css: 1000.0, ..VIEW };
    assert!(m.visible_range(&v).first_row > 1);
    let strips = m.frozen_ranges(&v);
    assert_eq!(strips.len(), 3);
    assert_eq!(strips[2], range(0, 0, 0, 0));
    // A click inside the frozen column ignores the horizontal scroll
    assert_eq!(m.hit_test(&v, 10.0, 10.0), Some((0, 0)));
}

#[test]
fn f_core_06_caps_fetch_windows_at_max_cell_window() {
    // Ported: packages/core/test/features/grid-view.test.ts "[F-CORE-06] caps fetch windows at maxCellWindow"
    let w = plan_grid_window(range(0, 0, 999, 99), 50, 10, 10_000);
    let area = u64::from(w.last_row - w.first_row + 1) * u64::from(w.last_col - w.first_col + 1);
    assert!(area <= 10_000);
    // The margin is dropped and whole rows of 100 columns remain
    assert_eq!(w, range(0, 0, 99, 99));
}

#[test]
fn f_core_06_labels_and_references() {
    // Ported: packages/core/test/features/grid-view.test.ts "[F-CORE-06] labels and references"
    assert_eq!([0, 25, 26, 701, 16383].map(col_label), ["A", "Z", "AA", "ZZ", "XFD"]);
    assert_eq!(parse_a1("$B$3"), Some((2, 1)));
    assert_eq!(parse_a1("A0"), None);
    assert_eq!(parse_a1("XFE1"), None);
    assert_eq!(a1(0, 27), "AB1");
    assert_eq!(parse_range_ref("C5:A1"), Some(range(0, 0, 4, 2)));
}

#[test]
fn f_sheet_03_overflow_hashes_and_general_alignment_follow_excel() {
    // Ported: packages/core/test/features/grid-view.test.ts "[F-SHEET-03] overflow, hashes and general alignment follow Excel"
    // 50 + 0 (hidden) + 60 = 110 < 150, so the default-width column 3 is borrowed too
    assert_eq!(overflow_columns(&metrics(), 0, 0, 150.0, |_, c| c > 0), 3);
    let number = cell(0, 0, "123", true);
    assert!(should_show_hashes(&number, 80.0, 50.0));
    assert_eq!(effective_align(&number, "general"), HorizontalAlign::Right);
    assert_eq!(effective_align(&cell(0, 0, "TRUE", false), "general"), HorizontalAlign::Center);
}

#[test]
fn f_core_06_converts_units_in_one_place() {
    // Ported: packages/core/test/features/grid-view.test.ts "[F-CORE-06] converts units in one place"
    assert_eq!(row_pt_to_css(15.0), 20.0);
    assert_eq!(default_col_css(8.0), 64.0);
}

#[test]
fn f_core_07_copies_ranges_as_tsv_without_breaking_the_structure() {
    // Ported: packages/core/test/features/grid-view.test.ts "[F-CORE-07] copies ranges as TSV without breaking the structure"
    let cells = [cell(0, 0, "a", false), cell(1, 1, "b\tc", false)];
    assert_eq!(to_tsv(&cells, range(0, 0, 1, 1)), "a\t\n\tb c");
}

#[test]
fn f_core_06_shows_a_cells_text_whole_up_to_excels_own_per_cell_limit() {
    // Ported: packages/core/test/features/grid-view.test.ts "[F-CORE-06] shows a cell's text whole, up to Excel's own per-cell limit"
    let longest = "x".repeat(MAX_FORMULA_CHARS);
    assert_eq!(MAX_FORMULA_CHARS, 32_767);
    assert_eq!(clip_formula_text(&longest), longest);
    for text in ["=SUM(A1:A9)", "line 1\nline 2", ""] {
        assert_eq!(clip_formula_text(text), text);
    }
}

#[test]
fn f_core_06_cuts_a_crafted_oversized_text_at_the_cap_and_never_inside_an_emoji() {
    // Ported: packages/core/test/features/grid-view.test.ts "[F-CORE-06] cuts a crafted oversized text at the cap and never inside an emoji"
    assert_eq!(clip_formula_text(&"y".repeat(MAX_FORMULA_CHARS + 500)).len(), MAX_FORMULA_CHARS);
    // Regression guard: an emoji (two UTF-16 units) that straddles the cap is left out whole
    let straddling = format!("{}😀tail", "z".repeat(MAX_FORMULA_CHARS - 1));
    assert_eq!(clip_formula_text(&straddling), "z".repeat(MAX_FORMULA_CHARS - 1));
}
