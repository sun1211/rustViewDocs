//! OpenDocument spreadsheets (`$SRC` `sheet/ods.ts`): values by type, display text, bounded repeats, merges, sizes,
//! formulas in A1 syntax, hidden sheets and annotations.

use std::collections::{HashMap, HashSet};

use vd_contracts::{EngineError, SheetComment, SheetSummary, SheetVisibility};
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS};
use vd_engine_base::js;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_base::package::xml::{XNode, kid, kids, text_of};

use super::formula::dates::ymd_to_serial;
use super::model::{Cell, Raw, Rng, Sheet, SheetModel, Workbook, base_style};
use crate::formats::odf_units::odf_length;

/// Most copies made of a repeated row or cell with content: repeats often run to the end of the sheet.
const MAX_REPEAT: u32 = 10_000;
/// Cells with content one workbook may expand to: repeated rows of repeated cells multiply.
const MAX_CELLS: u64 = 5_000_000;
/// Comments kept per sheet.
const MAX_COMMENTS: usize = 10_000;

/// A cell address "$A$1" at the start of `text`: its length.
fn cell_length(text: &str) -> Option<usize> {
    // "$", capital letters, "$", digits
    let skip = |s: &str| s.len().saturating_sub(s.strip_prefix('$').unwrap_or(s).len());
    let mut at = skip(text);
    // Column letters are capitals in ODF
    let letters = text.get(at..)?.bytes().take_while(u8::is_ascii_uppercase).count();
    at = at.saturating_add(letters);
    at = at.saturating_add(skip(text.get(at..)?));
    let digits = text.get(at..)?.bytes().take_while(u8::is_ascii_digit).count();
    (letters > 0 && digits > 0).then(|| at.saturating_add(digits))
}

/// "$'Sheet 1'.A1" at the start of `text`: the sheet name, the cell and what follows.
fn address(text: &str) -> Option<(&str, &str, &str)> {
    // The sheet name may be anchored and quoted, or empty
    let text = text.strip_prefix('$').unwrap_or(text);
    let text = text.strip_prefix('\'').unwrap_or(text);
    // The name ends at the dot before the cell
    let name_end = text.find(['.', ']', '\''])?;
    let (name, rest) = text.split_at_checked(name_end)?;
    let rest = rest.strip_prefix('\'').unwrap_or(rest).strip_prefix('.')?;
    let (cell, rest) = rest.split_at_checked(cell_length(rest)?)?;
    Some((name, cell, rest))
}

/// One bracketed reference after its "[": the A1 form and what follows the "]".
fn bracket(text: &str) -> Option<(String, &str)> {
    // A second address makes a range; its sheet name is dropped
    let (sheet, first, rest) = address(text)?;
    let (second, rest) = match rest.strip_prefix(':') {
        Some(more) => {
            let (_, second, rest) = address(more)?;
            (Some(second), rest)
        }
        None => (None, rest),
    };
    let rest = rest.strip_prefix(']')?;
    // An empty sheet name means this sheet
    let prefix = if sheet.is_empty() { String::new() } else { format!("'{sheet}'!") };
    let tail = second.map_or_else(String::new, |s| format!(":{s}"));
    Some((format!("{prefix}{first}{tail}"), rest))
}

/// "of:=SUM([.A1:.B2])" → "SUM(A1:B2)"; "[$Sheet1.A1]" → "'Sheet1'!A1".
#[must_use]
pub fn odf_formula(formula: &str) -> String {
    // The namespace prefix is not part of the formula
    let mut rest = formula.strip_prefix("of:=").or_else(|| formula.strip_prefix('=')).unwrap_or(formula);
    let mut out = String::new();
    // A "[" that starts no reference stays as written
    while let Some((before, after)) = rest.split_once('[') {
        out.push_str(before);
        match bracket(after) {
            Some((reference, tail)) => {
                out.push_str(&reference);
                rest = tail;
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    // ODF separates arguments with ";"
    out.replace(';', ",")
}

/// "PT12H30M15S" as a fraction of a day.
fn time_of_day(value: &str) -> f64 {
    // Anything but a duration is midnight
    let Some((_, mut rest)) = value.split_once("PT") else { return 0.0 };
    let mut seconds = 0.0;
    // Hours, minutes and seconds, each optional
    for (unit, scale) in [('H', 3600.0), ('M', 60.0), ('S', 1.0)] {
        let digits = rest.find(|c: char| !c.is_ascii_digit() && !(unit == 'S' && c == '.')).unwrap_or(rest.len());
        let (number, tail) = rest.split_at_checked(digits).unwrap_or(("", rest));
        if let Some(after) = tail.strip_prefix(unit).filter(|_| !number.is_empty()) {
            seconds += js::to_number(number) * scale;
            rest = after;
        }
    }
    seconds / 86400.0
}

/// "2024-05-01" or "2024-05-01T13:45:10" as a serial number.
fn date_value(value: &str) -> Option<f64> {
    let number = |from: usize, length: usize| {
        let part = value.get(from..from.saturating_add(length))?;
        part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse::<i64>().ok()).flatten()
    };
    // The dashes are where ISO puts them
    let dash = |at: usize| value.get(at..at.saturating_add(1)) == Some("-");
    let (year, month, day) = (number(0, 4)?, number(5, 2)?, number(8, 2)?);
    if !dash(4) || !dash(7) {
        return None;
    }
    // Hours and minutes come together; seconds may be left out
    // A date without a time is midnight
    let timed = value.get(10..11) == Some("T") && value.get(13..14) == Some(":");
    let clock = timed.then(|| number(11, 2).zip(number(14, 2))).flatten();
    let seconds = clock.map_or(0, |(h, m)| {
        let from = if value.get(16..17) == Some(":") { 17 } else { 16 };
        let s = number(from, 2).unwrap_or(0);
        h.saturating_mul(3600).saturating_add(m.saturating_mul(60)).saturating_add(s)
    });
    Some(ymd_to_serial(year, month, day, false) + seconds as f64 / 86400.0)
}

/// A repeat count: 1 when absent, at most `max`, nothing for a value that is not a number.
fn repeat(node: &XNode, name: &str, max: u32) -> u32 {
    node.attr(name).map_or(1.0, js::to_number).clamp(0.0, f64::from(max)).ceil() as u32
}

/// The `item` children of a table, also those inside grouping elements.
fn grouped<'a>(table: &'a XNode, item: &'a str, groups: &'a [&str]) -> impl Iterator<Item = &'a XNode> {
    // One level of grouping, in document order
    table.elements().flat_map(move |child| {
        let inner = groups.contains(&child.name.as_str()).then(|| child.elements().filter(move |c| c.name == item));
        (child.name == item).then_some(child).into_iter().chain(inner.into_iter().flatten())
    })
}

fn has_content(cell: &XNode) -> bool {
    cell.attr("value-type").is_some_and(|v| !v.is_empty()) || kid(Some(cell), "p").is_some()
}

/// Column widths, row heights (CSS px) and hidden tables, by style name.
#[derive(Default)]
struct Styles {
    columns: HashMap<String, f64>,
    rows: HashMap<String, f64>,
    hidden: HashSet<String>,
}

fn read_styles(content: &XNode) -> Styles {
    let mut out = Styles::default();
    // Sizes live in the automatic styles
    for style in kids(kid(Some(content), "automatic-styles"), Some("style")) {
        let name = style.attr("name").unwrap_or("").to_owned();
        let property = |of, attr| kid(Some(style), of).and_then(|p| p.attr(attr));
        // Lengths become CSS px; zero is not a size
        let px = |of, attr| {
            let points = property(of, attr).and_then(|v| odf_length(v, 11.0)).filter(|v| *v != 0.0);
            points.map(|v| v * 96.0 / 72.0)
        };
        if let Some(width) = px("table-column-properties", "column-width") {
            out.columns.insert(name.clone(), width);
        }
        if let Some(height) = px("table-row-properties", "row-height") {
            out.rows.insert(name.clone(), height);
        }
        // A table is hidden through its style
        if property("table-properties", "display") == Some("false") {
            out.hidden.insert(name);
        }
    }
    out
}

/// The stored value of a cell by its type.
fn raw_value(cell: &XNode, display: &str) -> Raw {
    // The value type decides which attribute holds the value
    let attr = |name| cell.attr(name).unwrap_or("");
    let number = |name| Raw::Number(cell.attr(name).map_or(0.0, js::to_number));
    // A cell with text but no type is a string
    match attr("value-type") {
        "float" | "currency" | "percentage" => number("value"),
        "date" => date_value(attr("date-value")).map_or(Raw::Blank, Raw::Number),
        "time" => Raw::Number(time_of_day(attr("time-value"))),
        "boolean" => Raw::Bool(attr("boolean-value") == "true"),
        kind if kind == "string" || !display.is_empty() => {
            Raw::Text(cell.attr("string-value").unwrap_or(display).to_owned())
        }
        _ => Raw::Blank,
    }
}

fn paragraphs(node: &XNode) -> String {
    let lines: Vec<String> = kids(Some(node), Some("p")).iter().map(|p| text_of(Some(p))).collect();
    lines.join("\n")
}

/// The cells of one stored row placed at `row`.
fn read_row(
    model: &mut SheetModel,
    cells: &[&XNode],
    row: u32,
    first: bool,
    budget: &mut u64,
) -> Result<(), EngineError> {
    let mut c = 0_u32;
    for cell in cells {
        // Covered cells take a column but hold nothing
        let real = cell.name == "table-cell";
        let filled = real && has_content(cell);
        let copies = repeat(cell, "number-columns-repeated", if filled { MAX_REPEAT } else { 1 });
        let span = |name| repeat(cell, name, MAX_COLS.max(MAX_ROWS));
        let (across, down) = (span("number-columns-spanned"), span("number-rows-spanned"));
        // Copies stop at the last column
        for j in 0..copies {
            if c >= MAX_COLS {
                break;
            }
            let col = c;
            c = c.saturating_add(1);
            if !real {
                continue;
            }
            // The producer's text is kept where the value is not text
            let display = paragraphs(cell);
            let raw = raw_value(cell, &display);
            let formula = cell.attr("formula").filter(|f| !f.is_empty()).map(odf_formula);
            // Every cell with content spends from the budget
            if filled || formula.is_some() {
                *budget = budget.checked_sub(1).ok_or(EngineError::Limit {
                    limit: "maxSheetCells".into(),
                    value: None,
                    max: Some(MAX_CELLS),
                })?;
            }
            let display = Some(display).filter(|d| !d.is_empty() && !matches!(raw, Raw::Text(_)));
            model.set(row, col, Cell { raw, style: 0, formula, display });
            // Spans and annotations belong to the stored cell, not to its copies
            if j != 0 || !first {
                continue;
            }
            // A spanned cell anchors a merge
            if across > 1 || down > 1 {
                let r1 = row.saturating_add(down).saturating_sub(1);
                let c1 = col.saturating_add(across).saturating_sub(1);
                model.merges.push(Rng { r0: row, c0: col, r1, c1 });
            }
            if let Some(note) = kid(Some(cell), "annotation").filter(|_| model.comments.len() < MAX_COMMENTS) {
                let author = text_of(kid(Some(note), "creator")).trim().to_owned();
                let author = Some(author).filter(|a| !a.is_empty());
                model.comments.push(SheetComment { row, col, author, text: paragraphs(note) });
            }
        }
    }
    Ok(())
}

/// One table as a sheet.
fn read_table(table: &XNode, styles: &Styles, budget: &mut u64) -> Result<SheetModel, EngineError> {
    let mut model = SheetModel::default();
    // Column widths and hidden columns first
    let mut col = 0_u32;
    for column in grouped(table, "table-column", &["table-columns", "table-header-columns"]) {
        let width = styles.columns.get(column.attr("style-name").unwrap_or(""));
        let collapsed = column.attr("visibility") == Some("collapse");
        for _ in 0..repeat(column, "number-columns-repeated", MAX_REPEAT) {
            if col >= MAX_COLS {
                break;
            }
            if let Some(width) = width {
                model.col_widths.insert(col, js::round(*width));
            }
            if collapsed {
                model.hidden_cols.insert(col);
            }
            col = col.saturating_add(1);
        }
    }
    // Then the rows
    let mut row = 0_u32;
    for stored in grouped(table, "table-row", &["table-rows", "table-header-rows", "table-row-group"]) {
        let count = repeat(stored, "number-rows-repeated", MAX_ROWS);
        let cells: Vec<&XNode> =
            stored.elements().filter(|x| x.name == "table-cell" || x.name == "covered-table-cell").collect();
        // Repeated empty rows only move the row on
        let filled = cells.iter().any(|c| has_content(c));
        // A repeated filled row is materialised, up to the cap
        let times = if filled { count.min(MAX_REPEAT) } else { 1 };
        // One style serves every copy
        let height = styles.rows.get(stored.attr("style-name").unwrap_or(""));
        // Each copy gets the row's height and visibility
        for k in 0..times {
            if row >= MAX_ROWS {
                break;
            }
            if let Some(height) = height {
                model.row_heights.insert(row, *height);
            }
            if stored.attr("visibility") == Some("collapse") {
                model.hidden_rows.insert(row);
            }
            read_row(&mut model, &cells, row, k == 0, budget)?;
            row = row.saturating_add(1);
        }
        if !filled {
            row = row.saturating_add(count.saturating_sub(1)).min(MAX_ROWS);
        }
    }
    Ok(model)
}

/// Reads an `.ods` package.
///
/// # Errors
/// Missing or damaged content, no table, or more cells than the limit.
pub fn read_ods(mut pkg: OpcPackage) -> Result<Workbook, EngineError> {
    let corrupt = |reason: &str| EngineError::CorruptDocument { reason: reason.into() };
    // The spreadsheet body sits under office:body
    let content = pkg.xml("content.xml")?.ok_or_else(|| corrupt("missing content.xml"))?;
    let spreadsheet = kid(kid(Some(&content), "body"), "spreadsheet").ok_or_else(|| corrupt("missing content.xml"))?;
    let styles = read_styles(&content);
    // One budget for all tables
    let mut budget = MAX_CELLS;
    let mut sheets = Vec::new();
    for table in kids(Some(spreadsheet), Some("table")) {
        let name = table.attr("name").map_or_else(|| format!("Sheet{}", sheets.len().saturating_add(1)), str::to_owned);
        let model = read_table(table, &styles, &mut budget)?;
        let hidden = styles.hidden.contains(table.attr("style-name").unwrap_or(""));
        let visibility = if hidden { SheetVisibility::Hidden } else { SheetVisibility::Visible };
        sheets.push(Sheet::read(SheetSummary { name, visibility, tab_color: None }, model));
    }
    if sheets.is_empty() {
        return Err(corrupt("no tables"));
    }
    // Title and author are in the metadata part
    let meta = pkg.xml("meta.xml")?;
    let meta = kid(meta.as_deref(), "meta");
    let property = |name| Some(text_of(kid(meta, name))).filter(|t| !t.is_empty());
    let mut book = Workbook::new("ods", sheets, vec![base_style()]);
    (book.title, book.author) = (property("title"), property("initial-creator"));
    Ok(book)
}
