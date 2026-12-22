//! Quick statistics of a selection: sum, average and count (`$SRC` `grid-view/stats.ts`).

use vd_contracts::CellView;
use vd_doc_rules::find::is_js_space;

/// Statistics of a selected range.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct QuickStats {
    /// Cells with content.
    pub count: u64,
    /// Cells that hold a number.
    pub numeric_count: u64,
    pub sum: f64,
    /// Mean of the numeric cells; `None` when there are none.
    pub average: Option<f64>,
}

/// How many ASCII digits start `bytes`, commas included when allowed.
fn digits(bytes: &[u8], commas: bool) -> usize {
    todo!()
}

/// The first number of a text: its value without the sign. `$SRC` pattern
/// `(\d[\d,]*\.?\d*|\.\d+)(?:[eE]([+-]?\d+))?`.
fn first_number(text: &str) -> Option<f64> {
    todo!()
}

/// A formatted number ("1,200.50", "$5", "(3)", "-7", "12%") → its displayed value; `None` for text.
#[must_use]
pub fn parse_display_number(text: &str) -> Option<f64> {
    todo!()
}

/// Statistics over the cells of a selection; only cells the engine flags numeric feed sum and average.
#[must_use]
pub fn quick_stats(cells: &[CellView]) -> QuickStats {
    todo!()
}
