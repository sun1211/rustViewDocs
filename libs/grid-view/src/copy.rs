//! Copy a cell range as tab-separated text (`$SRC` `grid-view/copy.ts`).

use vd_contracts::{CellRange, CellView};
use vd_doc_rules::a1::{range_area, range_contains};

/// Cells one copy may cover, so a whole-sheet selection cannot allocate without bound.
pub const MAX_COPY_CELLS: u64 = 5_000_000;

/// A cell's text with each run of tabs and line breaks as one space: they would break the TSV structure.
fn flatten(text: &str) -> String {
    todo!()
}

/// Range → TSV of the display texts; empty cells are empty fields.
#[must_use]
pub fn to_tsv(cells: &[CellView], range: CellRange) -> String {
    todo!()
}
