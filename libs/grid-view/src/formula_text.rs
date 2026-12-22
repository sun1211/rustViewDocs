//! The text the formula bar shows for a cell (`$SRC` `grid-view/formula-text.ts`).

/// Most UTF-16 units shown: Excel's per-cell limit, so a real workbook is never cut.
pub const MAX_FORMULA_CHARS: usize = 32_767;

/// The text cut at the cap, never inside a character made of two UTF-16 units.
#[must_use]
pub fn clip_formula_text(text: &str) -> &str {
    let mut units = 0usize;
    // Only a crafted file reaches the cap
    for (at, c) in text.char_indices() {
        units += c.len_utf16();
        // The first character that would pass the cap is left out whole
        if units > MAX_FORMULA_CHARS {
            return text.get(..at).unwrap_or_default();
        }
    }
    text
}
