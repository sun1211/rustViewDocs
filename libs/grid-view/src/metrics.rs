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
        let hidden: HashSet<u32> = hidden.iter().copied().collect();
        // A hidden line has no size, so offsets skip it
        let sizes: Vec<f64> = explicit
            .iter()
            .enumerate()
            .map(|(i, &s)| if hidden.contains(&(i as u32)) { 0.0 } else { f64::from(s) })
            .collect();
        // Prefix sums let offsets and lookups use binary search instead of scanning
        let mut prefix = Vec::with_capacity(sizes.len().saturating_add(1));
        let mut at = 0.0;
        prefix.push(at);
        for size in &sizes {
            at += size;
            prefix.push(at);
        }
        Self { sizes, default_size, hidden, prefix }
    }

    /// Size of one line.
    fn size(&self, index: u32) -> f64 {
        // Hidden lines are zero also beyond the explicit sizes
        if self.hidden.contains(&index) {
            return 0.0;
        }
        self.sizes.get(index as usize).copied().unwrap_or(self.default_size)
    }

    /// Start offset of a line.
    fn offset(&self, index: u32) -> f64 {
        // Inside the explicit data a lookup; beyond it every line has the default size
        match self.prefix.get(index as usize) {
            Some(&start) => start,
            None => self.end() + f64::from(index.saturating_sub(self.count())) * self.default_size,
        }
    }

    /// Lines with an explicit size.
    fn count(&self) -> u32 {
        u32::try_from(self.sizes.len()).unwrap_or(u32::MAX)
    }

    /// Where the explicit data ends.
    fn end(&self) -> f64 {
        self.prefix.last().copied().unwrap_or(0.0)
    }

    /// The line whose span holds `pos` (hidden lines are skipped), never past `max - 1`.
    fn at(&self, pos: f64, max: u32) -> u32 {
        let limit = max.saturating_sub(1);
        // Before the sheet is its first line
        if pos <= 0.0 {
            return 0;
        }
        // Past the explicit data: default-sized lines, so divide (`as` clamps what does not fit)
        if pos >= self.end() {
            let beyond = ((pos - self.end()) / self.default_size).floor() as u32;
            return limit.min(self.count().saturating_add(beyond));
        }
        // Binary search for the first line that ends after pos
        let found = self.prefix.partition_point(|&start| start <= pos).saturating_sub(1);
        limit.min(u32::try_from(found).unwrap_or(limit))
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
    /// The merges that are not in the index.
    large_merges: Vec<CellRange>,
}

/// One number per cell.
fn cell_key(row: u32, col: u32) -> u64 {
    u64::from(row) * u64::from(MAX_COLS) + u64::from(col)
}

/// Indexes the small merges per cell. A merge like A1:XFD1048576 is left to a scan, with the others that were left out.
fn index_merges(merges: &[CellRange]) -> (HashMap<u64, usize>, Vec<CellRange>) {
    let (mut index, mut large) = (HashMap::new(), Vec::new());
    // A later merge wins where two overlap, as in `$SRC`
    for (i, m) in merges.iter().enumerate() {
        let area = range_area(m);
        if area > MAX_INDEXED_MERGE_CELLS || index.len().saturating_add(area as usize) > MAX_INDEXED_CELLS {
            large.push(*m);
            continue;
        }
        // An inverted merge has no area and both walks are empty
        for row in m.first_row..=m.last_row {
            for col in m.first_col..=m.last_col {
                index.insert(cell_key(row, col), i);
            }
        }
    }
    (index, large)
}

impl GridMetrics {
    /// With the standard heading sizes.
    #[must_use]
    pub fn new(geometry: SheetGeometry) -> Self {
        Self::with_headers(geometry, ROW_HEADER_WIDTH_CSS, COL_HEADER_HEIGHT_CSS)
    }

    #[must_use]
    pub fn with_headers(geometry: SheetGeometry, row_header_width_css: f64, col_header_height_css: f64) -> Self {
        // Headings take no space when the sheet hides them
        let (header_w, header_h) =
            if geometry.show_headings { (row_header_width_css, col_header_height_css) } else { (0.0, 0.0) };
        let cols = Axis::new(&geometry.col_widths_css, geometry.default_col_width_css, &geometry.hidden_cols);
        let rows = Axis::new(&geometry.row_heights_css, geometry.default_row_height_css, &geometry.hidden_rows);
        // A frozen block from the file never reaches past the grid
        let freeze_rows = geometry.freeze.map_or(0, |f| f.rows.min(MAX_ROWS));
        let freeze_cols = geometry.freeze.map_or(0, |f| f.cols.min(MAX_COLS));
        // Small merges are looked up per cell, large ones by scanning
        let (merge_index, large_merges) = index_merges(&geometry.merges);
        Self {
            geometry,
            cols,
            rows,
            row_header_width_css: header_w,
            col_header_height_css: header_h,
            freeze_rows,
            freeze_cols,
            merge_index,
            large_merges,
        }
    }

    #[must_use]
    pub fn geometry(&self) -> &SheetGeometry {
        &self.geometry
    }

    /// Width of the row numbers (0 without headings).
    #[must_use]
    pub fn row_header_width_css(&self) -> f64 {
        self.row_header_width_css
    }

    /// Height of the column letters (0 without headings).
    #[must_use]
    pub fn col_header_height_css(&self) -> f64 {
        self.col_header_height_css
    }

    /// Frozen rows (0 when not frozen).
    #[must_use]
    pub fn freeze_rows(&self) -> u32 {
        self.freeze_rows
    }

    /// Frozen columns (0 when not frozen).
    #[must_use]
    pub fn freeze_cols(&self) -> u32 {
        self.freeze_cols
    }

    /// Column start.
    #[must_use]
    pub fn col_x(&self, col: u32) -> f64 {
        self.cols.offset(col)
    }

    /// Row start.
    #[must_use]
    pub fn row_y(&self, row: u32) -> f64 {
        self.rows.offset(row)
    }

    /// Column width (0 when hidden).
    #[must_use]
    pub fn col_w(&self, col: u32) -> f64 {
        self.cols.size(col)
    }

    /// Row height (0 when hidden).
    #[must_use]
    pub fn row_h(&self, row: u32) -> f64 {
        self.rows.size(row)
    }

    /// The merge that holds a cell.
    #[must_use]
    pub fn merge_at(&self, row: u32, col: u32) -> Option<CellRange> {
        // Fast path: the per-cell index
        if let Some(hit) = self.merge_index.get(&cell_key(row, col)).and_then(|&i| self.geometry.merges.get(i)) {
            return Some(*hit);
        }
        // Slow path for merges too large to index
        self.large_merges.iter().find(|m| range_contains(m, row, col)).copied()
    }

    /// The merges that reach into a range, also those that begin outside of it.
    pub fn merges_in(&self, range: CellRange) -> impl Iterator<Item = CellRange> + '_ {
        // Of a file with thousands of merges only a few are in view
        let touches = move |m: &&CellRange| {
            let in_rows = m.first_row <= range.last_row && m.last_row >= range.first_row;
            in_rows && m.first_col <= range.last_col && m.last_col >= range.first_col
        };
        self.geometry.merges.iter().filter(touches).copied()
    }

    /// A cell's rectangle: a merge anchor spans the whole merge, the other cells of a merge are empty.
    #[must_use]
    pub fn cell_rect(&self, row: u32, col: u32) -> RectCss {
        let (x, y) = (self.col_x(col), self.row_y(row));
        match self.merge_at(row, col) {
            // Anchor: from its own corner to the end of the merge
            Some(m) if m.first_row == row && m.first_col == col => RectCss {
                x,
                y,
                w: self.col_x(m.last_col.saturating_add(1)) - x,
                h: self.row_y(m.last_row.saturating_add(1)) - y,
            },
            // Covered cell: the anchor draws it
            Some(_) => RectCss { x, y, w: 0.0, h: 0.0 },
            None => RectCss { x, y, w: self.col_w(col), h: self.row_h(row) },
        }
    }

    /// Cells of the scrollable body in the viewport (the frozen strips come from [`Self::frozen_ranges`]).
    #[must_use]
    pub fn visible_range(&self, v: &GridViewport) -> CellRange {
        // Only the unfrozen area scrolls, so the frozen block is taken off the viewport
        let body_w = v.width_css - self.row_header_width_css - self.col_x(self.freeze_cols);
        let body_h = v.height_css - self.col_header_height_css - self.row_y(self.freeze_rows);
        let x0 = self.col_x(self.freeze_cols) + v.scroll_x_css;
        let y0 = self.row_y(self.freeze_rows) + v.scroll_y_css;
        // First and last visible lines by binary search
        CellRange {
            first_row: self.rows.at(y0, MAX_ROWS),
            first_col: self.cols.at(x0, MAX_COLS),
            last_row: self.rows.at(y0 + body_h.max(0.0), MAX_ROWS),
            last_col: self.cols.at(x0 + body_w.max(0.0), MAX_COLS),
        }
    }

    /// The frozen strips of the viewport: top rows, left columns and the fixed corner.
    #[must_use]
    pub fn frozen_ranges(&self, v: &GridViewport) -> Vec<CellRange> {
        let w = self.visible_range(v);
        let mut out = Vec::new();
        // The top strip follows horizontal scroll, the left strip vertical scroll, the corner never scrolls
        let range = |first_row, first_col, last_row, last_col| CellRange { first_row, first_col, last_row, last_col };
        let (rows, cols) = (self.freeze_rows.checked_sub(1), self.freeze_cols.checked_sub(1));
        if let Some(last_row) = rows {
            out.push(range(0, w.first_col, last_row, w.last_col));
        }
        if let Some(last_col) = cols {
            out.push(range(w.first_row, 0, w.last_row, last_col));
        }
        // Both frozen: the corner is its own piece
        if let (Some(last_row), Some(last_col)) = (rows, cols) {
            out.push(range(0, 0, last_row, last_col));
        }
        out
    }

    /// The (row, column) under a viewport point, `None` over the headings. A merge resolves to its anchor.
    #[must_use]
    pub fn hit_test(&self, v: &GridViewport, x_css: f64, y_css: f64) -> Option<(u32, u32)> {
        if x_css < self.row_header_width_css || y_css < self.col_header_height_css {
            return None;
        }
        let (bx, by) = (x_css - self.row_header_width_css, y_css - self.col_header_height_css);
        // Inside the frozen block the scroll offset does not apply
        let x = if bx < self.col_x(self.freeze_cols) { bx } else { bx + v.scroll_x_css };
        let y = if by < self.row_y(self.freeze_rows) { by } else { by + v.scroll_y_css };
        let (row, col) = (self.rows.at(y, MAX_ROWS), self.cols.at(x, MAX_COLS));
        // A click anywhere inside a merge selects its anchor
        Some(self.merge_at(row, col).map_or((row, col), |m| (m.first_row, m.first_col)))
    }

    /// Scrollable content size (width, height): the used area plus a margin of empty lines.
    #[must_use]
    pub fn content_size(&self, extra_rows: u32, extra_cols: u32) -> (f64, f64) {
        // Used counts come from the file, so the sums saturate
        let cols = self.geometry.used_cols.saturating_add(extra_cols);
        let rows = self.geometry.used_rows.saturating_add(extra_rows);
        (self.col_x(cols), self.row_y(rows))
    }
}
