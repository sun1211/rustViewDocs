//! Invalid input, boundaries and the behaviours the ported cases do not reach. Expected values from `$SRC`
//! `features/{grid-view,draw}` and `viewer-ui/sheet-selection.ts`.

use vd_contracts::{CellRange, CellView, DrawCrop, DrawItem, DrawXform, Drawing, Freeze, RectCss, SheetGeometry};
use vd_grid_view::copy::to_tsv;
use vd_grid_view::draw::{cropped_image_rect, safe_drawing};
use vd_grid_view::metrics::{GridMetrics, GridViewport};
use vd_grid_view::selection::{
    CellAddress, MoveKey, extend_selection, focus_cell, move_cell, scroll_to_reveal, select_cell,
};
use vd_grid_view::stats::{QuickStats, parse_display_number, quick_stats};
use vd_grid_view::text_layout::{HorizontalAlign, effective_align, overflow_columns, should_show_hashes};
use vd_grid_view::units::{col_chars_to_css, emu_to_css};
use vd_grid_view::window::plan_grid_window;

fn geometry() -> SheetGeometry {
    // An empty sheet with headings: every line has the default size
    // Each test overrides what it is about
    SheetGeometry {
        col_widths_css: vec![],
        row_heights_css: vec![],
        default_col_width_css: 64.0,
        default_row_height_css: 20.0,
        hidden_cols: vec![],
        hidden_rows: vec![],
        freeze: None,
        merges: vec![],
        // The display flags a viewer starts with
        show_gridlines: true,
        show_headings: true,
        right_to_left: false,
        zoom: 1.0,
        used_rows: 0,
        used_cols: 0,
    }
}

fn range(first_row: u32, first_col: u32, last_row: u32, last_col: u32) -> CellRange {
    CellRange { first_row, first_col, last_row, last_col }
}

fn cell(row: u32, col: u32, text: &str, numeric: bool) -> CellView {
    CellView { row, col, text: text.into(), numeric, color: None, style_id: 0, cf: None, error: None }
}

fn at(row: u32, col: u32) -> CellAddress {
    CellAddress { row, col }
}

#[test]
fn headings_take_room_only_when_shown() {
    // Hidden headings give the whole viewport to the cells
    let v = GridViewport { width_css: 300.0, height_css: 200.0, ..GridViewport::default() };
    let shown = GridMetrics::new(geometry());
    // Over the row numbers or the column letters there is no cell
    assert_eq!(shown.hit_test(&v, 45.0, 30.0), None);
    assert_eq!(shown.hit_test(&v, 50.0, 19.0), None);
    assert_eq!(shown.hit_test(&v, 46.0, 20.0), Some((0, 0)));
    let hidden = GridMetrics::new(SheetGeometry { show_headings: false, ..geometry() });
    assert_eq!(hidden.hit_test(&v, 0.0, 0.0), Some((0, 0)));
}

#[test]
fn a_merge_over_the_whole_grid_is_found_without_an_index() {
    // Boundary: far above the 4096-cell index limit
    let all = range(0, 0, 1_048_575, 16_383);
    let m = GridMetrics::new(SheetGeometry { merges: vec![all], ..geometry() });
    assert_eq!(m.merge_at(500_000, 9_000), Some(all));
    assert_eq!(m.cell_rect(0, 0), RectCss { x: 0.0, y: 0.0, w: 16_384.0 * 64.0, h: 1_048_576.0 * 20.0 });
}

#[test]
fn hostile_geometry_keeps_ranges_inside_the_grid() {
    // Zero default width, freezes and used counts at u32::MAX, endless scroll
    // Nothing may index outside the grid or overflow
    let g = SheetGeometry {
        default_col_width_css: 0.0,
        freeze: Some(Freeze { rows: u32::MAX, cols: u32::MAX }),
        used_rows: u32::MAX,
        used_cols: u32::MAX,
        ..geometry()
    };
    let m = GridMetrics::new(g);
    let v = GridViewport { scroll_x_css: f64::MAX, scroll_y_css: f64::MAX, width_css: 100.0, height_css: 100.0 };
    let r = m.visible_range(&v);
    assert!(r.last_row < 1_048_576 && r.last_col < 16_384);
    assert_eq!((m.freeze_rows(), m.freeze_cols()), (1_048_576, 16_384));
}

#[test]
fn the_content_reaches_past_the_used_area_by_the_margin() {
    let m = GridMetrics::new(SheetGeometry { used_rows: 3, used_cols: 2, ..geometry() });
    assert_eq!(m.content_size(20, 5), (7.0 * 64.0, 23.0 * 20.0));
}

#[test]
fn a_window_takes_its_margin_when_it_fits_exactly() {
    // 12 rows × 6 columns = 72 cells
    assert_eq!(plan_grid_window(range(1, 1, 10, 4), 1, 1, 72), range(0, 0, 11, 5));
    assert_eq!(plan_grid_window(range(1, 1, 10, 4), 1, 1, 71), range(1, 1, 10, 4));
    // A cap below one row still keeps one row
    assert_eq!(plan_grid_window(range(1, 1, 10, 4), 1, 1, 1), range(1, 1, 1, 4));
}

#[test]
fn copying_an_inverted_or_oversized_range_gives_nothing() {
    let cells = [cell(0, 0, "a", false)];
    assert_eq!(to_tsv(&cells, range(1, 0, 0, 0)), "");
    // 5,000,001 cells: one past the cap
    assert_eq!(to_tsv(&cells, range(0, 0, 5_000_000, 0)), "");
    assert_eq!(to_tsv(&[cell(0, 0, "a\r\n\tb", false)], range(0, 0, 0, 0)), "a b");
}

#[test]
fn display_numbers_read_like_excel_shows_them() {
    // Thousands, currency, accounting, minus on either side, percent, exponent
    // A bare "e" or "e+" is not an exponent
    // Text without a finite number is no number
    for (text, value) in [
        ("1,200.50", 1200.5),
        ("$5", 5.0),
        ("(3)", -3.0),
        ("-7", -7.0),
        ("7-", -7.0),
        ("12%", 12.0),
        ("1e3", 1000.0),
        ("2E-1", 0.2),
        (".5", 0.5),
        ("12.", 12.0),
        ("3e+", 3.0),
    ] {
        assert_eq!(parse_display_number(text), Some(value), "{text}");
    }
    for text in ["", "abc", "-", "1e999"] {
        assert_eq!(parse_display_number(text), None, "{text}");
    }
}

#[test]
fn quick_stats_count_content_and_add_only_flagged_numbers() {
    // An error cell counts although its text is empty
    let error = CellView { error: Some("#REF!".into()), ..cell(0, 4, "", false) };
    let cells = [cell(0, 0, "2", true), cell(0, 1, "4", true), cell(0, 2, "9", false), cell(0, 3, "", false), error];
    assert_eq!(quick_stats(&cells), QuickStats { count: 4, numeric_count: 2, sum: 6.0, average: Some(3.0) });
    assert_eq!(quick_stats(&[]), QuickStats { count: 0, numeric_count: 0, sum: 0.0, average: None });
}

#[test]
fn explicit_alignment_wins_and_errors_centre() {
    // The style first, then the type of the value
    let number = cell(0, 0, "1", true);
    assert_eq!(effective_align(&number, "left"), HorizontalAlign::Left);
    assert_eq!(effective_align(&number, "distributed"), HorizontalAlign::Center);
    assert_eq!(effective_align(&cell(0, 0, "x", false), "right"), HorizontalAlign::Right);
    assert_eq!(effective_align(&cell(0, 0, "x", false), "general"), HorizontalAlign::Left);
    let error = CellView { error: Some("#REF!".into()), ..cell(0, 0, "#REF!", false) };
    assert_eq!(effective_align(&error, "general"), HorizontalAlign::Center);
    // A number that fits exactly is shown, and text never turns into hashes
    assert!(!should_show_hashes(&number, 50.0, 50.0));
    assert!(!should_show_hashes(&cell(0, 0, "x", false), 80.0, 50.0));
}

#[test]
fn text_overflow_stops_at_a_filled_cell_and_at_the_last_column() {
    // A text that fits borrows nothing
    let m = GridMetrics::new(geometry());
    assert_eq!(overflow_columns(&m, 0, 0, 500.0, |_, c| c < 2), 1);
    assert_eq!(overflow_columns(&m, 0, 16_383, 500.0, |_, _| true), 0);
    assert_eq!(overflow_columns(&m, 0, 0, 64.0, |_, _| true), 0);
}

#[test]
fn a_selection_extends_from_its_anchor_in_any_direction() {
    // Up and to the right of the anchor; the anchor stays active
    let start = select_cell(at(2, 2));
    assert_eq!(start.range, range(2, 2, 2, 2));
    assert_eq!(focus_cell(&start), at(2, 2));
    let extended = extend_selection(&start, at(0, 3));
    assert_eq!((extended.active, extended.range), (at(2, 2), range(0, 2, 2, 3)));
    assert_eq!(focus_cell(&extended), at(0, 3));
}

#[test]
fn moves_stay_inside_the_used_area() {
    // 5 used rows, 4 used columns, 10 rows to a page
    let go = |from, key| move_cell(from, key, 10, 5, 4);
    assert_eq!(go(at(0, 0), MoveKey::ArrowUp), at(0, 0));
    assert_eq!(go(at(0, 0), MoveKey::ArrowLeft), at(0, 0));
    assert_eq!(go(at(1, 1), MoveKey::ArrowDown), at(2, 1));
    assert_eq!(go(at(1, 3), MoveKey::ArrowRight), at(1, 3));
    assert_eq!(go(at(1, 1), MoveKey::PageDown), at(4, 1));
    assert_eq!(go(at(4, 1), MoveKey::PageUp), at(0, 1));
    assert_eq!(go(at(2, 2), MoveKey::Home), at(2, 0));
    assert_eq!(go(at(2, 2), MoveKey::End), at(2, 3));
    // An empty sheet has one cell to stand on
    assert_eq!(move_cell(at(0, 0), MoveKey::ArrowDown, 10, 0, 0), at(0, 0));
}

#[test]
fn revealing_a_cell_scrolls_the_least_and_leaves_frozen_cells_alone() {
    let m = GridMetrics::new(SheetGeometry { freeze: Some(Freeze { rows: 1, cols: 1 }), ..geometry() });
    // Body: 46 + 64 of 366 px leaves 256 across, 20 + 20 of 140 px leaves 100 down
    let view = (366.0, 140.0);
    assert_eq!(scroll_to_reveal(&m, at(10, 10), (0.0, 0.0), view), (10.0 * 64.0 - 256.0, 10.0 * 20.0 - 100.0));
    assert_eq!(scroll_to_reveal(&m, at(1, 1), (500.0, 500.0), view), (0.0, 0.0));
    assert_eq!(scroll_to_reveal(&m, at(0, 0), (500.0, 500.0), view), (500.0, 500.0));
}

#[test]
fn units_round_as_excel_and_the_drawing_layer_expect() {
    // 8.5 × 7 = 59.5 rounds up
    assert_eq!(col_chars_to_css(8.5), 60.0);
    assert_eq!(col_chars_to_css(8.43), 59.0);
    assert_eq!(emu_to_css(19_050.0), 2.0);
}

#[test]
fn hostile_numbers_and_colours_are_neutralised_in_every_primitive() {
    // NaN and infinite positions, a named colour, a two-digit colour
    // An empty transform and a zero radius mean none
    // A stroke without a width gets 1
    // Unusable fills are dropped; an unusable line colour becomes black
    let items = vec![
        DrawItem::Rect {
            x: f64::NAN,
            y: f64::INFINITY,
            w: 2.0,
            h: 3.0,
            fill: Some("red".into()),
            stroke: Some("#112233".into()),
            stroke_width: None,
            radius: Some(0.0),
            dash: true,
            xf: Some(DrawXform::default()),
        },
        DrawItem::Line { x1: 0.0, y1: 0.0, x2: f64::NAN, y2: 1.0, color: "#12".into(), width: 2.0, dash: false },
    ];
    let safe = safe_drawing(&Drawing { width: f64::NAN, height: 10.0, items });
    assert_eq!((safe.width, safe.height), (0.0, 10.0));
    let expected = [
        DrawItem::Rect {
            x: 0.0,
            y: 0.0,
            w: 2.0,
            h: 3.0,
            fill: None,
            stroke: Some("#112233".into()),
            stroke_width: Some(1.0),
            radius: None,
            dash: true,
            xf: None,
        },
        DrawItem::Line { x1: 0.0, y1: 0.0, x2: 0.0, y2: 1.0, color: "#000".into(), width: 2.0, dash: false },
    ];
    assert_eq!(safe.items, expected);
}

#[test]
fn a_crop_enlarges_the_picture_so_the_kept_part_fills_the_box() {
    let target = RectCss { x: 0.0, y: 0.0, w: 100.0, h: 50.0 };
    let half = DrawCrop { l: 0.25, t: 0.0, r: 0.25, b: 0.0 };
    assert_eq!(cropped_image_rect(target, half), RectCss { x: -50.0, y: 0.0, w: 200.0, h: 50.0 });
    // Nothing kept: the enlargement stops at 100 times
    let all = DrawCrop { l: 1.0, t: 0.0, r: 1.0, b: 0.0 };
    assert_eq!(cropped_image_rect(target, all).w, 10_000.0);
}

#[test]
fn a_hidden_line_past_the_explicit_sizes_has_no_size() {
    let m = GridMetrics::new(SheetGeometry { hidden_cols: vec![10], hidden_rows: vec![7], ..geometry() });
    // `$SRC` `Axis.size`: hidden wins over the default also where the file gives no size
    assert_eq!((m.col_w(10), m.col_w(9)), (0.0, 64.0));
    assert_eq!((m.row_h(7), m.row_h(8)), (0.0, 20.0));
}

#[test]
fn a_point_exactly_between_two_cells_belongs_to_the_next_one() {
    // Lines with sizes of their own go through the prefix sums, not the default-size division
    let g = SheetGeometry {
        col_widths_css: vec![50.0, 30.0, 40.0],
        row_heights_css: vec![10.0, 25.0, 15.0],
        show_headings: false,
        ..geometry()
    };
    let m = GridMetrics::new(g);
    let v = GridViewport { width_css: 300.0, height_css: 200.0, ..GridViewport::default() };
    // Column 1 starts at 50 and row 1 at 10; just before them is still line 0
    assert_eq!(m.hit_test(&v, 49.9, 9.9), Some((0, 0)));
    assert_eq!(m.hit_test(&v, 50.0, 10.0), Some((1, 1)));
    assert_eq!(m.hit_test(&v, 80.0, 35.0), Some((2, 2)));
}

#[test]
fn merges_reach_into_a_range_from_every_side_whatever_their_size() {
    let merge = |first_row, first_col, last_row, last_col| CellRange { first_row, first_col, last_row, last_col };
    // Above, a whole column, inside, and two that end just before the range
    let merges = vec![
        merge(0, 5, 10, 5),
        merge(0, 7, 1_048_575, 7),
        merge(12, 6, 13, 6),
        merge(0, 0, 9, 20),
        merge(10, 0, 20, 4),
    ];
    let metrics = GridMetrics::new(SheetGeometry { merges: merges.clone(), ..geometry() });
    let found: Vec<CellRange> = metrics.merges_in(merge(10, 5, 20, 8)).collect();
    assert_eq!(found, merges[..3]);
    // The whole column is too large for the index, and is found by its cells all the same
    assert_eq!(metrics.merge_at(500_000, 7), Some(merges[1]));
    assert_eq!(metrics.merge_at(500_000, 8), None);
}
