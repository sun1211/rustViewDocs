//! The sheet handle over a parsed workbook (`$SRC` `sheet/handle.ts`). Sheets are data: the app draws the grid.
//! Conditional formats, recalculation and drawn objects arrive with their own step.

use std::sync::OnceLock;

use vd_contracts::{
    CancelToken, CellInfo, CellRange, CellView, DocumentInfo, DocumentKind, EngineError, FindHit, FindOptions,
    HandleBase, OpenLimits, OutlineItem, OutlineKind, OutlineTarget, SheetGeometry, SheetHandle, SheetObjects,
    SheetSummary, StyleRecord, Warning,
};
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS};
use vd_doc_rules::find::find_in_text;
use vd_engine_base::js;

use super::model::{Cell, Raw, SheetModel, Workbook};
use super::numfmt::{Formatted, NumFormat, Value};

/// A cell as it is shown.
struct Shown {
    formatted: Formatted,
    numeric: bool,
    error: Option<String>,
}

struct Handle {
    book: Workbook,
    limits: OpenLimits,
    info: DocumentInfo,
    summaries: Vec<SheetSummary>,
    /// Each style's number format, parsed when first used.
    formats: Vec<OnceLock<NumFormat>>,
}

/// Creates the sheet handle. `encrypted` says that a wrapper around the file was already decrypted.
#[must_use]
pub fn create_sheet_handle(book: Workbook, limits: OpenLimits, encrypted: bool) -> Box<dyn SheetHandle> {
    // Empty title and author are absent
    let info = DocumentInfo {
        kind: DocumentKind::Sheet,
        source_format: book.source_format.to_owned(),
        encrypted: encrypted || book.encrypted,
        title: book.title.clone().filter(|t| !t.is_empty()),
        author: book.author.clone().filter(|a| !a.is_empty()),
    };
    let summaries = book.sheets.iter().map(|s| s.summary.clone()).collect();
    // One slot per style, filled when a cell first needs it
    let formats = book.styles.iter().map(|_| OnceLock::new()).collect();
    Box::new(Handle { book, limits, info, summaries, formats })
}

fn invalid(field: &str) -> EngineError {
    EngineError::Validation { field: field.into() }
}

impl Handle {
    fn sheet(&self, index: u32) -> Result<&SheetModel, EngineError> {
        let model = usize::try_from(index).ok().and_then(|i| self.book.model(i));
        model.ok_or_else(|| invalid("sheet"))
    }

    /// The display text of a cell through its number format.
    fn show(&self, cell: &Cell) -> Shown {
        // A style the file does not have is the first one
        let id = usize::try_from(cell.style).ok().filter(|i| *i < self.book.styles.len()).unwrap_or(0);
        // Booleans and errors ignore the format
        let formatted = |value: Value<'_>| {
            let code = self.book.styles.get(id).map_or("General", |s| s.num_fmt.as_str());
            let format = self.formats.get(id).map(|f| f.get_or_init(|| NumFormat::parse(code)));
            let date1904 = self.book.date1904;
            format.map_or_else(|| NumFormat::parse(code).format(value, date1904), |f| f.format(value, date1904))
        };
        let plain = |text: &str| Formatted { text: text.to_owned(), color: None };
        let numeric = matches!(cell.raw, Raw::Number(_));
        // Where there is no Excel format, the producer's own display text
        if let Some(display) = &cell.display {
            return Shown { formatted: plain(display), numeric, error: None };
        }
        let formatted = match &cell.raw {
            Raw::Number(v) => formatted(Value::Number(*v)),
            Raw::Text(v) => formatted(Value::Text(v)),
            Raw::Bool(v) => plain(if *v { "TRUE" } else { "FALSE" }),
            Raw::Error(v) => plain(v),
            Raw::Blank => plain(""),
        };
        // Error cells are marked for the painter
        let error = match &cell.raw {
            Raw::Error(v) => Some(v.clone()),
            _ => None,
        };
        Shown { formatted, numeric, error }
    }
}

impl HandleBase for Handle {
    fn kind(&self) -> DocumentKind {
        DocumentKind::Sheet
    }

    fn info(&self) -> &DocumentInfo {
        &self.info
    }

    fn warnings(&self) -> Vec<Warning> {
        // Grows as sheets are first read
        self.book.warnings().into_iter().map(|(code, count)| Warning { code, count }).collect()
    }

    fn missing_fonts(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Sizes of the used rows or columns.
fn sizes(count: u32, stored: &std::collections::BTreeMap<u32, f64>, fallback: f64) -> Vec<f32> {
    (0..count).map(|i| stored.get(&i).copied().unwrap_or(fallback) as f32).collect()
}

impl SheetHandle for Handle {
    fn sheets(&self) -> &[SheetSummary] {
        &self.summaries
    }

    fn styles(&self) -> Vec<StyleRecord> {
        self.book.styles.clone()
    }

    fn geometry(&self, sheet: u32) -> Result<SheetGeometry, EngineError> {
        let m = self.sheet(sheet)?;
        // Sizes cover the used area; the defaults apply beyond it
        let merges =
            m.merges.iter().map(|r| CellRange { first_row: r.r0, first_col: r.c0, last_row: r.r1, last_col: r.c1 });
        Ok(SheetGeometry {
            // Single precision is enough for a size in pixels
            col_widths_css: sizes(m.used_cols, &m.col_widths, m.default_col_w),
            row_heights_css: sizes(m.used_rows, &m.row_heights, m.default_row_h),
            default_col_width_css: m.default_col_w,
            default_row_height_css: m.default_row_h,
            // Kept in order, and inside the grid
            hidden_cols: m.hidden_cols.range(..MAX_COLS).copied().collect(),
            hidden_rows: m.hidden_rows.range(..MAX_ROWS).copied().collect(),
            freeze: m.freeze,
            merges: merges.collect(),
            show_gridlines: m.show_gridlines,
            show_headings: m.show_headings,
            right_to_left: m.rtl,
            zoom: m.zoom,
            used_rows: m.used_rows,
            used_cols: m.used_cols,
        })
    }

    fn window(&self, sheet: u32, range: CellRange) -> Result<Vec<CellView>, EngineError> {
        // A window is capped, never a whole sheet
        let side = |first: u32, last: u32| i64::from(last).saturating_sub(i64::from(first)).saturating_add(1);
        let cells = side(range.first_row, range.last_row).saturating_mul(side(range.first_col, range.last_col));
        let max = self.limits.max_cell_window;
        if let Some(value) = u64::try_from(cells).ok().filter(|v| *v > max) {
            return Err(EngineError::Limit { limit: "maxCellWindow".into(), value: Some(value), max: Some(max) });
        }
        // The sheet index is checked after the cap
        let m = self.sheet(sheet)?;
        // An inverted range holds nothing
        if range.first_row > range.last_row || range.first_col > range.last_col {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        // Only stored cells: values and styled blanks
        for (&row, stored) in m.rows.range(range.first_row..=range.last_row) {
            for (&col, cell) in stored.range(range.first_col..=range.last_col) {
                let shown = self.show(cell);
                out.push(CellView {
                    row,
                    col,
                    text: shown.formatted.text,
                    numeric: shown.numeric,
                    color: shown.formatted.color.map(str::to_owned),
                    style_id: cell.style,
                    cf: None,
                    error: shown.error,
                });
            }
        }
        Ok(out)
    }

    fn objects(&self, sheet: u32) -> Result<SheetObjects, EngineError> {
        let m = self.sheet(sheet)?;
        Ok(SheetObjects { comments: m.comments.clone(), links: m.links.clone(), ..SheetObjects::default() })
    }

    fn cell_info(&self, sheet: u32, row: u32, col: u32) -> Result<CellInfo, EngineError> {
        // Addresses from outside are checked
        if row >= MAX_ROWS || col >= MAX_COLS {
            return Err(invalid("cell"));
        }
        let m = self.sheet(sheet)?;
        // A note is reported even for a cell without a value
        let note = m.comments.iter().find(|c| c.row == row && c.col == col).map(|c| c.text.clone());
        let note = note.filter(|n| !n.is_empty());
        let Some(cell) = m.rows.get(&row).and_then(|r| r.get(&col)) else {
            return Ok(CellInfo { note, ..CellInfo::default() });
        };
        // The stored value, before formatting
        let raw = match &cell.raw {
            Raw::Number(v) => js::number_to_string(*v),
            Raw::Bool(v) => if *v { "TRUE" } else { "FALSE" }.to_owned(),
            Raw::Text(v) | Raw::Error(v) => v.clone(),
            Raw::Blank => String::new(),
        };
        let formula = cell.formula.as_ref().map(|f| format!("={f}"));
        Ok(CellInfo { formula, raw, text: self.show(cell).formatted.text, note })
    }

    fn find(&self, query: &str, options: &FindOptions, cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        // The smaller of the caller's limit and the engine's
        let max = options.max_results.unwrap_or(u32::MAX).min(self.limits.max_search_results);
        let max = usize::try_from(max).unwrap_or(usize::MAX);
        let mut hits = Vec::new();
        for index in 0..u32::try_from(self.summaries.len()).unwrap_or(u32::MAX) {
            if hits.len() >= max {
                break;
            }
            if cancel.is_cancelled() {
                return Err(EngineError::Cancelled);
            }
            // Searching reaches every sheet, so each is read by the time it is searched
            let m = self.sheet(index)?;
            // Hits are in sheet order, then row by row
            'sheet: for (&row, stored) in &m.rows {
                for (&col, cell) in stored {
                    let text = self.show(cell).formatted.text;
                    if !text.is_empty() && !find_in_text(&text, query, options).is_empty() {
                        hits.push(FindHit::Cell { sheet: index, row, col, text });
                    }
                    if hits.len() >= max {
                        break 'sheet;
                    }
                }
            }
        }
        Ok(hits)
    }

    fn outline(&self) -> Vec<OutlineItem> {
        // One entry per sheet
        // Sheets are numbered as they are listed
        (0..)
            .zip(&self.summaries)
            .map(|(index, s)| OutlineItem {
                title: s.name.clone(),
                level: 1,
                target: OutlineTarget { kind: OutlineKind::Sheet, index },
                children: Vec::new(),
            })
            .collect()
    }
}
