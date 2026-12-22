//! CSV and TSV (`$SRC` `sheet/csv.ts`): RFC 4180 quoting; the delimiter is taken from the first line.

use vd_contracts::{EngineError, SheetSummary, SheetVisibility};
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS};
use vd_engine_base::js;

use super::model::{Cell, Raw, Sheet, SheetModel, Workbook, base_style};
use crate::formats::decode_text::decode_text;

/// The most frequent of comma, tab and semicolon in the first line; a comma on a tie or when there is none.
#[must_use]
pub fn sniff_delimiter(text: &str) -> char {
    // Only the first line is looked at, at most 4 KiB of it
    let line: String = text.chars().take_while(|c| *c != '\n').take(4096).collect();
    // Only a higher count replaces the choice, so the comma wins ties
    let mut best = (',', 0_usize);
    for delimiter in [',', '\t', ';'] {
        let count = line.matches(delimiter).count();
        if count > best.1 {
            best = (delimiter, count);
        }
    }
    best.0
}

/// Calls `row` with each line's fields; `max_cells` bounds the number of fields in the file.
///
/// # Errors
/// A damaged-document error past `max_cells`, as v1.0 reports it.
pub fn parse_delimited(
    text: &str,
    delimiter: char,
    max_cells: u64,
    row: &mut dyn FnMut(usize, &[String]),
) -> Result<(), EngineError> {
    let (mut fields, mut current, mut quoted) = (Vec::new(), String::new(), false);
    let (mut lines, mut cells) = (0_usize, 0_u64);
    // A byte-order mark is not part of the first field
    let mut chars = text.strip_prefix('\u{feff}').unwrap_or(text).chars().peekable();
    while let Some(c) = chars.next() {
        // Inside quotes everything is data; a doubled quote is one quote
        if quoted {
            if c != '"' {
                current.push(c);
            } else if chars.next_if_eq(&'"').is_some() {
                current.push('"');
            } else {
                quoted = false;
            }
        } else if c == '"' && current.is_empty() {
            quoted = true;
        } else if c == delimiter {
            fields.push(std::mem::take(&mut current));
            // A single endless line is stopped too
            if u64::try_from(fields.len()).unwrap_or(u64::MAX) > max_cells {
                return Err(too_many());
            }
        } else if c == '\n' || c == '\r' {
            // CR LF is one break
            if c == '\r' {
                let _ = chars.next_if_eq(&'\n');
            }
            fields.push(std::mem::take(&mut current));
            cells = cells.saturating_add(u64::try_from(fields.len()).unwrap_or(u64::MAX));
            if cells > max_cells {
                return Err(too_many());
            }
            row(lines, &fields);
            lines = lines.saturating_add(1);
            fields.clear();
        } else {
            current.push(c);
        }
    }
    // The last line need not end with a break
    if !current.is_empty() || !fields.is_empty() {
        fields.push(current);
        row(lines, &fields);
    }
    Ok(())
}

fn too_many() -> EngineError {
    EngineError::CorruptDocument { reason: "too many cells".into() }
}

/// A plain decimal or scientific number: no thousands separators, so "1,5" stays text.
fn number(field: &str) -> Option<f64> {
    // The white space of JavaScript: with the byte-order mark, without U+0085
    let trimmed = field.trim_matches(|c: char| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}'));
    let body = trimmed.strip_prefix('-').unwrap_or(trimmed);
    let (mantissa, exponent) = body.split_once(['e', 'E']).map_or((body, None), |(m, e)| (m, Some(e)));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let mantissa_ok = match mantissa.split_once('.') {
        Some(("", fraction)) => digits(fraction),
        Some((whole, fraction)) => digits(whole) && (fraction.is_empty() || digits(fraction)),
        None => digits(mantissa),
    };
    // The exponent has a sign
    let exponent_ok = exponent.is_none_or(|e| digits(e.strip_prefix(['+', '-']).unwrap_or(e)));
    (mantissa_ok && exponent_ok).then(|| js::to_number(trimmed)).filter(|v| v.is_finite())
}

/// Reads delimited text into a one-sheet workbook. `format` is "csv" or "tsv".
///
/// # Errors
/// As [`parse_delimited`].
pub fn read_csv(format: &'static str, bytes: &[u8], max_cells: u64) -> Result<Workbook, EngineError> {
    // Tabs for .tsv, the first line decides for .csv
    let text = decode_text(bytes);
    let delimiter = if format == "tsv" { '\t' } else { sniff_delimiter(&text) };
    let mut model = SheetModel::default();
    parse_delimited(&text, delimiter, max_cells, &mut |line, fields| {
        let Some(row) = u32::try_from(line).ok().filter(|r| *r < MAX_ROWS) else { return };
        for (col, field) in (0..MAX_COLS).zip(fields) {
            if field.is_empty() {
                continue;
            }
            // Numbers are recognised so that they align right and format
            let raw = number(field).map_or_else(|| Raw::Text(field.clone()), Raw::Number);
            model.set(row, col, Cell { raw, ..Cell::default() });
        }
    })?;
    let summary = SheetSummary { name: "Sheet1".to_owned(), visibility: SheetVisibility::Visible, tab_color: None };
    Ok(Workbook::new(format, vec![Sheet::read(summary, model)], vec![base_style()]))
}
