//! Which documents are read, one at a time, and when their text is thrown away.

use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use vd_contracts::{DocId, IndexState, OpenDocuments, Origin};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobEnv, JobKey, JobSpec, Pool,
};
use vd_viewer_model::host_policy::yield_to_host;

use crate::{Known, Rules, Search, Source, ask, internal};

fn job_key(doc: DocId) -> JobKey {
    JobKey(format!("search.read/{}", doc.0))
}

/// Search is in use from now on: every open document is read, and every one that opens later.
pub struct Prepare;

impl Command for Prepare {
    const ID: &'static str = "search.prepare";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        prepare(ctx)
    }
}

pub(crate) fn prepare(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    ctx.slice_mut::<Search>()?.is_warm = true;
    let open: Vec<DocId> = ctx.slice::<OpenDocuments>()?.list.iter().map(|document| document.id).collect();
    // Those it knows already are left alone
    open.into_iter().try_for_each(|doc| add(ctx, doc))?;
    go_on(ctx)
}

/// Puts a document at the end of the line, unless it is known.
fn add(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    let name = ctx.slice::<OpenDocuments>()?.get(doc).map(|document| document.name.clone());
    // Closed again before its turn came
    let Some(name) = name else { return Ok(()) };
    if ctx.slice::<Search>()?.documents.iter().any(|known| known.doc == doc) {
        return Ok(());
    }
    // It waits for its turn
    ctx.slice_mut::<Search>()?.documents.push(Known { doc, name, state: IndexState::Pending });
    changed(ctx)
}

/// The state of a document changed: an answer that is on screen may miss something.
fn changed(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    ctx.slice_mut::<Search>()?.revision += 1;
    ask::again(ctx)
}

/// Reads the next document in line. One at a time: reading takes a thread, and pages on screen need the others.
fn go_on(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    let search = ctx.slice::<Search>()?;
    let is_busy = search.documents.iter().any(|known| known.state == IndexState::Indexing);
    // The first that waits
    let next = search.documents.iter().find(|known| known.state == IndexState::Pending).filter(|_| !is_busy);
    let Some(doc) = next.map(|known| known.doc) else { return Ok(()) };
    let (index, limits) = (search.index.clone(), search.limits);
    let Some(document) = ctx.slice::<OpenDocuments>()?.get(doc).cloned() else { return Ok(()) };
    set(ctx, doc, IndexState::Indexing)?;
    // The job gets the document and never its path
    let source = Source { doc, name: document.name.clone(), kind: document.kind, handle: document.handle.clone() };
    let run = move |env: &JobEnv<'_>| {
        // While a page is waiting for this document, reading waits too, but never for long
        let give_way = || yield_to_host(|| source.handle.waiting(), pause);
        let now = || env.platform.clock.monotonic();
        let rules = Rules {
            limits: limits.search,
            max_cell_window: limits.max_cell_window,
            cancel: env.cancel,
            now: &now,
            give_way: &give_way,
        };
        let state = index.read(&source, &rules);
        CommandRequest::of::<Read>(ReadParams { doc, state })
    };
    ctx.start_job(JobSpec { pool: Pool::Io, key: Some(job_key(doc)), name: "read for search", run: Box::new(run) });
    Ok(())
}

fn pause(millis: u64) {
    match millis {
        // One turn for whoever is ready
        0 => thread::yield_now(),
        _ => thread::sleep(Duration::from_millis(millis)),
    }
}

fn set(ctx: &mut Ctx<'_>, doc: DocId, state: IndexState) -> Result<(), CommandError> {
    let documents = &mut ctx.slice_mut::<Search>()?.documents;
    // Closed in the meantime
    let Some(known) = documents.iter_mut().find(|known| known.doc == doc) else { return Ok(()) };
    known.state = state;
    changed(ctx)
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct ReadParams {
    doc: DocId,
    /// `None` when it was cancelled.
    state: Option<IndexState>,
}

/// A document was read.
struct Read;

impl Command for Read {
    const ID: &'static str = "search.read";
    type Params = ReadParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, ReadParams { doc, state }: ReadParams) -> Result<(), CommandError> {
        if let Some(state) = state {
            set(ctx, doc, state)?;
            // All its words are known now
            ask::suggest(ctx, doc)?;
        }
        go_on(ctx)
    }
}

/// A document opened.
pub(crate) struct Ensure;

impl Command for Ensure {
    const ID: &'static str = "search.ensure";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        // Nobody has searched yet: nothing is read
        if !ctx.slice::<Search>()?.is_warm {
            return Ok(());
        }
        add(ctx, doc)?;
        go_on(ctx)
    }
}

/// Stops reading a document and frees what was read of it.
fn forget(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    let search = ctx.slice_mut::<Search>()?;
    let count = search.documents.len();
    search.documents.retain(|known| known.doc != doc);
    // Never read
    if search.documents.len() == count {
        return Ok(());
    }
    let index = search.index.clone();
    // Cancelled before the job that frees is queued: nothing can be added after it
    ctx.cancel_job(&job_key(doc));
    let run = move |_: &JobEnv<'_>| {
        index.forget(doc);
        CommandRequest::of::<Freed>(())
    };
    // Not here: a long document has very many words, and the index may be in use
    ctx.start_job(JobSpec { pool: Pool::Cpu, key: None, name: "free search index", run: Box::new(run) });
    changed(ctx)
}

/// Memory was given back; there is nothing to do about it.
struct Freed;

impl Command for Freed {
    const ID: &'static str = "search.freed";
    type Params = ();
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(_ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        Ok(())
    }
}

/// A document closed.
pub(crate) struct Drop;

impl Command for Drop {
    const ID: &'static str = "search.drop";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        forget(ctx, doc)?;
        // It may have been the one that was being read
        go_on(ctx)
    }
}

/// A document was laid out again: its text has moved to other pages.
pub(crate) struct Again;

impl Command for Again {
    const ID: &'static str = "search.again";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        // Only what was read, or is being read, is out of date
        let is_read = |known: &&mut Known| known.doc == doc && known.state != IndexState::Pending;
        let Some(known) = ctx.slice_mut::<Search>()?.documents.iter_mut().find(is_read) else { return Ok(()) };
        known.state = IndexState::Pending;
        // Reading begins with throwing the old passages away
        ctx.cancel_job(&job_key(doc));
        changed(ctx)?;
        go_on(ctx)
    }
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    installer.command::<Prepare>()?;
    // Its own
    installer.command::<Read>()?;
    installer.command::<Freed>()?;
    installer.command::<Ensure>()?;
    installer.command::<Drop>()?;
    installer.command::<Again>()
}
