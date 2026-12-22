//! Prefix sums, visible window, frozen panes, merges and hit testing (`$SRC` `grid-view/metrics.ts`). All positions
//! are CSS px from the sheet origin.

use std::collections::{HashMap, HashSet};
use vd_contracts::{CellRange, RectCss, SheetGeometry};
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS, range_area, range_contains};

/// Width of the row numbers when headings are shown.
pub const ROW_HEADER_WIDTH_CSS: f64 = 46.0;
/// Height of the column letters when headings are shown.
pub const COL_HEADER_HEIGHT_CSS: f64 = 20.0;
/// Empty rows after the used area that can be scrolled to.
pub const EXTRA_ROWS: u32 = 20;
/// Empty columns after the used area that can be scrolled to.
pub const EXTRA_COLS: u32 = 5;

/// A merge above this many cells is not indexed per cell.
const MAX_INDEXED_MERGE_CELLS: u64 = 4096;
/// Cells indexed over all merges; many small hostile merges must not allocate without bound.
const MAX_INDEXED_CELLS: usize = 1 << 20;

/// One axis (rows or columns) with prefix sums over its explicit sizes.
struct Axis {
    sizes: Vec<f64>,
    default_size: f64,
    hidden: HashSet<u32>,
    /// `prefix[i]` is the start of line `i`; one longer than `sizes`.
    prefix: Vec<f64>,
}

impl Axis {
    fn new(explicit: &[f32], default_size: f64, hidden: &[u32]) -> Self {
        todo!()
    }

    /// Size of one line.
    fn size(&self, index: u32) -> f64 {
        todo!()
    }

    /// Start offset of a line.
    fn offset(&self, index: u32) -> f64 {
        todo!()
    }

    /// Lines with an explicit size.
    fn count(&self) -> u32 {
        todo!()
    }

    /// Where the explicit data ends.
    fn end(&self) -> f64 {
        todo!()
    }

    /// The line whose span holds `pos` (hidden lines are skipped), never past `max - 1`.
    fn at(&self, pos: f64, max: u32) -> u32 {
        todo!()
    }
}

/// Scroll position and viewport size in CSS px.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GridViewport {
    pub scroll_x_css: f64,
    pub scroll_y_css: f64,
    pub width_css: f64,
    pub height_css: f64,
}

/// Geometry helper built once per sheet geometry.
pub struct GridMetrics {
    geometry: SheetGeometry,
    cols: Axis,
    rows: Axis,
    row_header_width_css: f64,
    col_header_height_css: f64,
    freeze_rows: u32,
    freeze_cols: u32,
    /// Cell key → index into the merges.
    merge_index: HashMap<u64, usize>,
}

/// One number per cell.
fn cell_key(row: u32, col: u32) -> u64 {
    todo!()
}

/// Indexes the small merges per cell. A merge like A1:XFD1048576 is left to the list scan.
fn index_merges(merges: &[CellRange]) -> HashMap<u64, usize> {
    todo!()
}

impl GridMetrics {
    /// With the standard heading sizes.
    #[must_use]
    pub fn new(geometry: SheetGeometry) -> Self {
        todo!()
    }

    #[must_use]
    pub fn with_headers(geometry: SheetGeometry, row_header_width_css: f64, col_header_height_css: f64) -> Self {
        todo!()
    }

    #[must_use]
    pub fn geometry(&self) -> &SheetGeometry {
        todo!()
    }

    /// Width of the row numbers (0 without headings).
    #[must_use]
    pub fn row_header_width_css(&self) -> f64 {
        todo!()
    }

    /// Height of the column letters (0 without headings).
    #[must_use]
    pub fn col_header_height_css(&self) -> f64 {
        todo!()
    }

    /// Frozen rows (0 when not frozen).
    #[must_use]
    pub fn freeze_rows(&self) -> u32 {
        todo!()
    }

    /// Frozen columns (0 when not frozen).
    #[must_use]
    pub fn freeze_cols(&self) -> u32 {
        todo!()
    }

    /// Column start.
    #[must_use]
    pub fn col_x(&self, col: u32) -> f64 {
        todo!()
    }

    /// Row start.
    #[must_use]
    pub fn row_y(&self, row: u32) -> f64 {
        todo!()
    }

    /// Column width (0 when hidden).
    #[must_use]
    pub fn col_w(&self, col: u32) -> f64 {
        todo!()
    }

    /// Row height (0 when hidden).
    #[must_use]
    pub fn row_h(&self, row: u32) -> f64 {
        todo!()
    }

    /// The merge that holds a cell.
    #[must_use]
    pub fn merge_at(&self, row: u32, col: u32) -> Option<CellRange> {
        todo!()
    }

    /// A cell's rectangle: a merge anchor spans the whole merge, the other cells of a merge are empty.
    #[must_use]
    pub fn cell_rect(&self, row: u32, col: u32) -> RectCss {
        todo!()
    }

    /// Cells of the scrollable body in the viewport (the frozen strips come from [`Self::frozen_ranges`]).
    #[must_use]
    pub fn visible_range(&self, v: &GridViewport) -> CellRange {
        todo!()
    }

    /// The frozen strips of the viewport: top rows, left columns and the fixed corner.
    #[must_use]
    pub fn frozen_ranges(&self, v: &GridViewport) -> Vec<CellRange> {
        todo!()
    }

    /// The (row, column) under a viewport point, `None` over the headings. A merge resolves to its anchor.
    #[must_use]
    pub fn hit_test(&self, v: &GridViewport, x_css: f64, y_css: f64) -> Option<(u32, u32)> {
        todo!()
    }

    /// Scrollable content size (width, height): the used area plus a margin of empty lines.
    #[must_use]
    pub fn content_size(&self, extra_rows: u32, extra_cols: u32) -> (f64, f64) {
        todo!()
    }
}
