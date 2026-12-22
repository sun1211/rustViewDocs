//! Excel 97–2003 `.xls`, BIFF8 (`$SRC` `sheet/xls.ts`): sheets, shared strings, fonts, formats, values and cached
//! formula results, merges, sizes, frozen panes and notes. Formula token streams are not turned back into text.
//! RC4 encryption is read ([MS-XLS] 2.2.10); XOR obfuscation is refused. Record types are those of [MS-XLS].

use std::collections::HashMap;

use vd_contracts::{
    CellAlign, CellFont, EngineError, Freeze, SheetComment, SheetSummary, SheetVisibility, StyleRecord,
};
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS};
use vd_engine_base::crypto::legacy::{decrypt_ranges, open_rc4};
use vd_engine_base::js;
use vd_engine_base::package::cfb::CompoundFile;

use super::model::{
    Bytes, Cell, MAX_MERGES, MAX_SHEETS, Raw, Rng, Sheet, SheetModel, Workbook, base_font, biff_error, rk_number,
};
use super::numfmt::builtin_format;
use super::xlsx::INDEXED;
use crate::formats::decode_text::decode_cp1252;

/// Records read from one stream.
const MAX_RECORDS: usize = 10_000_000;
/// Shared strings read.
const MAX_STRINGS: u32 = 5_000_000;
/// Notes and their texts kept per sheet.
const MAX_NOTES: usize = 10_000;
/// Records that stay in the clear in an encrypted stream: BOF, FILEPASS, INTERFACEHDR, USREXCL, FILELOCK, RRDINFO
/// and RRDHEAD.
const PLAIN_RECORDS: [u16; 7] = [0x0809, 0x002f, 0x00e1, 0x0194, 0x0195, 0x0196, 0x0138];

/// A record: its type, payload and position in the stream.
#[derive(Clone, Copy)]
struct Rec<'a> {
    kind: u16,
    data: Bytes<'a>,
    offset: usize,
}

/// The records from `start`: a type, a length, then the payload.
fn records(stream: &[u8], start: usize) -> impl Iterator<Item = Rec<'_>> {
    let mut at = start;
    let next = move || {
        // Four bytes of header, or the stream has ended
        let header = stream.get(at..)?.first_chunk::<4>()?;
        let header = Bytes(header);
        let (kind, length) = (header.u16(0), usize::from(header.u16(2)));
        let from = at.saturating_add(4);
        // A payload running past the end is cut off there
        let data = stream.get(from..from.saturating_add(length).min(stream.len())).unwrap_or_default();
        let rec = Rec { kind, data: Bytes(data), offset: at };
        at = from.saturating_add(length);
        Some(rec)
    };
    std::iter::from_fn(next).take(MAX_RECORDS)
}

/// Decrypts the stream when its globals hold a FILEPASS record. Returns whether it did.
fn decrypt(stream: &mut [u8], password: Option<&str>) -> Result<bool, EngineError> {
    // FILEPASS can only be among the globals, before their end
    let globals_end = 0x000a;
    let found = records(stream, 0).take_while(|r| r.kind != globals_end).find(|r| r.kind == 0x002f);
    let Some(pass) = found else { return Ok(false) };
    let password = password.ok_or(EngineError::NeedsPassword)?;
    // Type 0 is XOR obfuscation, 1 is RC4
    if pass.data.u16(0) != 1 {
        return Err(EngineError::UnsupportedFormat { format: "xls-xor-obfuscation".into(), legacy: true });
    }
    let cipher = open_rc4(pass.data.0, 2, password)?;
    let after = pass.offset;
    // The data of every later record is encrypted; a sheet's stream position stays clear
    let ranges: Vec<(usize, usize)> = records(stream, 0)
        .filter(|r| r.offset > after && !PLAIN_RECORDS.contains(&r.kind))
        .map(|r| {
            let data = r.offset.saturating_add(4);
            let skip = if r.kind == 0x0085 { 4 } else { 0 };
            (data.saturating_add(skip), data.saturating_add(r.data.0.len()))
        })
        .collect();
    decrypt_ranges(stream, &cipher, 1024, &ranges);
    Ok(true)
}

/// A string whose length is already read: a flags byte, then one or two bytes a character.
fn characters(d: Bytes<'_>, at: usize, count: usize) -> String {
    // The flags byte comes before the characters
    let flags = d.u8(at);
    let from = at.saturating_add(1);
    // Bit 0: two bytes a character, else Windows-1252
    if flags & 1 != 0 {
        return d.utf16(from, count);
    }
    let tail = d.0.get(from..).unwrap_or_default();
    decode_cp1252(tail.get(..count.min(tail.len())).unwrap_or_default())
}

/// The shared string table. It runs on into CONTINUE records, where a string's flags byte is repeated.
fn shared_strings(parts: &[Bytes<'_>]) -> Vec<String> {
    let count = parts.first().map_or(0, |p| p.u32(4)).min(MAX_STRINGS);
    let (mut pi, mut o) = (0_usize, 8_usize);
    let mut out = Vec::new();
    let part = |i: usize| parts.get(i).copied().unwrap_or(Bytes(&[]));
    for _ in 0..count {
        // The header moves to the next part when this one is used up
        if o.saturating_add(3) > part(pi).0.len() && pi.saturating_add(1) < parts.len() {
            pi = pi.saturating_add(1);
            o = 0;
        }
        // Past the last byte every further string would be empty, as a missing one already is
        if pi >= parts.len() || o >= part(pi).0.len() {
            break;
        }
        // A string header: length and flags
        let length = usize::from(part(pi).u16(o));
        o = o.saturating_add(2);
        let mut flags = part(pi).u8(o);
        o = o.saturating_add(1);
        let mut rich = 0;
        // Rich text: the number of formatting runs
        if flags & 8 != 0 {
            rich = usize::from(part(pi).u16(o));
            o = o.saturating_add(2);
        }
        let mut extra = 0;
        // Phonetic data: its size in bytes
        if flags & 4 != 0 {
            extra = usize::try_from(part(pi).u32(o)).unwrap_or(usize::MAX);
            o = o.saturating_add(4);
        }
        // Kept as UTF-16 units until the string is whole: a character may be split between parts
        let mut units: Vec<u16> = Vec::new();
        while units.len() < length && pi < parts.len() {
            // Characters carried into a CONTINUE start with a flags byte of their own
            let size = if flags & 1 != 0 { 2 } else { 1 };
            let available = part(pi).0.len().saturating_sub(o).checked_div(size).unwrap_or(0);
            let n = length.saturating_sub(units.len()).min(available);
            if n == 0 {
                pi = pi.saturating_add(1);
                o = 0;
                if pi < parts.len() {
                    flags = part(pi).u8(o);
                    o = 1;
                }
                continue;
            }
            if size == 2 {
                units.extend((0..n).map(|i| part(pi).u16(o.saturating_add(i.saturating_mul(2)))));
            } else {
                let bytes = part(pi).0.get(o..o.saturating_add(n)).unwrap_or_default();
                units.extend(decode_cp1252(bytes).encode_utf16());
            }
            o = o.saturating_add(n.saturating_mul(size));
        }
        // Formatting runs and phonetic data are skipped, across parts too
        let mut skip = rich.saturating_mul(4).saturating_add(extra);
        while skip > 0 && pi < parts.len() {
            let n = skip.min(part(pi).0.len().saturating_sub(o));
            o = o.saturating_add(n);
            skip = skip.saturating_sub(n);
            if skip > 0 {
                pi = pi.saturating_add(1);
                o = 0;
            }
        }
        out.push(String::from_utf16_lossy(&units));
    }
    out
}

/// What the globals define for every sheet.
struct Globals {
    fonts: Vec<CellFont>,
    formats: HashMap<u16, String>,
    styles: Vec<StyleRecord>,
    palette: Vec<String>,
    /// Stream position and tab of each worksheet.
    sheets: Vec<(usize, SheetSummary)>,
    strings: Vec<String>,
    date1904: bool,
}

impl Globals {
    fn font(&mut self, d: Bytes<'_>) {
        // Height in twips, style flags, colour, weight, underline, then the name
        let (flags, color) = (d.u16(2), usize::from(d.u16(4)));
        // Indexes past the palette are the automatic colour
        let color = self.palette.get(color).filter(|_| color < 64).cloned();
        self.fonts.push(CellFont {
            name: characters(d, 15, usize::from(d.u8(14))),
            size: f64::from(d.u16(0)) / 20.0,
            italic: flags & 2 != 0,
            strike: flags & 8 != 0,
            bold: d.u16(6) >= 700,
            underline: if d.u8(10) != 0 { "single" } else { "none" }.to_owned(),
            color: color.unwrap_or_else(|| "#000000".to_owned()),
        });
        // Font number 4 does not exist in BIFF: a stand-in keeps the numbers in step
        if self.fonts.len() == 4
            && let Some(first) = self.fonts.first().cloned()
        {
            self.fonts.push(first);
        }
    }

    /// A cell format: font, number format, alignment and fill.
    fn format(&mut self, d: Bytes<'_>) {
        let (format, align) = (d.u16(2), d.u8(6));
        // Fill pattern and its foreground colour
        let pattern = (d.u32(14) >> 26) & 0x3f;
        let fore = usize::from(d.u16(18) & 0x7f);
        // Alignment names as the xlsx reader reports them
        let across = ["general", "left", "center", "right", "fill", "justify", "centerContinuous", "distributed"];
        let down = ["top", "center", "bottom", "justify"];
        let builtin = || builtin_format(u32::from(format)).map(str::to_owned);
        let font = self.fonts.get(usize::from(d.u16(0))).cloned().unwrap_or_else(base_font);
        self.styles.push(StyleRecord {
            font,
            // Pattern 0 is no fill
            fill: self.palette.get(fore).filter(|_| pattern != 0 && fore < 64).cloned(),
            borders: vd_contracts::Borders::default(),
            align: CellAlign {
                h: across.get(usize::from(align & 7)).copied().unwrap_or("general").to_owned(),
                v: down.get(usize::from((align >> 4) & 7)).copied().unwrap_or("bottom").to_owned(),
                wrap: align & 8 != 0,
                shrink: false,
                indent: 0.0,
                rotation: f64::from(d.u8(7)),
            },
            num_fmt: self.formats.get(&format).cloned().or_else(builtin).unwrap_or_else(|| "General".to_owned()),
        });
    }
}

/// The workbook globals, up to their end record.
fn read_globals(stream: &[u8]) -> Globals {
    // The standard palette until the workbook brings its own
    let mut g = Globals {
        fonts: Vec::new(),
        formats: HashMap::new(),
        styles: Vec::new(),
        palette: INDEXED.iter().map(|c| format!("#{}", c.to_ascii_lowercase())).collect(),
        sheets: Vec::new(),
        strings: Vec::new(),
        date1904: false,
    };
    // The first record is the BOF already checked
    let mut rest = records(stream, 0).skip(1).peekable();
    while let Some(rec) = rest.next() {
        let d = rec.data;
        match rec.kind {
            0x000a => break,
            // The 1904 date system
            0x0022 => g.date1904 = d.u16(0) == 1,
            0x0031 => g.font(d),
            // A number format by id
            0x041e => {
                g.formats.insert(d.u16(0), characters(d, 4, usize::from(d.u16(2))));
            }
            // The workbook's own palette
            0x0092 => {
                for k in 0..usize::from(d.u16(0)).min(56) {
                    let at = k.saturating_mul(4).saturating_add(2);
                    let rgb = [d.u8(at), d.u8(at.saturating_add(1)), d.u8(at.saturating_add(2))];
                    if let Some(entry) = g.palette.get_mut(k.saturating_add(8)) {
                        let [r, green, b] = rgb;
                        *entry = format!("#{r:02x}{green:02x}{b:02x}");
                    }
                }
            }
            0x00e0 => g.format(d),
            // A sheet: stream position, visibility, type (0 is a worksheet), name
            0x0085 if d.u8(5) == 0 && g.sheets.len() < MAX_SHEETS => {
                let visibility = match d.u8(4) & 3 {
                    1 => SheetVisibility::Hidden,
                    2 => SheetVisibility::VeryHidden,
                    _ => SheetVisibility::Visible,
                };
                let name = characters(d, 7, usize::from(d.u8(6)));
                let at = usize::try_from(d.u32(0)).unwrap_or(usize::MAX);
                g.sheets.push((at, SheetSummary { name, visibility, tab_color: None }));
            }
            // The shared strings and their continuations
            0x00fc => {
                let mut parts = vec![d];
                while let Some(more) = rest.next_if(|r| r.kind == 0x003c) {
                    parts.push(more.data);
                }
                g.strings = shared_strings(&parts);
            }
            _ => {}
        }
    }
    g
}

/// The cached result in a FORMULA record: a number, or a marker for text, boolean, error or empty.
fn formula_result(d: Bytes<'_>, next: Option<Rec<'_>>) -> Option<Raw> {
    if d.u16(12) != 0xffff {
        return Some(Raw::Number(d.f64(6)));
    }
    // The first byte names the kind
    match d.u8(6) {
        // The text is in the STRING record that follows
        0 => next.filter(|r| r.kind == 0x0207).map(|r| Raw::Text(characters(r.data, 2, usize::from(r.data.u16(0))))),
        1 => Some(Raw::Bool(d.u8(8) != 0)),
        2 => Some(Raw::Error(biff_error(d.u8(8)).to_owned())),
        _ => None,
    }
}

/// One worksheet substream, up to its end record.
fn read_sheet(stream: &[u8], at: usize, strings: &[String]) -> SheetModel {
    let mut model = SheetModel::default();
    let mut frozen = false;
    // A note's text is in a text object; the drawing object's id joins it to the NOTE record
    let mut note_texts: HashMap<u16, String> = HashMap::new();
    let mut object: Option<u16> = None;
    let mut rest = records(stream, at).skip(1).peekable();
    while let Some(rec) = rest.next() {
        let d = rec.data;
        // Cell records start with the row, the column and the cell format
        let (row, col, style) = (u32::from(d.u16(0)), u32::from(d.u16(2)), u32::from(d.u16(4)));
        let cell = |raw| Cell { raw, style, ..Cell::default() };
        match rec.kind {
            0x000a => break,
            // A shared string by its index
            0x00fd => {
                let at = usize::try_from(d.u32(6)).ok();
                let text = at.and_then(|i| strings.get(i)).cloned().unwrap_or_default();
                model.set(row, col, cell(Raw::Text(text)));
            }
            // An inline string
            0x0204 => model.set(row, col, cell(Raw::Text(characters(d, 8, usize::from(d.u16(6)))))),
            0x0203 => model.set(row, col, cell(Raw::Number(d.f64(6)))),
            0x027e => model.set(row, col, cell(Raw::Number(rk_number(d.u32(6))))),
            // Several RK cells of one row
            0x00bd => {
                for k in 0..d.0.len().saturating_sub(6).div_ceil(6) {
                    let entry = k.saturating_mul(6).saturating_add(4);
                    let col = col.saturating_add(u32::try_from(k).unwrap_or(u32::MAX));
                    let raw = Raw::Number(rk_number(d.u32(entry.saturating_add(2))));
                    model.set(row, col, Cell { raw, style: u32::from(d.u16(entry)), ..Cell::default() });
                }
            }
            // A boolean or an error, told apart by the last byte
            0x0205 => {
                let raw =
                    if d.u8(7) != 0 { Raw::Error(biff_error(d.u8(6)).to_owned()) } else { Raw::Bool(d.u8(6) != 0) };
                model.set(row, col, cell(raw));
            }
            0x0201 => model.set(row, col, cell(Raw::Blank)),
            // A formula: only its cached result is shown
            0x0006 => {
                if let Some(raw) = formula_result(d, rest.peek().copied()) {
                    model.set(row, col, cell(raw));
                }
            }
            // Merged ranges, eight bytes each
            0x00e5 => {
                for k in 0..usize::from(d.u16(0)) {
                    if model.merges.len() >= MAX_MERGES {
                        break;
                    }
                    let o = k.saturating_mul(8).saturating_add(2);
                    let side = |n: usize| u32::from(d.u16(o.saturating_add(n)));
                    model.merges.push(Rng { r0: side(0), r1: side(2), c0: side(4), c1: side(6) });
                }
            }
            // Columns: a range, a width in 1/256 of a character, flags
            0x007d => {
                let first = u32::from(d.u16(0));
                let last = u32::from(d.u16(2)).min(first.saturating_add(2048)).min(MAX_COLS - 1);
                let width = js::round(f64::from(d.u16(4)) / 256.0 * 7.0);
                for c in first..=last {
                    model.col_widths.insert(c, width);
                    if d.u16(8) & 1 != 0 {
                        model.hidden_cols.insert(c);
                    }
                }
            }
            // A row: height in twips (the top bit means the default), custom-height and hidden flags
            0x0208 => {
                let (height, flags) = (d.u16(6), d.u32(12));
                if height & 0x8000 == 0 && flags & 0x40 != 0 {
                    let px = f64::from(height & 0x7fff) / 20.0 * (96.0 / 72.0);
                    model.row_heights.insert(row, px);
                }
                if flags & 0x20 != 0 {
                    model.hidden_rows.insert(row);
                }
            }
            0x023e => {
                let flags = d.u16(0);
                model.show_gridlines = flags & 2 != 0;
                frozen = flags & 8 != 0;
                model.rtl = flags & 0x40 != 0;
            }
            0x0041 if frozen && (d.u16(0) != 0 || d.u16(2) != 0) => {
                model.freeze = Some(Freeze { cols: row, rows: col });
            }
            // The common-object part of OBJ names the id a later TXO and NOTE refer to
            0x005d if d.u16(0) == 0x15 => object = Some(d.u16(6)),
            // A text object: its characters are in the CONTINUE record that follows
            0x01b6 => {
                let count = usize::from(d.u16(10)).min(32_767);
                let next = rest.peek().filter(|r| r.kind == 0x003c);
                if let (Some(id), Some(next)) = (object, next)
                    && count > 0
                    && note_texts.len() < MAX_NOTES
                {
                    note_texts.insert(id, characters(next.data, 0, count));
                }
            }
            // A note joins its object's text to a cell, with its author
            0x001c => {
                let text = note_texts.get(&d.u16(6));
                let author = characters(d, 10, usize::from(d.u16(8)).min(255));
                let author = Some(author.trim_end_matches('\0').trim().to_owned()).filter(|a| !a.is_empty());
                if let Some(text) = text.filter(|_| model.comments.len() < MAX_NOTES)
                    && row < MAX_ROWS
                {
                    model.comments.push(SheetComment { row, col, author, text: text.clone() });
                }
            }
            _ => {}
        }
    }
    // Merged cells belong to the used area
    model.cover_merges();
    model
}

/// Reads an `.xls` compound file.
///
/// # Errors
/// No workbook stream, a version before BIFF8, a missing or wrong password, or no worksheet.
pub fn read_xls(file: &CompoundFile, password: Option<&str>) -> Result<Workbook, EngineError> {
    let corrupt = |reason: &str| EngineError::CorruptDocument { reason: reason.into() };
    // BIFF8 names the stream "Workbook", older files "Book"
    let mut stream = match file.stream("Workbook")? {
        Some(stream) => stream,
        None => file.stream("Book")?.ok_or_else(|| corrupt("Workbook stream"))?,
    };
    // Everything after this reads the clear stream
    let encrypted = decrypt(&mut stream, password)?;
    // BIFF8 starts with a BOF record of version 0x0600
    let first = records(&stream, 0).next();
    if !first.is_some_and(|r| r.kind == 0x0809 && r.data.u16(0) == 0x0600) {
        return Err(EngineError::UnsupportedFormat { format: "xls-biff5".into(), legacy: true });
    }
    // The globals first: the sheets refer to them
    let globals = read_globals(&stream);
    let sheets: Vec<Sheet> = globals
        .sheets
        .into_iter()
        .map(|(at, summary)| Sheet::read(summary, read_sheet(&stream, at, &globals.strings)))
        .collect();
    if sheets.is_empty() {
        return Err(corrupt("no worksheets"));
    }
    let mut book = Workbook::new("xls", sheets, globals.styles);
    book.date1904 = globals.date1904;
    book.encrypted = encrypted;
    Ok(book)
}
