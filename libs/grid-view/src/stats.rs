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
    bytes.iter().take_while(|b| b.is_ascii_digit() || (commas && **b == b',')).count()
}

/// The first number of a text: its value without the sign. `$SRC` pattern
/// `(\d[\d,]*\.?\d*|\.\d+)(?:[eE]([+-]?\d+))?`.
fn first_number(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    // The match starts at the first digit, or at a point followed by a digit
    let start = (0..bytes.len()).find(|&i| {
        let next_is_digit = bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
        bytes.get(i).is_some_and(u8::is_ascii_digit) || (bytes.get(i) == Some(&b'.') && next_is_digit)
    })?;
    let rest = bytes.get(start..)?;
    // Integer part with thousands commas, then an optional point and decimals
    let mut end = digits(rest, rest.first() != Some(&b'.'));
    if rest.get(end) == Some(&b'.') {
        end += 1 + digits(rest.get(end + 1..)?, false);
    }
    let mantissa: String = text.get(start..start + end)?.chars().filter(|c| *c != ',').collect();
    let base: f64 = mantissa.parse().ok()?;
    // An exponent counts only when digits follow the "e" and its optional sign
    let tail = text.get(start + end..)?;
    let Some(after_e) = tail.strip_prefix(['e', 'E']) else { return Some(base) };
    let sign_len = usize::from(after_e.starts_with(['+', '-']));
    let count = digits(after_e.as_bytes().get(sign_len..)?, false);
    if count == 0 {
        return Some(base);
    }
    // A huge exponent reads as infinity, which the caller refuses
    let exponent: f64 = after_e.get(..sign_len + count)?.parse().ok()?;
    Some(base * libm::pow(10.0, exponent))
}

/// A formatted number ("1,200.50", "$5", "(3)", "-7", "12%") → its displayed value; `None` for text.
#[must_use]
pub fn parse_display_number(text: &str) -> Option<f64> {
    // 1. Find the number; text without digits is none
    let trimmed = text.trim_matches(is_js_space);
    let value = first_number(trimmed).filter(|v| v.is_finite())?;
    // 2. Negative with a leading minus, a trailing minus or accounting parentheses on one line
    let in_parentheses =
        trimmed.starts_with('(') && trimmed.ends_with(')') && !trimmed.contains(['\n', '\r', '\u{2028}', '\u{2029}']);
    let negative = trimmed.starts_with('-') || trimmed.ends_with('-') || in_parentheses;
    Some(if negative { -value } else { value })
}

/// Statistics over the cells of a selection; only cells the engine flags numeric feed sum and average.
#[must_use]
pub fn quick_stats(cells: &[CellView]) -> QuickStats {
    let mut stats = QuickStats::default();
    for cell in cells {
        // An empty display text is an empty cell, which Excel's Count ignores
        if cell.text.is_empty() && cell.error.is_none() {
            continue;
        }
        stats.count += 1;
        // Text that looks numeric stays text
        let number = if cell.numeric { parse_display_number(&cell.text) } else { None };
        if let Some(n) = number {
            stats.numeric_count += 1;
            stats.sum += n;
        }
    }
    // No numbers, no mean
    stats.average = (stats.numeric_count > 0).then(|| stats.sum / stats.numeric_count as f64);
    stats
}
