//! "Go to" for cells (`$SRC` `viewer-ui/goto.ts`).

use crate::links::parse_sheet_location;
use vd_doc_rules::a1::parse_a1;
use vd_doc_rules::find::is_js_space;

/// A resolved cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellLocation {
    pub sheet: usize,
    pub row: u32,
    pub col: u32,
}

/// "B7" or "Sheet2!A1" against the sheet names; `None` when it does not name a cell.
#[must_use]
pub fn resolve_cell_location(text: &str, sheet_names: &[&str], current_sheet: usize) -> Option<CellLocation> {
    todo!()
}
