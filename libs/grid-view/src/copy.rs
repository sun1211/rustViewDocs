//! Copy a cell range as tab-separated text (`$SRC` `grid-view/copy.ts`).

use vd_contracts::{CellRange, CellView};
use vd_doc_rules::a1::{range_area, range_contains};

/// Cells one copy may cover, so a whole-sheet selection cannot allocate without bound.
pub const MAX_COPY_CELLS: u64 = 5_000_000;

/// A cell's text with each run of tabs and line breaks as one space: they would break the TSV structure.
fn flatten(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    // A run is several separators in a row
    let mut in_run = false;
    // Only the first separator of a run writes the space
    for c in text.chars() {
        let is_break = matches!(c, '\t' | '\r' | '\n');
        if !is_break {
            out.push(c);
        } else if !in_run {
            out.push(' ');
        }
        in_run = is_break;
    }
    out
}

/// Range → TSV of the display texts; empty cells are empty fields.
#[must_use]
pub fn to_tsv(cells: &[CellView], range: CellRange) -> String {
    // Guard: an empty (inverted) or oversized selection copies nothing
    let area = range_area(&range);
    if area == 0 || area > MAX_COPY_CELLS {
        return String::new();
    }
    // Both fit: their product is at most the cap checked above
    let cols = (range.last_col - range.first_col) as usize + 1;
    let mut grid = vec![String::new(); area as usize];
    // The window may hold cells outside the copied range
    for cell in cells.iter().filter(|c| range_contains(&range, c.row, c.col)) {
        let at = (cell.row - range.first_row) as usize * cols + (cell.col - range.first_col) as usize;
        if let Some(slot) = grid.get_mut(at) {
            *slot = flatten(&cell.text);
        }
    }
    grid.chunks(cols).map(|row| row.join("\t")).collect::<Vec<_>>().join("\n")
}
