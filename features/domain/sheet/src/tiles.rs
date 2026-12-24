//! The cells on screen: which tiles they are in, fetching those once, and keeping no more than a cap.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::json;
use vd_contracts::{
    CellRange, CellView, DocId, DocumentKind, EngineDocument, EngineError, OpenDocument, OpenDocuments, OpenLimits,
    Origin, SharedHandle,
};
use vd_doc_rules::a1::range_contains;
use vd_doc_rules::lru::LruCache;
use vd_grid_view::metrics::GridMetrics;
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobEnv, JobKey, JobSpec, Origins,
    Pool,
};

use crate::commands::{follow_selection, select, update_stats};
use crate::pictures::{self, Looked};
use crate::{SheetData, SheetView};

/// The engine keeps sheets in bands of this many rows, so a tile never needs two of them.
const TILE_ROWS: u32 = 64;
const TILE_COLS: u32 = 32;
/// Tiles kept at once (about 520,000 cells): scrolling through a huge sheet must not end with all of it in memory.
pub const MAX_TILES: u64 = 256;
/// Fetched around what is on screen, so that a short scroll finds its cells ready.
const MARGIN_ROWS: u32 = 40;
const MARGIN_COLS: u32 = 8;
/// On screen at once, at most. The largest screen at the smallest zoom shows about 400; only a file whose columns have
/// no width reaches this, and would otherwise ask for all its billions of cells.
const MAX_SEEN: usize = 1024;

/// For commands that only this feature's own jobs, timers and handlers may run.
pub(crate) fn internal(origins: &'static [Origin]) -> CommandMeta {
    CommandMeta { origins: Origins::Only(origins), ..CommandMeta::default() }
}

/// An open workbook; a document without cells is refused.
pub(crate) fn workbook(ctx: &Ctx<'_>, doc: DocId) -> Result<Arc<OpenDocument>, CommandError> {
    let missing = || EngineError::NotFound { what: "document".into() };
    let document = ctx.slice::<OpenDocuments>()?.get(doc).cloned().ok_or_else(missing)?;
    // Pages have a viewer of their own
    if document.kind != DocumentKind::Sheet {
        return Err(EngineError::Validation { field: "kind".into() }.into());
    }
    Ok(document)
}

/// Asks the workbook behind `handle`.
pub(crate) fn ask<T>(
    handle: &SharedHandle,
    env: &JobEnv<'_>,
    question: impl FnOnce(&dyn vd_contracts::SheetHandle) -> Result<T, EngineError>,
) -> Result<T, EngineError> {
    let document = handle.lock();
    // Nobody waits for it any longer: the wait for the handle can have been long
    if env.cancel.is_cancelled() {
        return Err(EngineError::Cancelled);
    }
    // Only a workbook gets here, see `workbook`
    match &*document {
        EngineDocument::Sheet(sheet) => question(&**sheet),
        _ => Err(EngineError::Validation { field: "kind".into() }),
    }
}

/// 64 rows by 32 columns of one sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Place {
    doc: DocId,
    sheet: u32,
    row: u32,
    col: u32,
}

impl Place {
    fn key(self) -> String {
        format!("{}:{}:{}:{}", self.doc.0, self.sheet, self.row, self.col)
    }

    fn job(self) -> JobKey {
        JobKey(format!("sheet.tile/{}", self.key()))
    }

    fn range(self) -> CellRange {
        // Tiles start inside the grid, so neither sum can overflow
        let (first_row, first_col) = (self.row * TILE_ROWS, self.col * TILE_COLS);
        CellRange { first_row, first_col, last_row: first_row + TILE_ROWS - 1, last_col: first_col + TILE_COLS - 1 }
    }
}

/// The cells of one tile, by row and column.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile(Vec<CellView>);

impl Tile {
    fn new(mut cells: Vec<CellView>, range: &CellRange) -> Self {
        // What the engine answers beside the question is not kept: it would never be found again
        cells.retain(|cell| range_contains(range, cell.row, cell.col));
        cells.sort_by_key(|cell| (cell.row, cell.col));
        Self(cells)
    }

    /// A cell with content or a style of its own.
    #[must_use]
    pub fn cell(&self, row: u32, col: u32) -> Option<&CellView> {
        let at = self.0.binary_search_by_key(&(row, col), |cell| (cell.row, cell.col)).ok()?;
        self.0.get(at)
    }
}

/// The cells of all open workbooks that are kept.
#[derive(Clone)]
pub struct Tiles {
    pub(crate) limits: OpenLimits,
    cache: LruCache<Arc<Tile>>,
    /// On their way.
    reading: BTreeSet<Place>,
    /// On screen or just beside it; pinned in the cache.
    seen: BTreeMap<DocId, BTreeSet<Place>>,
}

impl Tiles {
    pub(crate) fn new(limits: OpenLimits) -> Self {
        // Every tile counts as one
        let cache = LruCache::new(MAX_TILES, |_| 1);
        Self { limits, cache, reading: BTreeSet::new(), seen: BTreeMap::new() }
    }

    /// The tile that holds a cell, once it is read. For drawing: one look for many cells.
    #[must_use]
    pub fn tile(&self, doc: DocId, sheet: u32, row: u32, col: u32) -> Option<&Tile> {
        let place = Place { doc, sheet, row: row / TILE_ROWS, col: col / TILE_COLS };
        self.cache.peek(&place.key()).map(|tile| &**tile)
    }

    /// One cell, if it is read and has content or a style.
    #[must_use]
    pub fn cell(&self, doc: DocId, sheet: u32, row: u32, col: u32) -> Option<&CellView> {
        self.tile(doc, sheet, row, col)?.cell(row, col)
    }

    /// The cells of a range that are read, as far as the sheet is used. The caller limits the range.
    pub(crate) fn cells(&self, doc: DocId, sheet: u32, range: &CellRange) -> Vec<CellView> {
        self.cells_in(doc, sheet, *range).cloned().collect()
    }

    /// The same without copies, for drawing.
    pub fn cells_in(&self, doc: DocId, sheet: u32, range: CellRange) -> impl Iterator<Item = &CellView> {
        // Tile by tile: a column of a whole sheet has few tiles and many cells
        let tiles = tiles_of(doc, sheet, range).filter_map(|place| self.cache.peek(&place.key()));
        tiles.flat_map(|tile| &tile.0).filter(move |cell| range_contains(&range, cell.row, cell.col))
    }

    /// How many tiles are kept.
    #[must_use]
    pub fn count(&self) -> usize {
        self.cache.len()
    }
}

/// The tiles that a range touches; none for an inverted one.
fn tiles_of(doc: DocId, sheet: u32, range: CellRange) -> impl Iterator<Item = Place> {
    let is_empty = range.last_row < range.first_row || range.last_col < range.first_col;
    let cols = range.first_col / TILE_COLS..=range.last_col / TILE_COLS;
    // Row by row, so the tiles are fetched from the top
    let rows = range.first_row / TILE_ROWS..=range.last_row / TILE_ROWS;
    let rows = (!is_empty).then_some(rows).into_iter().flatten();
    rows.flat_map(move |row| cols.clone().map(move |col| Place { doc, sheet, row, col }))
}

/// Everything around `ranges` that the sheet uses: its empty rest needs no requests.
fn wanted(doc: DocId, sheet: u32, ranges: &[CellRange], data: &SheetData) -> BTreeSet<Place> {
    let geometry = data.metrics.geometry();
    let used = |range: &CellRange| {
        // An empty sheet has no last cell
        let last_row = range.last_row.saturating_add(MARGIN_ROWS).min(geometry.used_rows.checked_sub(1)?);
        let last_col = range.last_col.saturating_add(MARGIN_COLS).min(geometry.used_cols.checked_sub(1)?);
        // The margin on the other two sides
        let first_row = range.first_row.saturating_sub(MARGIN_ROWS);
        let first_col = range.first_col.saturating_sub(MARGIN_COLS);
        Some(CellRange { first_row, first_col, last_row, last_col })
    };
    ranges.iter().filter_map(used).flat_map(|range| tiles_of(doc, sheet, range)).take(MAX_SEEN).collect()
}

/// Makes `seen` the tiles that are on screen: asks for the missing ones and stops the reading of those that left.
fn follow(ctx: &mut Ctx<'_>, doc: DocId, seen: BTreeSet<Place>) -> Result<Vec<Place>, CommandError> {
    let tiles = ctx.slice_mut::<Tiles>()?;
    // The new pins first, or a tile that stays could go between the two
    for place in &seen {
        tiles.cache.pin(&place.key());
        tiles.cache.get(&place.key());
    }
    for place in tiles.seen.insert(doc, seen.clone()).unwrap_or_default() {
        tiles.cache.unpin(&place.key());
    }
    // Scrolled past before their turn came
    let left: Vec<Place> =
        tiles.reading.iter().copied().filter(|place| place.doc == doc && !seen.contains(place)).collect();
    tiles.reading.retain(|place| !left.contains(place));
    let missing: Vec<Place> = seen.into_iter().filter(|place| !tiles.cache.has(&place.key())).collect();
    // Only what is not on its way yet
    let missing = missing.into_iter().filter(|place| tiles.reading.insert(*place)).collect();
    for place in left {
        ctx.cancel_job(&place.job());
    }
    Ok(missing)
}

/// The cells of a sheet that are on screen. Sent when they change, and with the first frame of a tab.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LookParams {
    pub doc: DocId,
    /// The tab that is open, as `view` says.
    pub sheet: u32,
    /// The scrolling part first, then the frozen strips; empty until the sizes of the sheet are known.
    pub ranges: Vec<CellRange>,
    /// Device pixels per CSS px, for the charts and pictures.
    pub scale: f64,
}

pub struct Look;

impl Command for Look {
    const ID: &'static str = "sheet.look";
    type Params = LookParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, LookParams { doc, sheet, ranges, scale }: LookParams) -> Result<(), CommandError> {
        let document = workbook(ctx, doc)?;
        // The tab may be one of an older version
        if document.sheets.len() <= sheet as usize {
            return Err(EngineError::Validation { field: "sheet".into() }.into());
        }
        if ctx.document_mut::<SheetView>(doc)?.sheet != Some(sheet) {
            show(ctx, doc, sheet)?;
        }
        // Without the sizes nobody knows how far the sheet goes
        let data = ctx.document_mut::<SheetView>(doc)?.data.clone();
        let seen = data.map(|data| wanted(doc, sheet, &ranges, &data)).unwrap_or_default();
        // The missing ones, each in a job of its own
        for place in follow(ctx, doc, seen)? {
            read_tile(ctx, place, document.handle.clone());
        }
        // Pictures lie over the scrolling part
        ctx.document_mut::<SheetView>(doc)?.looked = Looked { body: ranges.first().copied(), scale };
        pictures::follow(ctx, doc)
    }
}

/// Another sheet comes on screen.
fn show(ctx: &mut Ctx<'_>, doc: DocId, sheet: u32) -> Result<(), CommandError> {
    let view = ctx.document_mut::<SheetView>(doc)?;
    view.sheet = Some(sheet);
    view.failure = None;
    view.data = view.read.get(&sheet).cloned();
    let is_missing = view.data.is_none();
    // At A1, unless a jump was aimed at it; one that was aimed elsewhere is over
    let jump = view.jump.take().filter(|(at, _)| *at == sheet).map(|(_, cell)| cell);
    select(view, vd_grid_view::selection::select_cell(jump.unwrap_or_default()), jump.is_some());
    pictures::clear(ctx, doc)?;
    // Shown before: nothing to wait for
    if is_missing {
        read_data(ctx, doc)?;
    }
    follow_selection(ctx, doc)
}

/// Reads sizes, styles and objects of the sheet on screen.
fn read_data(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    let handle = workbook(ctx, doc)?.handle.clone();
    let Some(sheet) = ctx.document_mut::<SheetView>(doc)?.sheet else { return Ok(()) };
    let run = move |env: &JobEnv<'_>| {
        let read = |book: &dyn vd_contracts::SheetHandle| {
            // Adding up the sizes of a million rows is work as well, so it is done here
            let metrics = GridMetrics::new(book.geometry(sheet)?);
            Ok(Arc::new(SheetData { metrics, styles: book.styles(), objects: book.objects(sheet)? }))
        };
        let result = Some(ask(&handle, env, read));
        CommandRequest::of::<DataRead>(DataParams { doc, sheet, result })
    };
    // The sheet that is on screen now is the only one that anybody waits for
    let key = Some(JobKey(format!("sheet.data/{}", doc.0)));
    ctx.start_job(JobSpec { pool: Pool::Io, key, name: "read a sheet", run: Box::new(run) });
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct DataParams {
    doc: DocId,
    sheet: u32,
    #[serde(skip)]
    result: Option<Result<Arc<SheetData>, EngineError>>,
}

struct DataRead;

impl Command for DataRead {
    const ID: &'static str = "sheet.dataRead";
    type Params = DataParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, DataParams { doc, sheet, result }: DataParams) -> Result<(), CommandError> {
        // Closed while it was read
        let Ok(view) = ctx.document_mut::<SheetView>(doc) else { return Ok(()) };
        match result.unwrap_or(Err(EngineError::Cancelled)) {
            Ok(data) => {
                view.read.insert(sheet, data.clone());
                view.data = Some(data);
            }
            Err(error) if error.is_gone() => return Ok(()),
            Err(error) => view.failure = Some(error.describe()),
        }
        // Another version may have other pictures in the same places
        pictures::clear(ctx, doc)?;
        pictures::follow(ctx, doc)?;
        // A sheet that is damaged is found out only now, and the document has something more to warn about
        ctx.enqueue(CommandRequest::named("documents.refresh", json!({ "doc": doc })));
        Ok(())
    }
}

fn read_tile(ctx: &mut Ctx<'_>, place: Place, handle: SharedHandle) {
    let run = move |env: &JobEnv<'_>| {
        let range = place.range();
        // Put in order here, not on the thread that draws
        let result = ask(&handle, env, |book| book.window(place.sheet, range));
        let result = Some(result.map(|cells| Arc::new(Tile::new(cells, &range))));
        CommandRequest::of::<TileRead>(TileParams { place, result })
    };
    // One job for each tile: they come one by one, and leave one by one
    let key = Some(place.job());
    ctx.start_job(JobSpec { pool: Pool::Io, key, name: "read cells", run: Box::new(run) });
}

#[derive(Serialize, Deserialize)]
struct TileParams {
    place: Place,
    #[serde(skip)]
    result: Option<Result<Arc<Tile>, EngineError>>,
}

struct TileRead;

impl Command for TileRead {
    const ID: &'static str = "sheet.tileRead";
    type Params = TileParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, TileParams { place, result }: TileParams) -> Result<(), CommandError> {
        let tiles = ctx.slice_mut::<Tiles>()?;
        tiles.reading.remove(&place);
        // Cells that cannot be read stay empty: asking again would fail again, with every frame
        let tile = match result.unwrap_or(Err(EngineError::Cancelled)) {
            Ok(tile) => tile,
            Err(error) if error.is_gone() => return Ok(()),
            Err(_) => Arc::default(),
        };
        tiles.cache.set(&place.key(), tile);
        // The sum of the selected cells may grow by those that came
        update_stats(ctx, place.doc)
    }
}

/// Reads a workbook again that was recalculated or loaded in another way.
pub(crate) struct Again;

impl Command for Again {
    const ID: &'static str = "sheet.again";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        // Pages have no cells
        if workbook(ctx, doc).is_err() {
            return Ok(());
        }
        // What is on screen stays on screen, with new values
        let seen = ctx.slice::<Tiles>()?.seen.get(&doc).cloned().unwrap_or_default();
        forget(ctx, doc)?;
        let view = ctx.document_mut::<SheetView>(doc)?;
        view.read.clear();
        if view.sheet.is_some() {
            // The old sizes and styles serve until the new ones are there
            read_data(ctx, doc)?;
            follow_selection(ctx, doc)?;
        }
        let handle = workbook(ctx, doc)?.handle.clone();
        for place in follow(ctx, doc, seen)? {
            read_tile(ctx, place, handle.clone());
        }
        Ok(())
    }
}

/// Drops the cells of a document and stops reading them.
fn forget(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    let left = follow(ctx, doc, BTreeSet::new())?;
    debug_assert!(left.is_empty(), "nothing is wanted, so nothing is missing");
    let tiles = ctx.slice_mut::<Tiles>()?;
    tiles.seen.remove(&doc);
    // The colon keeps document 1 from standing for 12
    tiles.cache.delete_prefix(&format!("{}:", doc.0));
    Ok(())
}

/// A document closed.
pub(crate) struct Forget;

impl Command for Forget {
    const ID: &'static str = "sheet.forget";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        forget(ctx, doc)
    }
}

/// The computer goes to sleep: only the cells on screen are kept.
pub(crate) struct Release;

impl Command for Release {
    const ID: &'static str = "sheet.release";
    type Params = ();
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        // The pins hold what is on screen
        ctx.slice_mut::<Tiles>()?.cache.trim_to(0.0);
        Ok(())
    }
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    installer.command::<Look>()?;
    // What the engine answers
    installer.command::<DataRead>()?;
    installer.command::<TileRead>()?;
    // What follows from events
    installer.command::<Again>()?;
    installer.command::<Forget>()?;
    installer.command::<Release>()
}
