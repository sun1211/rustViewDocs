//! The sheet handle over a parsed workbook (`$SRC` `sheet/handle.ts`). Sheets are data: the app draws the grid.

use std::sync::OnceLock;

use vd_contracts::{
    Bitmap, CancelToken, CellInfo, CellRange, CellView, CivilDateTime, DocumentInfo, DocumentKind, Drawing,
    EngineError, FindHit, FindOptions, HandleBase, OpenLimits, OutlineItem, OutlineKind, OutlineLine, OutlineTarget,
    RectCss, SheetChart, SheetGeometry, SheetHandle, SheetImage, SheetObjects, SheetOutline, SheetPicture,
    SheetSummary, Sparkline, StyleRecord, Warning,
};
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS};
use vd_doc_rules::find::find_in_text;
use vd_engine_base::js;

use super::cf::{CfCache, CfEvaluator};
use super::formula::recalc::recalc_workbook;
use super::geometry::Rect;
use super::metafile_draw::{is_metafile_mime, metafile_primitives};
use super::model::{Anchor, Cell, Drawn, DrawnKind, Level, Raw, Rng, SheetModel, Spark, Workbook};
use super::numfmt::{Formatted, NumFormat, Value};
use super::picture::{Placed, SheetDrawing};
use super::shapes::{EMU_PER_PX, SHAPE_PAD, shapes_drawing};
use crate::chart::chart_drawing;

/// A drawn object larger than this many px on a side is left out: the size is hostile.
const MAX_OBJECT_PX: f64 = 8000.0;
/// Values shown by one sparkline.
const MAX_SPARK_VALUES: usize = 512;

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
    /// What the conditional formats of each sheet computed.
    cf: Vec<CfCache>,
    drawing: SheetDrawing,
    now: CivilDateTime,
}

/// Creates the sheet handle. `encrypted` says that a wrapper around the file was already decrypted.
#[must_use]
pub fn create_sheet_handle(
    book: Workbook,
    limits: OpenLimits,
    encrypted: bool,
    now: CivilDateTime,
    mut drawing: SheetDrawing,
) -> Box<dyn SheetHandle> {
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
    let cf = book.sheets.iter().map(|_| CfCache::default()).collect();
    // Nothing is placed before a sheet is shown
    drawing.placed = book.sheets.iter().map(|_| OnceLock::new()).collect();
    Box::new(Handle { book, limits, info, summaries, formats, cf, drawing, now })
}

fn invalid(field: &str) -> EngineError {
    EngineError::Validation { field: field.into() }
}

impl Handle {
    fn sheet(&self, index: u32) -> Result<&SheetModel, EngineError> {
        let model = usize::try_from(index).ok().and_then(|i| self.book.model(i));
        model.ok_or_else(|| invalid("sheet"))
    }

    /// Charts and pictures at their places, reckoned once: no recalculation changes them.
    fn placed(&self, sheet: u32, m: &SheetModel) -> Result<&Placed, EngineError> {
        let slot = usize::try_from(sheet).ok().and_then(|at| self.drawing.placed.get(at));
        Ok(slot.ok_or_else(|| invalid("sheet"))?.get_or_init(|| place_all(m)))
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

    /// A sparkline with the values of its range, row by row; what is no number is a gap (NaN).
    fn sparkline(&self, own: &SheetModel, s: &Spark) -> Sparkline {
        // The range may lie on another sheet, named exactly
        let source = match s.sheet.as_deref().filter(|name| !name.is_empty()) {
            Some(name) => self.book.sheets.iter().position(|x| x.summary.name == name).and_then(|i| self.book.model(i)),
            None => Some(own),
        };
        let value = |row, col| match source.and_then(|m| m.rows.get(&row)?.get(&col)) {
            Some(Cell { raw: Raw::Number(v), .. }) => *v,
            _ => f64::NAN,
        };
        // Cut off after the last value that is shown
        let r = s.range;
        let cells = (r.r0..=r.r1).flat_map(|row| (r.c0..=r.c1).map(move |col| (row, col)));
        let values = cells.take(MAX_SPARK_VALUES).map(|(row, col)| value(row, col)).collect();
        Sparkline { row: s.row, col: s.col, kind: s.kind, values, color: s.color.clone() }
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

/// Where rows or columns start, in px: hidden ones take no room, and past the used area all have the default size.
struct Starts {
    prefix: Vec<f64>,
    default: f64,
}

impl Starts {
    fn new(used: u32, default: f64, size: impl Fn(u32) -> f64) -> Self {
        let mut prefix = vec![0.0];
        let mut at = 0.0;
        // One past the used area
        for i in 0..=used {
            at += size(i);
            // The running sum is where the next one starts
            prefix.push(at);
        }
        Self { prefix, default }
    }

    /// `None` for what is no index.
    fn at(&self, i: f64) -> Option<f64> {
        let last = self.prefix.len().saturating_sub(1) as f64;
        // Past the prefix sums the default size goes on
        if i > last {
            return self.prefix.last().map(|end| end + (i - last) * self.default);
        }
        (i >= 0.0 && i.fract() == 0.0).then(|| self.prefix.get(i as usize)).flatten().copied()
    }
}

/// The rectangle of an anchor in sheet px; `None` when it is incomplete or its numbers are none.
fn anchor_rect(a: &Anchor, cols: &Starts, rows: &Starts) -> Option<Rect> {
    let size = a.ext.map(|e| e.map(|v| v / EMU_PER_PX));
    // Without a cell the anchor gives a position on the sheet
    let Some(from) = a.from else {
        let ([x, y], [w, h]) = (a.pos?.map(|v| v / EMU_PER_PX), size?);
        return Some(Rect { x, y, w, h });
    };
    let place = |col: f64, col_off: f64, row: f64, row_off: f64| {
        Some([cols.at(col)? + col_off / EMU_PER_PX, rows.at(row)? + row_off / EMU_PER_PX])
    };
    // The offsets into the cell are EMU
    let [x, y] = place(from.col, from.col_off, from.row, from.row_off)?;
    // Between two cells an object is at least a pixel wide and high
    let [w, h] = match a.to {
        Some(to) => {
            let [right, bottom] = place(to.col, to.col_off, to.row, to.row_off)?;
            [(right - x).max(1.0), (bottom - y).max(1.0)]
        }
        None => size?,
    };
    Some(Rect { x, y, w, h })
}

fn rect_css(r: Rect) -> RectCss {
    RectCss { x: r.x, y: r.y, w: r.w, h: r.h }
}

/// One drawn object at its place: a picture stays encoded, everything else becomes a drawing.
fn place(object: &Drawn, at: Rect, out: &mut Placed) {
    let (w, h) = (at.w, at.h);
    if !(at.x.is_finite() && at.y.is_finite()) || w > MAX_OBJECT_PX || h > MAX_OBJECT_PX {
        return;
    }
    // Shapes may be hairlines: a level connector has no height
    let flat = w < 2.0 || h < 2.0;
    let mut draw = |rect: Rect, title, drawing| out.charts.push(SheetChart { rect: rect_css(rect), title, drawing });
    match &object.kind {
        DrawnKind::Shapes(shapes) => {
            // Its drawing has a margin, so its place grows by the same
            let pad = SHAPE_PAD * 2.0;
            let around = Rect { x: at.x - SHAPE_PAD, y: at.y - SHAPE_PAD, w: w + pad, h: h + pad };
            draw(around, None, shapes_drawing(shapes, w, h));
        }
        _ if flat => {}
        DrawnKind::Image { mime, bytes } if is_metafile_mime(mime) => {
            // One that cannot be read is left out
            if let Some(items) = metafile_primitives(bytes, Rect { x: 0.0, y: 0.0, w, h }) {
                draw(at, None, Drawing { width: w, height: h, items });
            }
        }
        DrawnKind::Image { mime, bytes } => {
            let (mime, bytes) = ((*mime).to_owned(), bytes.clone());
            out.images.push(SheetImage { rect: rect_css(at), mime, bytes });
        }
        // A chart is drawn at the size of its anchor
        DrawnKind::Chart(chart) => {
            let chart = chart_drawing(chart, w, h);
            draw(at, chart.title.filter(|t| !t.is_empty()), chart.drawing);
        }
    }
}

fn place_all(m: &SheetModel) -> Placed {
    let mut out = Placed::default();
    // Where rows and columns start matters only to what is drawn
    if !m.drawings.is_empty() {
        // A hidden row or column takes no room
        let size = |hidden: bool, stored: Option<&f64>, default| match stored {
            _ if hidden => 0.0,
            stored => stored.copied().unwrap_or(default),
        };
        let cols = Starts::new(m.used_cols, m.default_col_w, |c| {
            size(m.hidden_cols.contains(&c), m.col_widths.get(&c), m.default_col_w)
        });
        let rows = Starts::new(m.used_rows, m.default_row_h, |r| {
            size(m.hidden_rows.contains(&r), m.row_heights.get(&r), m.default_row_h)
        });
        // An anchor without a place draws nothing
        for object in &m.drawings {
            if let Some(at) = anchor_rect(&object.anchor, &cols, &rows) {
                place(object, at, &mut out);
            }
        }
    }
    out
}

fn cell_range(r: &Rng) -> CellRange {
    CellRange { first_row: r.r0, first_col: r.c0, last_row: r.r1, last_col: r.c1 }
}

fn levels(stored: &std::collections::BTreeMap<u32, Level>) -> Vec<OutlineLine> {
    stored.iter().map(|(index, l)| OutlineLine { index: *index, level: l.level, collapsed: l.collapsed }).collect()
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
        // Conditional formats are evaluated for the cells asked for, and no others
        let index = usize::try_from(sheet).unwrap_or(usize::MAX);
        let cache = self.cf.get(index).ok_or_else(|| invalid("sheet"))?;
        let display = |cell: &Cell| self.show(cell).formatted.text;
        let formats = CfEvaluator { book: &self.book, sheet: index, model: m, cache, display: &display };
        // An inverted range holds nothing
        if range.first_row > range.last_row || range.first_col > range.last_col {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        // Only stored cells: values and styled blanks
        for (&row, stored) in m.rows.range(range.first_row..=range.last_row) {
            for (&col, cell) in stored.range(range.first_col..=range.last_col) {
                let shown = self.show(cell);
                let cf = formats.evaluate(row, col, cell);
                // A bar or icon may stand alone
                let hidden = cf.as_ref().is_some_and(|cf| cf.hide_value == Some(true));
                out.push(CellView {
                    row,
                    col,
                    text: if hidden { String::new() } else { shown.formatted.text },
                    numeric: shown.numeric,
                    color: shown.formatted.color.map(str::to_owned),
                    style_id: cell.style,
                    cf,
                    error: shown.error,
                });
            }
        }
        Ok(out)
    }

    fn objects(&self, sheet: u32) -> Result<SheetObjects, EngineError> {
        let m = self.sheet(sheet)?;
        let placed = self.placed(sheet, m)?;
        Ok(SheetObjects {
            charts: placed.charts.clone(),
            images: placed.images.clone(),
            // Cloned as they were read
            comments: m.comments.clone(),
            links: m.links.clone(),
            sparklines: m.sparks.iter().map(|s| self.sparkline(m, s)).collect(),
            // Tables, filters and groups are shown, not applied
            tables: m.tables.clone(),
            auto_filters: m.auto_filter.iter().map(cell_range).collect(),
            outline: SheetOutline { rows: levels(&m.row_levels), cols: levels(&m.col_levels) },
        })
    }

    fn picture(
        &self,
        sheet: u32,
        picture: SheetPicture,
        scale: f64,
        cancel: &CancelToken,
    ) -> Result<Bitmap, EngineError> {
        let placed = self.placed(sheet, self.sheet(sheet)?)?;
        self.drawing.draw(placed, picture, scale, cancel)
    }

    fn recalc(&mut self, sheet: Option<u32>, cancel: &CancelToken) -> Result<(), EngineError> {
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        // An unknown sheet is refused before anything is touched
        let only = sheet.map(|s| self.sheet(s).map(|_| usize::try_from(s).unwrap_or(usize::MAX))).transpose()?;
        let result = recalc_workbook(&mut self.book, only, self.now, &|| cancel.is_cancelled());
        // Rules look at the new values from now on, also after a pass that was stopped
        self.cf = self.cf.iter().map(|_| CfCache::default()).collect();
        result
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
