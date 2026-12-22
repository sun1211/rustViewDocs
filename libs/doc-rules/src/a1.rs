//! A1 references and column labels (`$SRC` `features/grid-view/labels.ts`).

use vd_contracts::CellRange;

/// Rows of an Excel sheet.
pub const MAX_ROWS: u32 = 1_048_576;
/// Columns of an Excel sheet; XFD is the last.
pub const MAX_COLS: u32 = 16_384;

/// 0-based column index → "A", "Z", "AA", … "XFD".
#[must_use]
pub fn col_label(column: u32) -> String {
    // Bijective base 26 has no zero digit: one is subtracted before each division
    let mut n = u64::from(column).saturating_add(1);
    let mut out = Vec::new();
    while n > 0 {
        let digit = (n.saturating_sub(1) % 26) as u8;
        out.push(char::from(b'A'.saturating_add(digit)));
        n = n.saturating_sub(1) / 26;
    }
    // Digits come out least significant first
    out.iter().rev().collect()
}

/// "AB" → 27; `None` past XFD or for anything but one to three letters.
#[must_use]
pub fn parse_col_label(label: &str) -> Option<u32> {
    // Three letters are enough for the last column, XFD
    if label.is_empty() || label.len() > 3 || !label.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let digit = |b: u8| u32::from(b.to_ascii_uppercase().saturating_sub(b'A')).saturating_add(1);
    let n = label.bytes().fold(0u32, |n, b| n.saturating_mul(26).saturating_add(digit(b)));
    // Bijective numbering starts at 1; columns start at 0
    let column = n.saturating_sub(1);
    (column < MAX_COLS).then_some(column)
}

/// 0-based row and column → "B3".
#[must_use]
pub fn a1(row: u32, column: u32) -> String {
    format!("{}{}", col_label(column), u64::from(row).saturating_add(1))
}

/// "B3" or "$B$3" → (row, column); `None` when malformed or outside the grid.
#[must_use]
pub fn parse_a1(reference: &str) -> Option<(u32, u32)> {
    let text = reference.trim_matches(crate::find::is_js_space);
    let text = text.strip_prefix('$').unwrap_or(text);
    // One to three letters, an optional "$", then one to seven digits and nothing else
    let letters = text.bytes().take_while(u8::is_ascii_alphabetic).count();
    let (label, rest) = text.split_at_checked(letters)?;
    let digits = rest.strip_prefix('$').unwrap_or(rest);
    if digits.is_empty() || digits.len() > 7 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Rows are written from 1 and kept from 0; row 0 does not exist
    let column = parse_col_label(label)?;
    let row = digits.parse::<u32>().ok()?.checked_sub(1)?;
    (row < MAX_ROWS).then_some((row, column))
}

/// "A1:C20" or one cell → a range with the first cell at the top left.
#[must_use]
pub fn parse_range_ref(reference: &str) -> Option<CellRange> {
    // Sheet name prefixes are removed by the callers
    let mut parts = reference.split(':');
    let first = parse_a1(parts.next().unwrap_or_default())?;
    // A single cell is a range of one
    let second = match parts.next() {
        Some(part) if !part.is_empty() => parse_a1(part)?,
        _ => first,
    };
    Some(CellRange {
        first_row: first.0.min(second.0),
        first_col: first.1.min(second.1),
        last_row: first.0.max(second.0),
        last_col: first.1.max(second.1),
    })
}

#[must_use]
pub fn range_contains(range: &CellRange, row: u32, column: u32) -> bool {
    (range.first_row..=range.last_row).contains(&row) && (range.first_col..=range.last_col).contains(&column)
}

/// Number of cells in a range.
#[must_use]
pub fn range_area(range: &CellRange) -> u64 {
    let span = |first: u32, last: u32| u64::from(last).saturating_add(1).saturating_sub(u64::from(first));
    span(range.first_row, range.last_row).saturating_mul(span(range.first_col, range.last_col))
}
