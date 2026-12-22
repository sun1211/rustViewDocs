//! The text the formula bar shows for a cell (`$SRC` `grid-view/formula-text.ts`).

/// Most UTF-16 units shown: Excel's per-cell limit, so a real workbook is never cut.
pub const MAX_FORMULA_CHARS: usize = 32_767;

/// The text cut at the cap, never inside a character made of two UTF-16 units.
#[must_use]
pub fn clip_formula_text(text: &str) -> &str {
    todo!()
}
