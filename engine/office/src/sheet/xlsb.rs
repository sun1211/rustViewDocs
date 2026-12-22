//! `.xlsb`, the binary form of `.xlsx` (`$SRC` `sheet/xlsb.ts`): sheets, shared strings, formats, cell values and
//! cached formula results, merges, sizes, frozen panes and comments. Record types are those of [MS-XLSB].

use std::collections::HashMap;

use vd_contracts::{CellFont, EngineError, Freeze, SheetComment, SheetSummary, SheetVisibility, StyleRecord};
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS};
use vd_engine_base::js;
use vd_engine_base::package::opc::{OpcPackage, Relationship};

use super::model::{
    Bytes, Cell, MAX_MERGES, MAX_SHEETS, Raw, Rng, Sheet, SheetModel, Workbook, base_font, base_style, biff_error,
    rk_number,
};
use super::numfmt::builtin_format;

/// Records read from one part.
const MAX_RECORDS: usize = 50_000_000;
/// Authors and comments kept per sheet.
const MAX_COMMENTS: usize = 10_000;

/// The records of a part: a type of one or two bytes and a size of one to four, seven bits each.
fn records(data: &[u8]) -> impl Iterator<Item = (u16, Bytes<'_>)> {
    let mut rest = data;
    let next = move || {
        let mut byte = || {
            let (first, tail) = rest.split_first()?;
            rest = tail;
            Some(*first)
        };
        // The type: the high bit says a second byte follows
        let first = byte()?;
        let mut kind = u16::from(first);
        if first & 0x80 != 0 {
            kind = (kind & 0x7f) | (u16::from(byte().unwrap_or(0) & 0x7f) << 7);
        }
        // The size: up to four bytes, low bits first
        let mut size = 0_usize;
        for k in 0..4_u32 {
            let v = byte().unwrap_or(0);
            size |= usize::from(v & 0x7f) << k.saturating_mul(7);
            if v & 0x80 == 0 {
                break;
            }
        }
        // A truncated record ends the stream
        let (body, tail) = rest.split_at_checked(size)?;
        rest = tail;
        Some((kind, Bytes(body)))
    };
    // The record count is capped
    std::iter::from_fn(next).take(MAX_RECORDS)
}

/// A wide string: a character count, then UTF-16. Returns it and the offset past it.
fn wide(d: Bytes<'_>, at: usize) -> (String, usize) {
    let count = usize::try_from(d.u32(at)).unwrap_or(usize::MAX).min(32_767);
    let start = at.saturating_add(4);
    (d.utf16(start, count), start.saturating_add(count.saturating_mul(2)))
}

/// Number formats, fonts, then the cell formats between their begin and end records.
fn read_styles(bin: &[u8]) -> Vec<StyleRecord> {
    let mut formats = HashMap::new();
    let mut fonts: Vec<CellFont> = Vec::new();
    let mut out = Vec::new();
    // Style formats come first and are not used by cells
    let mut in_cell_formats = false;
    for (kind, d) in records(bin) {
        match kind {
            // A custom number format by id
            0x2c => {
                formats.insert(d.u16(0), wide(d, 2).0);
            }
            // A font: height in twips, flags, weight, underline, colour, name
            0x2b => {
                let flags = d.u16(2);
                let color = if d.u8(12) == 2 {
                    format!("#{:02x}{:02x}{:02x}", d.u8(16), d.u8(17), d.u8(18))
                } else {
                    "#000000".to_owned()
                };
                let name = Some(wide(d, 21).0).filter(|n| !n.is_empty());
                fonts.push(CellFont {
                    name: name.unwrap_or_else(|| "Calibri".to_owned()),
                    size: f64::from(d.u16(0)) / 20.0,
                    bold: d.u16(4) >= 700,
                    italic: flags & 2 != 0,
                    strike: flags & 8 != 0,
                    underline: if d.u8(8) != 0 { "single" } else { "none" }.to_owned(),
                    color,
                });
            }
            // Only formats between these two records are cell formats
            0x269 => in_cell_formats = true,
            0x26a => in_cell_formats = false,
            // A cell format: its number format and font
            0x2f if in_cell_formats => {
                let (format, font) = (d.u16(2), d.u16(4));
                let builtin = || builtin_format(u32::from(format)).map(str::to_owned);
                let mut style = base_style();
                style.font = fonts.get(usize::from(font)).cloned().unwrap_or_else(base_font);
                style.num_fmt = formats.get(&format).cloned().or_else(builtin).unwrap_or(style.num_fmt);
                out.push(style);
            }
            _ => {}
        }
    }
    out
}

/// Authors, then per comment its author and cell, its text and an end record.
fn read_comments(bin: &[u8], out: &mut Vec<SheetComment>) {
    let mut authors: Vec<String> = Vec::new();
    let mut current: Option<(u32, SheetComment)> = None;
    for (kind, d) in records(bin) {
        match kind {
            // An author name
            0x0278 if authors.len() < MAX_COMMENTS => authors.push(wide(d, 0).0),
            // A comment begins: author index, row, column
            0x027b => {
                let comment = SheetComment { row: d.u32(4), col: d.u32(12), author: None, text: String::new() };
                current = Some((d.u32(0), comment));
            }
            // Its text, after a flags byte
            0x027d => {
                if let Some((_, comment)) = current.as_mut() {
                    comment.text = wide(d, 1).0;
                }
            }
            // The end record: keep the comment when its cell is in the grid
            0x027c if out.len() < MAX_COMMENTS => {
                if let Some((author, mut comment)) = current.take() {
                    let author = usize::try_from(author).ok().and_then(|i| authors.get(i));
                    comment.author = author.filter(|a| !a.is_empty()).cloned();
                    if comment.row < MAX_ROWS && comment.col < MAX_COLS {
                        out.push(comment);
                    }
                }
            }
            _ => {}
        }
    }
}

/// A worksheet part: row records set the row, cell records carry the column and style.
fn read_sheet(bin: &[u8], strings: &[String]) -> SheetModel {
    let mut model = SheetModel::default();
    let mut row = 0_u32;
    for (kind, d) in records(bin) {
        // Cell records start with the column and a 24-bit style
        let (col, style) = (d.u32(0), d.u32(4) & 0x00ff_ffff);
        let raw = match kind {
            // A row header: index, height in twips, flags
            0x00 => {
                row = d.u32(0);
                let (height, flags) = (d.u16(8), d.u16(11));
                if flags & 0x2000 != 0 && row < MAX_ROWS {
                    model.row_heights.insert(row, f64::from(height) / 20.0 * (96.0 / 72.0));
                }
                if flags & 0x1000 != 0 && row < MAX_ROWS {
                    model.hidden_rows.insert(row);
                }
                continue;
            }
            // Constants and cached formula results come in pairs of record types
            0x01 => Raw::Blank,
            0x02 => Raw::Number(rk_number(d.u32(8))),
            0x03 | 0x0b => Raw::Error(biff_error(d.0.get(8).copied().unwrap_or(0x2a)).to_owned()),
            0x04 | 0x0a => Raw::Bool(d.u8(8) != 0),
            0x05 | 0x09 => Raw::Number(d.f64(8)),
            0x06 | 0x08 => Raw::Text(wide(d, 8).0),
            // A shared string by its index
            0x07 => {
                let at = usize::try_from(d.u32(8)).ok();
                Raw::Text(at.and_then(|i| strings.get(i)).cloned().unwrap_or_default())
            }
            // Columns: a range, a width in 1/256 of a character, flags
            0x3c => {
                let first = d.u32(0);
                let last = d.u32(4).min(first.saturating_add(2048)).min(MAX_COLS - 1);
                let width = js::round(f64::from(d.u32(8)) / 256.0 * 7.0);
                for c in first..=last {
                    model.col_widths.insert(c, width);
                    if d.u16(16) & 1 != 0 {
                        model.hidden_cols.insert(c);
                    }
                }
                continue;
            }
            // A merged range
            0xb0 => {
                if model.merges.len() < MAX_MERGES {
                    model.merges.push(Rng { r0: d.u32(0), r1: d.u32(4), c0: d.u32(8), c1: d.u32(12) });
                }
                continue;
            }
            // Panes: the split position, frozen when the first flag is set
            0x97 => {
                let (cols, rows) = (d.f64(0), d.f64(8));
                if d.u8(28) & 1 != 0 && (cols > 0.0 || rows > 0.0) {
                    let count = |v: f64, max: u32| js::round(v).clamp(0.0, f64::from(max)) as u32;
                    model.freeze = Some(Freeze { rows: count(rows, MAX_ROWS), cols: count(cols, MAX_COLS) });
                }
                continue;
            }
            _ => continue,
        };
        model.set(row, col, Cell { raw, style, ..Cell::default() });
    }
    // Merged cells belong to the used area
    model.cover_merges();
    model
}

/// Reads an `.xlsb` package.
///
/// # Errors
/// A missing workbook part, a damaged part, or no sheet that can be read.
pub fn read_xlsb(mut pkg: OpcPackage) -> Result<Workbook, EngineError> {
    const WORKBOOK: &str = "xl/workbook.bin";
    let corrupt = |reason: &str| EngineError::CorruptDocument { reason: reason.into() };
    // Without the workbook part there is nothing to list
    let workbook = pkg.bytes(WORKBOOK)?.ok_or_else(|| corrupt("missing xl/workbook.bin"))?;
    let rels = pkg.rels(WORKBOOK)?;
    // The sheet list and the 1904 date flag
    let mut listed = Vec::new();
    let mut date1904 = false;
    // 0x99 holds the workbook properties, 0x9c one sheet each
    for (kind, d) in records(&workbook) {
        if kind == 0x99 {
            date1904 = d.u32(0) & 1 != 0;
        }
        if kind == 0x9c && listed.len() < MAX_SHEETS {
            let visibility = match d.u32(0) {
                1 => SheetVisibility::Hidden,
                2 => SheetVisibility::VeryHidden,
                _ => SheetVisibility::Visible,
            };
            let (id, after) = wide(d, 8);
            let part = rels.iter().find(|r| r.id == id && !r.external).map(|r| r.target.clone());
            listed.push((SheetSummary { name: wide(d, after).0, visibility, tab_color: None }, part));
        }
    }
    // Parts are found by relationship type, with the usual name as a fallback
    let target = |kind: &str, fallback: &str| {
        rels.iter().find(|r: &&Relationship| r.kind == kind).map_or_else(|| fallback.to_owned(), |r| r.target.clone())
    };
    // Shared strings: a flags byte, then the string
    let mut strings = Vec::new();
    if let Some(sst) = pkg.bytes(&target("sharedStrings", "xl/sharedStrings.bin"))? {
        strings.extend(records(&sst).filter(|(kind, _)| *kind == 0x13).map(|(_, d)| wide(d, 1).0));
    }
    // A workbook without styles gets the default one
    let styles = pkg.bytes(&target("styles", "xl/styles.bin"))?.map(|bin| read_styles(&bin)).unwrap_or_default();
    let mut sheets = Vec::new();
    // A sheet without a part is left out
    for (summary, part) in listed {
        let Some(part) = part else { continue };
        let Some(bin) = pkg.bytes(&part)? else { continue };
        let mut model = read_sheet(&bin, &strings);
        // Comments live in a part of their own
        let linked = pkg.rels(&part)?.into_iter().find(|r| r.kind == "comments" && !r.external);
        if let Some(linked) = linked
            && let Some(comments) = pkg.bytes(&linked.target)?
        {
            read_comments(&comments, &mut model.comments);
        }
        sheets.push(Sheet::read(summary, model));
    }
    if sheets.is_empty() {
        return Err(corrupt("no worksheets"));
    }
    // The date system applies to every sheet
    let mut book = Workbook::new("xlsb", sheets, styles);
    book.date1904 = date1904;
    Ok(book)
}
