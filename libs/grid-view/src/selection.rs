//! Cell selection: moving the active cell, extending ranges and scrolling into view (`$SRC`
//! `viewer-ui/sheet-selection.ts`).

use crate::metrics::GridMetrics;
use vd_contracts::CellRange;
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS};

/// A cell address, from 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellAddress {
    pub row: u32,
    pub col: u32,
}

/// The active cell and the range it was extended to; the range always holds the active cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SheetSelection {
    pub active: CellAddress,
    pub range: CellRange,
}

/// Keys that move the active cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveKey {
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    PageUp,
    PageDown,
    Home,
    End,
}

/// A selection of one cell.
#[must_use]
pub fn select_cell(cell: CellAddress) -> SheetSelection {
    todo!()
}

/// The moving end: the corner of the range opposite the active cell.
#[must_use]
pub fn focus_cell(selection: &SheetSelection) -> CellAddress {
    todo!()
}

/// Extends from the anchor to `to` (shift+click, drag, shift+arrow); the anchor stays the active cell.
#[must_use]
pub fn extend_selection(selection: &SheetSelection, to: CellAddress) -> SheetSelection {
    todo!()
}

/// The cell one move away, inside the used area. Page keys jump `page_rows`; Home goes to column A.
#[must_use]
pub fn move_cell(from: CellAddress, key: MoveKey, page_rows: u32, used_rows: u32, used_cols: u32) -> CellAddress {
    todo!()
}

/// Scroll offsets (x, y) that bring a cell into view with the smallest movement.
#[must_use]
pub fn scroll_to_reveal(
    metrics: &GridMetrics,
    cell: CellAddress,
    scroll: (f64, f64),
    viewport: (f64, f64),
) -> (f64, f64) {
    todo!()
}
