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
    let range = CellRange { first_row: cell.row, first_col: cell.col, last_row: cell.row, last_col: cell.col };
    SheetSelection { active: cell, range }
}

/// The moving end: the corner of the range opposite the active cell.
#[must_use]
pub fn focus_cell(selection: &SheetSelection) -> CellAddress {
    let SheetSelection { active, range } = *selection;
    // The anchor sits on one edge of each axis; the focus is on the other
    CellAddress {
        row: if active.row == range.first_row { range.last_row } else { range.first_row },
        col: if active.col == range.first_col { range.last_col } else { range.first_col },
    }
}

/// Extends from the anchor to `to` (shift+click, drag, shift+arrow); the anchor stays the active cell.
#[must_use]
pub fn extend_selection(selection: &SheetSelection, to: CellAddress) -> SheetSelection {
    let active = selection.active;
    // The range spans anchor and target in any direction
    let range = CellRange {
        first_row: active.row.min(to.row),
        last_row: active.row.max(to.row),
        first_col: active.col.min(to.col),
        last_col: active.col.max(to.col),
    };
    // The active cell does not move
    SheetSelection { active, range }
}

/// The cell one move away, inside the used area. Page keys jump `page_rows`; Home goes to column A.
#[must_use]
pub fn move_cell(from: CellAddress, key: MoveKey, page_rows: u32, used_rows: u32, used_cols: u32) -> CellAddress {
    // A viewer has no reason to wander into the empty rest of the grid
    let max_row = used_rows.min(MAX_ROWS).saturating_sub(1);
    let max_col = used_cols.min(MAX_COLS).saturating_sub(1);
    let row = |r: u32| CellAddress { row: r.min(max_row), col: from.col };
    let col = |c: u32| CellAddress { row: from.row, col: c.min(max_col) };
    // Subtraction saturates at the first line, `min` stops at the last
    match key {
        MoveKey::ArrowUp => row(from.row.saturating_sub(1)),
        MoveKey::ArrowDown => row(from.row.saturating_add(1)),
        MoveKey::ArrowLeft => col(from.col.saturating_sub(1)),
        MoveKey::ArrowRight => col(from.col.saturating_add(1)),
        MoveKey::PageUp => row(from.row.saturating_sub(page_rows)),
        MoveKey::PageDown => row(from.row.saturating_add(page_rows)),
        MoveKey::Home => CellAddress { row: from.row, col: 0 },
        MoveKey::End => CellAddress { row: from.row, col: max_col },
    }
}

/// Scroll offsets (x, y) that bring a cell into view with the smallest movement.
#[must_use]
pub fn scroll_to_reveal(
    metrics: &GridMetrics,
    cell: CellAddress,
    scroll: (f64, f64),
    viewport: (f64, f64),
) -> (f64, f64) {
    let rect = metrics.cell_rect(cell.row, cell.col);
    // The scrolling body starts after the headings and the frozen block
    let frozen_w = metrics.col_x(metrics.freeze_cols());
    let frozen_h = metrics.row_y(metrics.freeze_rows());
    let body_w = viewport.0 - metrics.row_header_width_css() - frozen_w;
    let body_h = viewport.1 - metrics.col_header_height_css() - frozen_h;
    let (mut x, mut y) = scroll;
    // Frozen columns and rows never scroll, so they are never out of view
    if cell.col >= metrics.freeze_cols() {
        let left = rect.x - frozen_w;
        if left < x {
            x = left;
        } else if left + rect.w > x + body_w {
            x = left + rect.w - body_w;
        }
    }
    // The same for rows
    if cell.row >= metrics.freeze_rows() {
        let top = rect.y - frozen_h;
        if top < y {
            y = top;
        } else if top + rect.h > y + body_h {
            y = top + rect.h - body_h;
        }
    }
    (x.max(0.0), y.max(0.0))
}
