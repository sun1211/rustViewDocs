//! The workbook every sheet reader produces (`$SRC` `sheet/model.ts`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, OnceLock, PoisonError};

use vd_contracts::{
    Borders, CellAlign, CellFont, EngineError, Freeze, SheetComment, SheetLink, SheetSummary, StyleRecord, WarningCode,
};
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS};

/// Merged ranges kept per sheet.
pub const MAX_MERGES: usize = 100_000;

/// An inclusive cell range, 0-based.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rng {
    pub r0: u32,
    pub c0: u32,
    pub r1: u32,
    pub c1: u32,
}

/// A cell value: the constant, or the cached result of its formula.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Raw {
    Number(f64),
    Text(String),
    Bool(bool),
    Error(String),
    #[default]
    Blank,
}

/// One stored cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub raw: Raw,
    pub style: u32,
    /// Formula text without "="; a shared formula is expanded to the cell's own text.
    pub formula: Option<String>,
    /// The producer's display text, where no Excel number format exists (ODS).
    pub display: Option<String>,
}

/// One worksheet. Geometry is in CSS px and only rows and columns that differ from the default are kept.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetModel {
    pub rows: BTreeMap<u32, BTreeMap<u32, Cell>>,
    pub row_heights: BTreeMap<u32, f64>,
    pub hidden_rows: BTreeSet<u32>,
    pub col_widths: BTreeMap<u32, f64>,
    pub hidden_cols: BTreeSet<u32>,
    pub default_col_w: f64,
    pub default_row_h: f64,
    pub merges: Vec<Rng>,
    pub freeze: Option<Freeze>,
    pub show_gridlines: bool,
    pub show_headings: bool,
    pub rtl: bool,
    pub zoom: f64,
    pub links: Vec<SheetLink>,
    pub comments: Vec<SheetComment>,
    /// One past the last row and column holding content.
    pub used_rows: u32,
    pub used_cols: u32,
}

impl Default for SheetModel {
    /// An empty sheet with Excel's defaults (64 × 20 px cells).
    fn default() -> Self {
        Self {
            // Nothing stored yet
            rows: BTreeMap::new(),
            row_heights: BTreeMap::new(),
            hidden_rows: BTreeSet::new(),
            col_widths: BTreeMap::new(),
            hidden_cols: BTreeSet::new(),
            // 8.43 characters and 15 points in CSS px
            default_col_w: 64.0,
            default_row_h: 20.0,
            merges: Vec::new(),
            freeze: None,
            // Gridlines and headings on, 100 % zoom
            show_gridlines: true,
            show_headings: true,
            rtl: false,
            zoom: 1.0,
            links: Vec::new(),
            comments: Vec::new(),
            used_rows: 0,
            used_cols: 0,
        }
    }
}

impl SheetModel {
    /// Stores a cell and grows the used area. Cells outside the grid and empty unstyled ones are not stored.
    pub fn set(&mut self, row: u32, col: u32, cell: Cell) {
        let empty = cell.raw == Raw::Blank && cell.formula.is_none();
        if row >= MAX_ROWS || col >= MAX_COLS || (empty && cell.style == 0) {
            return;
        }
        // Styled blanks do not count towards the used area
        if !empty {
            self.used_rows = self.used_rows.max(row.saturating_add(1));
            self.used_cols = self.used_cols.max(col.saturating_add(1));
        }
        // A later record for the same cell replaces it
        self.rows.entry(row).or_default().insert(col, cell);
    }

    /// Merged ranges are part of the used area.
    pub fn cover_merges(&mut self) {
        // A merge past the grid counts up to its edge
        for merge in &self.merges {
            self.used_rows = self.used_rows.max(merge.r1.min(MAX_ROWS - 1).saturating_add(1));
            self.used_cols = self.used_cols.max(merge.c1.min(MAX_COLS - 1).saturating_add(1));
        }
    }
}

/// The default style: Calibri 11, General.
#[must_use]
// What a cell without a format looks like
pub fn base_style() -> StyleRecord {
    // No fill, no borders
    // Cells without a format of their own use it
    StyleRecord {
        font: base_font(),
        fill: None,
        borders: Borders::default(),
        align: base_align(),
        num_fmt: "General".to_owned(),
    }
}

#[must_use]
pub fn base_font() -> CellFont {
    // Nothing but the face and size is set
    CellFont {
        // Black, without decoration
        name: "Calibri".to_owned(),
        size: 11.0,
        bold: false,
        italic: false,
        underline: "none".to_owned(),
        strike: false,
        color: "#000000".to_owned(),
    }
}

#[must_use]
pub fn base_align() -> CellAlign {
    // General across and bottom down, as Excel
    // Numbers and dates align right through the painter, not the style
    CellAlign {
        h: "general".to_owned(),
        v: "bottom".to_owned(),
        wrap: false,
        shrink: false,
        indent: 0.0,
        rotation: 0.0,
    }
}

/// What a reader skipped, counted by code.
pub fn warn(warnings: &mut Vec<(WarningCode, u32)>, code: WarningCode) {
    // Each code appears once
    match warnings.iter_mut().find(|(c, _)| *c == code) {
        Some((_, count)) => *count = count.saturating_add(1),
        None => warnings.push((code, 1)),
    }
}

/// One sheet of a workbook: its tab, and its cells once they are read.
pub struct Sheet {
    pub summary: SheetSummary,
    model: OnceLock<SheetModel>,
}

impl Sheet {
    /// A sheet already read.
    #[must_use]
    pub fn read(summary: SheetSummary, model: SheetModel) -> Self {
        Self { summary, model: OnceLock::from(model) }
    }

    /// A sheet read when it is first used.
    #[must_use]
    pub fn later(summary: SheetSummary) -> Self {
        Self { summary, model: OnceLock::new() }
    }
}

/// Reads one sheet on demand.
pub trait SheetSource: Send {
    fn load(&mut self, sheet: usize) -> Result<SheetModel, EngineError>;
}

/// What a sheet shows in place of its cells when its part cannot be read.
pub const UNREADABLE_SHEET_TEXT: &str = "This sheet could not be read.";

/// A workbook.
pub struct Workbook {
    pub sheets: Vec<Sheet>,
    pub styles: Vec<StyleRecord>,
    pub date1904: bool,
    pub title: Option<String>,
    pub author: Option<String>,
    pub source_format: &'static str,
    /// Password-protected and decrypted by its own reader.
    pub encrypted: bool,
    source: Mutex<Option<Box<dyn SheetSource>>>,
    warnings: Mutex<Vec<(WarningCode, u32)>>,
}

impl Workbook {
    #[must_use]
    pub fn new(source_format: &'static str, sheets: Vec<Sheet>, styles: Vec<StyleRecord>) -> Self {
        // A workbook always has a style to fall back to
        // Readers hand over what they found
        let styles = if styles.is_empty() { vec![base_style()] } else { styles };
        Self {
            sheets,
            styles,
            date1904: false,
            title: None,
            author: None,
            source_format,
            encrypted: false,
            source: Mutex::new(None),
            warnings: Mutex::new(Vec::new()),
        }
    }

    /// Where the sheets not yet read come from.
    pub fn set_source(&mut self, source: Box<dyn SheetSource>) {
        self.source = Mutex::new(Some(source));
    }

    pub fn warn(&self, code: WarningCode) {
        let mut warnings = self.warnings.lock().unwrap_or_else(PoisonError::into_inner);
        warn(&mut warnings, code);
    }

    #[must_use]
    pub fn warnings(&self) -> Vec<(WarningCode, u32)> {
        self.warnings.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The cells of a sheet, read now when they were not yet. A part that cannot be read becomes a sheet saying so.
    #[must_use]
    pub fn model(&self, index: usize) -> Option<&SheetModel> {
        let sheet = self.sheets.get(index)?;
        // Read once; later calls get the same model
        Some(sheet.model.get_or_init(|| {
            let mut source = self.source.lock().unwrap_or_else(PoisonError::into_inner);
            let loaded = source.as_mut().and_then(|s| s.load(index).ok());
            loaded.unwrap_or_else(|| {
                // Counted once: the result is kept
                self.warn(WarningCode::SheetSkipped);
                let mut model = SheetModel::default();
                let text = Raw::Text(UNREADABLE_SHEET_TEXT.to_owned());
                model.set(0, 0, Cell { raw: text, ..Cell::default() });
                model
            })
        }))
    }
}

/// Sheets read from one workbook: records pointing many sheets at one stream cannot multiply the work.
pub const MAX_SHEETS: usize = 10_000;

/// The cached error a binary cell names.
#[must_use]
pub fn biff_error(code: u8) -> &'static str {
    // The codes the binary formats store
    match code {
        // An unknown code is shown as not available
        0x00 => "#NULL!",
        0x07 => "#DIV/0!",
        0x0f => "#VALUE!",
        0x17 => "#REF!",
        0x1d => "#NAME?",
        0x24 => "#NUM!",
        _ => "#N/A",
    }
}

/// An RK number of the binary formats: a 30-bit integer or the high bits of a double, perhaps divided by 100.
#[must_use]
pub fn rk_number(v: u32) -> f64 {
    // Bit 1 selects the integer form, bit 0 the hundredths
    let n = if v & 2 != 0 { f64::from(v.cast_signed() >> 2) } else { f64::from_bits(u64::from(v & 0xffff_fffc) << 32) };
    if v & 1 != 0 { n / 100.0 } else { n }
}

/// Little-endian readers over a record; past the end reads 0.
#[derive(Clone, Copy)]
pub struct Bytes<'a>(pub &'a [u8]);

impl<'a> Bytes<'a> {
    #[must_use]
    pub fn u8(self, at: usize) -> u8 {
        self.0.get(at).copied().unwrap_or(0)
    }

    #[must_use]
    pub fn u16(self, at: usize) -> u16 {
        u16::from_le_bytes([self.u8(at), self.u8(at.saturating_add(1))])
    }

    #[must_use]
    pub fn u32(self, at: usize) -> u32 {
        u32::from(self.u16(at)) | (u32::from(self.u16(at.saturating_add(2))) << 16)
    }

    /// A double; 0 when it does not fit.
    #[must_use]
    pub fn f64(self, at: usize) -> f64 {
        let bytes = self.0.get(at..).and_then(<[u8]>::first_chunk::<8>);
        bytes.map_or(0.0, |b| f64::from_le_bytes(*b))
    }

    /// Up to `count` UTF-16 units from `at`, as far as they fit.
    #[must_use]
    pub fn utf16(self, at: usize, count: usize) -> String {
        let tail: &'a [u8] = self.0.get(at..).unwrap_or_default();
        let units: Vec<u16> = tail.as_chunks::<2>().0.iter().take(count).map(|u| u16::from_le_bytes(*u)).collect();
        String::from_utf16_lossy(&units)
    }
}
