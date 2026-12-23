//! The selected cells with their formula and sums, jumps to a cell, and recalculation.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;
use vd_contracts::{CellInfo, CellRange, DocId, EngineDocument, EngineError, Origin};
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS, range_area, range_contains};
use vd_grid_view::selection::{CellAddress, SheetSelection, select_cell};
use vd_grid_view::stats::quick_stats;
use vd_kernel::i18n::t;
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobEnv, JobKey, JobSpec, Pool,
};

use crate::SheetView;
use crate::tiles::{Tiles, ask, internal, workbook};

/// Larger selections are not summed: most of their cells are not loaded, and the sum would be wrong.
pub const MAX_STAT_CELLS: u64 = 50_000;

fn deadline_key(doc: DocId) -> String {
    format!("sheet.deadline/{}", doc.0)
}

fn recalc_key(doc: DocId) -> JobKey {
    JobKey(format!("sheet.recalc/{}", doc.0))
}

/// Changes the selection of the view; `is_jump` asks the UI to scroll there.
pub(crate) fn select(view: &mut SheetView, selection: SheetSelection, is_jump: bool) {
    // What was said about another cell is not true for this one
    if view.selection.active != selection.active {
        view.info = None;
    }
    // The selection itself; the rest follows it
    view.selection = selection;
    if is_jump {
        view.reveal.number += 1;
        view.reveal.cell = selection.active;
    }
}

/// Lets everything follow the selected cells: what Ctrl+C copies, the formula bar and the sums.
pub(crate) fn follow_selection(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    let handle = workbook(ctx, doc)?.handle.clone();
    let view = ctx.document_mut::<SheetView>(doc)?;
    let Some(sheet) = view.sheet else { return Ok(()) };
    let SheetSelection { active, range } = view.selection;
    let run = move |env: &JobEnv<'_>| {
        // A cell that cannot be read has nothing to say
        let info = ask(&handle, env, |book| book.cell_info(sheet, active.row, active.col)).ok();
        CommandRequest::of::<InfoRead>(InfoParams { doc, info })
    };
    // Only the last selected cell matters
    let key = Some(JobKey(format!("sheet.info/{}", doc.0)));
    ctx.start_job(JobSpec { pool: Pool::Io, key, name: "read a cell", run: Box::new(run) });
    ctx.enqueue(CommandRequest::named("selection.cells", json!({ "doc": doc, "sheet": sheet, "range": range })));
    update_stats(ctx, doc)
}

/// Adds the selected cells up, as far as they are loaded.
pub(crate) fn update_stats(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    // Closed meanwhile
    let Ok(view) = ctx.document_mut::<SheetView>(doc) else { return Ok(()) };
    let (sheet, range) = (view.sheet, view.selection.range);
    // One cell sums up nothing
    let is_summed = (2..=MAX_STAT_CELLS).contains(&range_area(&range));
    let stats = match sheet.filter(|_| is_summed) {
        Some(sheet) => Some(quick_stats(&ctx.slice::<Tiles>()?.cells(doc, sheet, &range))),
        None => None,
    };
    ctx.document_mut::<SheetView>(doc)?.stats = stats;
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct InfoParams {
    doc: DocId,
    #[serde(skip)]
    info: Option<CellInfo>,
}

struct InfoRead;

impl Command for InfoRead {
    const ID: &'static str = "sheet.infoRead";
    type Params = InfoParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, InfoParams { doc, info }: InfoParams) -> Result<(), CommandError> {
        // Closed meanwhile
        if let Ok(view) = ctx.document_mut::<SheetView>(doc) {
            // Of the last selected cell: the key of the job sees to that
            // Of the last selected cell: the key of the job sees to that
            view.info = info;
        }
        Ok(())
    }
}

fn check_cell(row: u32, col: u32) -> Result<CellAddress, EngineError> {
    let is_inside = row < MAX_ROWS && col < MAX_COLS;
    is_inside.then_some(CellAddress { row, col }).ok_or_else(|| EngineError::Validation { field: "cell".into() })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectParams {
    pub doc: DocId,
    /// The active cell. It stays where it is while the range is extended.
    pub row: u32,
    pub col: u32,
    /// Everything that is selected, the active cell among it.
    pub range: CellRange,
}

/// Selects cells of the sheet on screen.
pub struct Select;

impl Command for Select {
    const ID: &'static str = "sheet.select";
    type Params = SelectParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, SelectParams { doc, row, col, range }: SelectParams) -> Result<(), CommandError> {
        workbook(ctx, doc)?;
        // Inside the grid, both ends
        let active = check_cell(row, col)?;
        check_cell(range.last_row, range.last_col)?;
        // The other end of the range is on or before the active cell
        if !range_contains(&range, row, col) {
            return Err(EngineError::Validation { field: "range".into() }.into());
        }
        select(ctx.document_mut::<SheetView>(doc)?, SheetSelection { active, range }, false);
        follow_selection(ctx, doc)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoToParams {
    pub doc: DocId,
    pub sheet: u32,
    pub row: u32,
    pub col: u32,
}

/// Selects a cell of any sheet and scrolls to it: the Go to box, a link, a search hit.
pub struct GoTo;

impl Command for GoTo {
    const ID: &'static str = "sheet.goTo";
    type Params = GoToParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, GoToParams { doc, sheet, row, col }: GoToParams) -> Result<(), CommandError> {
        // The number can come from a link in the file
        if workbook(ctx, doc)?.sheets.len() <= sheet as usize {
            return Err(EngineError::Validation { field: "sheet".into() }.into());
        }
        let cell = check_cell(row, col)?;
        let view = ctx.document_mut::<SheetView>(doc)?;
        if view.sheet == Some(sheet) {
            select(view, select_cell(cell), true);
            return follow_selection(ctx, doc);
        }
        // On another sheet: once that one is on screen
        view.jump = Some((sheet, cell));
        ctx.enqueue(CommandRequest::named("view.sheet", json!({ "doc": doc, "sheet": sheet })));
        Ok(())
    }
}

/// Works out every formula again. Never done by itself: the file shows what it was saved with.
pub struct Recalc;

impl Command for Recalc {
    const ID: &'static str = "sheet.recalc";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        let handle = workbook(ctx, doc)?.handle.clone();
        let limit = Duration::from_millis(ctx.slice::<Tiles>()?.limits.max_open_millis);
        let view = ctx.document_mut::<SheetView>(doc)?;
        // A second click while it runs changes nothing
        if view.is_recalculating {
            return Ok(());
        }
        view.is_recalculating = true;
        view.failure = None;
        let run = move |env: &JobEnv<'_>| {
            // An engine without it says so before it is asked
            let result = if env.engine.capabilities().sheet.recalc {
                match &mut *handle.lock() {
                    EngineDocument::Sheet(book) => book.recalc(None, env.cancel),
                    _ => Err(EngineError::Validation { field: "kind".into() }),
                }
            } else {
                Err(EngineError::UnsupportedOnPlatform { feature: "sheet.recalc".into() })
            };
            CommandRequest::of::<Recalculated>(RecalcParams { doc, result: Some(result) })
        };
        let key = Some(recalc_key(doc));
        ctx.start_job(JobSpec { pool: Pool::Io, key, name: "recalculate", run: Box::new(run) });
        // The formulas of a file can be made to take for ever
        ctx.schedule(&deadline_key(doc), limit, CommandRequest::of::<TimedOut>(doc));
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct RecalcParams {
    doc: DocId,
    #[serde(skip)]
    result: Option<Result<(), EngineError>>,
}

struct Recalculated;

impl Command for Recalculated {
    const ID: &'static str = "sheet.recalculated";
    type Params = RecalcParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, RecalcParams { doc, result }: RecalcParams) -> Result<(), CommandError> {
        // It ended in time
        ctx.cancel_timer(&deadline_key(doc));
        // Closed meanwhile
        let Ok(view) = ctx.document_mut::<SheetView>(doc) else { return Ok(()) };
        view.is_recalculating = false;
        match result.unwrap_or(Err(EngineError::Cancelled)) {
            Ok(()) => {
                // The revision grows, and with it every cell is read again
                ctx.enqueue(CommandRequest::named("documents.refresh", json!({ "doc": doc, "is_stale": true })));
                let done = json!({ "message": t("ui.recalculated", &[]), "level": "success" });
                ctx.enqueue(CommandRequest::named("notifications.show", done));
            }
            Err(error) => view.failure = Some(error.describe()),
        }
        Ok(())
    }
}

/// The recalculation took too long.
struct TimedOut;

impl Command for TimedOut {
    const ID: &'static str = "sheet.timedOut";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Timer])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        // The engine sees the cancel and stops; what it answers is not waited for
        ctx.cancel_job(&recalc_key(doc));
        if let Ok(view) = ctx.document_mut::<SheetView>(doc) {
            view.is_recalculating = false;
            view.failure = Some(EngineError::Timeout { operation: "recalc".into() }.describe());
        }
        Ok(())
    }
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    installer.command::<Select>()?;
    installer.command::<GoTo>()?;
    installer.command::<InfoRead>()?;
    // Recalculation
    installer.command::<Recalc>()?;
    installer.command::<Recalculated>()?;
    installer.command::<TimedOut>()
}
