//! One search: the pause after the last key, the question to the engine, its limits, and the answer.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use vd_contracts::{
    CancelToken, DocId, EngineDocument, EngineError, FindHit, FindOptions, OpenDocuments, OpenLimits, Origin,
    PagedHandle,
};
use vd_doc_rules::find::normalize_query;
use vd_grid_view::metrics::GridMetrics;
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobEnv, JobKey, JobSpec, Origins,
    Pool,
};

use crate::{Direction, Find, Found, step};

/// The wait after the last key: a word is searched for once, not once for each letter.
pub const TYPING_PAUSE: Duration = Duration::from_millis(150);

/// What the searches may cost.
#[derive(Clone)]
struct Limits(OpenLimits);

fn internal(origins: &'static [Origin]) -> CommandMeta {
    CommandMeta { origins: Origins::Only(origins), ..CommandMeta::default() }
}

fn pause_key(doc: DocId) -> String {
    format!("find.pause/{}", doc.0)
}

fn deadline_key(doc: DocId) -> String {
    format!("find.deadline/{}", doc.0)
}

fn job_key(doc: DocId) -> JobKey {
    JobKey(format!("find.run/{}", doc.0))
}

/// Ends whatever is on its way for a document.
pub(crate) fn stop(ctx: &mut Ctx<'_>, doc: DocId) {
    ctx.cancel_timer(&pause_key(doc));
    ctx.cancel_timer(&deadline_key(doc));
    ctx.cancel_job(&job_key(doc));
}

/// Searches for the query of the bar once the reader pauses.
pub(crate) fn plan(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    // The answer to an older query would be about something else
    stop(ctx, doc);
    let find = ctx.document_mut::<Find>(doc)?;
    // Without a query nothing is found, instead of everything
    if normalize_query(&find.query).is_empty() {
        find.reset();
        return Ok(());
    }
    find.is_searching = true;
    ctx.schedule(&pause_key(doc), TYPING_PAUSE, CommandRequest::of::<Run>(doc));
    Ok(())
}

/// The reader paused.
struct Run;

impl Command for Run {
    const ID: &'static str = "find.run";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Timer])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        let limits = ctx.slice::<Limits>()?.0;
        let missing = || EngineError::NotFound { what: "document".into() };
        let handle = ctx.slice::<OpenDocuments>()?.get(doc).ok_or_else(missing)?.handle.clone();
        let find = ctx.document::<Find>(doc)?;
        let query = normalize_query(&find.query);
        // The cap goes to the engine, which stops there
        let max_results = Some(limits.max_search_results);
        let options = FindOptions { match_case: find.match_case, max_results, ..FindOptions::default() };
        let run = move |env: &JobEnv<'_>| {
            let result = Some(search(&handle.lock(), &query, &options, env.cancel));
            CommandRequest::of::<Done>(DoneParams { doc, result })
        };
        ctx.start_job(JobSpec { pool: Pool::Io, key: Some(job_key(doc)), name: "find", run: Box::new(run) });
        // A long document can take a while, but not for ever
        let limit = Duration::from_millis(limits.max_open_millis);
        ctx.schedule(&deadline_key(doc), limit, CommandRequest::of::<TimedOut>(doc));
        Ok(())
    }
}

fn search(
    document: &EngineDocument,
    query: &str,
    options: &FindOptions,
    cancel: &CancelToken,
) -> Result<Found, EngineError> {
    // Replaced while it waited for the handle
    if cancel.is_cancelled() {
        return Err(EngineError::Cancelled);
    }
    let paged: &dyn PagedHandle = match document {
        EngineDocument::Word(handle) => &**handle,
        EngineDocument::Pdf(handle) => &**handle,
        EngineDocument::Vector(handle) => &**handle,
        EngineDocument::Design(handle) => &**handle,
        // The two that answer with a trait of their own
        EngineDocument::Slides(handle) => return capped(handle.find(query, options, cancel)?, options),
        EngineDocument::Sheet(handle) => {
            // Of each sheet with a hit, worked out once
            let mut sizes: BTreeMap<u32, GridMetrics> = BTreeMap::new();
            let mut hits = Vec::new();
            // A cell in a hidden row or column can neither be shown nor selected
            for hit in handle.find(query, options, cancel)? {
                let FindHit::Cell { sheet, row, col, .. } = hit else { continue };
                if let std::collections::btree_map::Entry::Vacant(entry) = sizes.entry(sheet) {
                    entry.insert(GridMetrics::new(handle.geometry(sheet)?));
                }
                if sizes.get(&sheet).is_some_and(|sizes| sizes.row_h(row) > 0.0 && sizes.col_w(col) > 0.0) {
                    hits.push(hit);
                }
            }
            return capped(hits, options);
        }
    };
    capped(paged.find(query, options, cancel)?, options)
}

/// No more than the cap, whatever the engine answered.
fn capped(mut hits: Vec<FindHit>, options: &FindOptions) -> Result<Found, EngineError> {
    hits.truncate(options.max_results.map_or(usize::MAX, |max| max as usize));
    Ok(Found::new(hits))
}

#[derive(Serialize, Deserialize)]
struct DoneParams {
    doc: DocId,
    #[serde(skip)]
    result: Option<Result<Found, EngineError>>,
}

/// The engine has searched.
struct Done;

impl Command for Done {
    const ID: &'static str = "find.done";
    type Params = DoneParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, DoneParams { doc, result }: DoneParams) -> Result<(), CommandError> {
        ctx.cancel_timer(&deadline_key(doc));
        // Closed meanwhile
        let Ok(find) = ctx.document_mut::<Find>(doc) else { return Ok(()) };
        find.reset();
        match result.unwrap_or(Err(EngineError::Cancelled)) {
            Ok(found) => {
                // The reader lands on a hit at once, like in every viewer
                find.fill(found);
                step(ctx, doc, Direction::Next)?;
            }
            Err(error) if error.is_gone() => {}
            Err(error) => find.failure = Some(error.describe()),
        }
        Ok(())
    }
}

/// The search took too long.
struct TimedOut;

impl Command for TimedOut {
    const ID: &'static str = "find.timedOut";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Timer])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        ctx.cancel_job(&job_key(doc));
        // Said in the bar; the next key tries again
        if let Ok(find) = ctx.document_mut::<Find>(doc) {
            find.reset();
            find.failure = Some(EngineError::Timeout { operation: "find".into() }.describe());
        }
        Ok(())
    }
}

/// The document has other text now.
pub(crate) struct Again;

impl Command for Again {
    const ID: &'static str = "find.again";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        // Closed again before its turn came
        let Ok(find) = ctx.document_mut::<Find>(doc) else { return Ok(()) };
        // The hits are at the old places
        find.reset();
        plan(ctx, doc)
    }
}

/// The document closed.
pub(crate) struct Stop;

impl Command for Stop {
    const ID: &'static str = "find.stop";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        stop(ctx, doc);
        Ok(())
    }
}

pub(crate) fn install(installer: &mut Installer, limits: OpenLimits) -> Result<(), InstallError> {
    installer.slice(Limits(limits))?;
    installer.command::<Run>()?;
    installer.command::<Done>()?;
    // What ends one early
    installer.command::<TimedOut>()?;
    installer.command::<Again>()?;
    installer.command::<Stop>()
}
