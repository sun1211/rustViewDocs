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
    let input = text.trim_matches(is_js_space);
    if input.is_empty() {
        return None;
    }
    // A qualified reference names its sheet; a plain one stays on the current sheet
    let (sheet, reference) = match parse_sheet_location(input) {
        Some(qualified) => {
            // Sheet names compare without case
            let wanted = qualified.sheet.to_lowercase();
            (sheet_names.iter().position(|n| n.to_lowercase() == wanted)?, qualified.reference)
        }
        None => (current_sheet, input.to_owned()),
    };
    // Zero-based row and column
    let (row, col) = parse_a1(&reference)?;
    Some(CellLocation { sheet, row, col })
}
