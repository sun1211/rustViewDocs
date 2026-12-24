//! Documents that are open: which one is active, closing, loading again, and news about their files and handles.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vd_contracts::{
    DocId, DocumentClosed, DocumentRevised, EngineError, OpenDocument, OpenDocuments, Origin, SharedHandle, Warning,
    WordView,
};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobEnv, JobKey, JobSpec, Origins,
    Pool,
};
use vd_viewer_model::tabs::pick_active_after_close;

use crate::Private;
use crate::jobs::{HandleState, Watch};
use crate::opening::{begin, cancel_all, tell_late};

/// Where a document came from. The path never leaves this feature.
#[derive(Clone)]
pub(crate) struct Source {
    pub path: String,
    /// The number a change of the file is reported with.
    pub number: u64,
    /// The warnings the dialog after the open listed.
    pub listed: Vec<Warning>,
    /// Watches the file until the document closes.
    #[allow(dead_code)]
    pub watch: Watch,
    /// What was read from the handle is out of date, and nobody has been told yet.
    pub is_stale: bool,
}

fn not_found() -> CommandError {
    EngineError::NotFound { what: "document".into() }.into()
}

/// Changes the metadata of a document; the others stay the same objects.
fn update(ctx: &mut Ctx<'_>, id: DocId, change: impl FnOnce(&mut OpenDocument)) -> Result<(), CommandError> {
    // Copied only when somebody still reads the old one
    let documents = ctx.slice_mut::<OpenDocuments>()?;
    let document = documents.list.iter_mut().find(|document| document.id == id).ok_or_else(not_found)?;
    change(Arc::make_mut(document));
    Ok(())
}

/// Shows a document.
pub struct Activate;

impl Command for Activate {
    const ID: &'static str = "documents.activate";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, id: DocId) -> Result<(), CommandError> {
        let documents = ctx.slice_mut::<OpenDocuments>()?;
        // A tab that is gone cannot be shown; the active one stays
        documents.get(id).ok_or_else(not_found)?;
        documents.active = Some(id);
        Ok(())
    }
}

/// Drops a document: its watch, its handle and every slice about it. An unknown one is ignored.
fn close(ctx: &mut Ctx<'_>, id: DocId) -> Result<(), CommandError> {
    let documents = ctx.slice_mut::<OpenDocuments>()?;
    if documents.get(id).is_none() {
        return Ok(());
    }
    if documents.active == Some(id) {
        // The tab that slides into its place; decided while its place is known
        let ids: Vec<String> = documents.list.iter().map(|document| document.id.0.to_string()).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let next = pick_active_after_close(&ids, &id.0.to_string()).and_then(|id| id.parse().ok());
        documents.active = next.map(DocId);
    }
    // Its handle dies with the last reader, its watch with the source
    documents.list.retain(|document| document.id != id);
    ctx.slice_mut::<Private>()?.sources.remove(&id);
    ctx.cancel_job(&refresh_key(id));
    ctx.close_document(id);
    // The others drop what they keep about it
    ctx.emit(DocumentClosed(id));
    Ok(())
}

pub struct Close;

impl Command for Close {
    const ID: &'static str = "documents.close";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, id: DocId) -> Result<(), CommandError> {
        close(ctx, id)
    }
}

fn close_every_document(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    let ids: Vec<DocId> = ctx.slice::<OpenDocuments>()?.list.iter().map(|document| document.id).collect();
    ids.into_iter().try_for_each(|id| close(ctx, id))
}

/// Ends the session (the app quits): no file goes on opening and every document closes. Cancel the dialogs first.
pub struct CloseAll;

impl Command for CloseAll {
    const ID: &'static str = "documents.closeAll";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        cancel_all(ctx)?;
        close_every_document(ctx)
    }
}

/// The engine has started again: the handles of the old one are dead.
pub(crate) struct EngineLost;

impl Command for EngineLost {
    const ID: &'static str = "documents.engineLost";
    type Params = ();
    type Output = ();

    fn metadata() -> CommandMeta {
        CommandMeta { origins: Origins::Only(&[Origin::Event]), ..CommandMeta::default() }
    }

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        close_every_document(ctx)
    }
}

/// Opens the file again. The document stays until the new version is there, and for good when it does not open.
pub struct Reload;

impl Command for Reload {
    const ID: &'static str = "documents.reload";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, id: DocId) -> Result<(), CommandError> {
        let source = ctx.slice::<Private>()?.sources.get(&id).ok_or_else(not_found)?;
        let path = source.path.clone();
        begin(ctx, vec![path], Some(id))
    }
}

/// A watched file changed. It is offered to load it again, never done.
pub(crate) struct Changed;

impl Command for Changed {
    const ID: &'static str = "documents.changed";
    type Params = u64;
    type Output = ();

    fn metadata() -> CommandMeta {
        CommandMeta { origins: Origins::Only(&[Origin::Watcher]), ..CommandMeta::default() }
    }

    fn run(ctx: &mut Ctx<'_>, number: u64) -> Result<(), CommandError> {
        let sources = &ctx.slice::<Private>()?.sources;
        // The document may have closed since
        let Some(id) = sources.iter().find(|(_, source)| source.number == number).map(|(id, _)| *id) else {
            return Ok(());
        };
        update(ctx, id, |document| document.changed_on_disk = true)
    }
}

/// The user keeps the version they have. The next change is told again.
pub struct DismissChange;

impl Command for DismissChange {
    const ID: &'static str = "documents.dismissChange";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, id: DocId) -> Result<(), CommandError> {
        update(ctx, id, |document| document.changed_on_disk = false)
    }
}

fn refresh_key(id: DocId) -> JobKey {
    JobKey(format!("documents.refresh/{}", id.0))
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RefreshParams {
    pub doc: DocId,
    /// The view its handle has now.
    #[serde(default)]
    pub view: Option<WordView>,
    /// What was read before is out of date: the revision grows.
    #[serde(default)]
    pub is_stale: bool,
}

/// Reads count and warnings from the handle again. For features that made it lay out, read a sheet or recalculate.
pub struct Refresh;

impl Command for Refresh {
    const ID: &'static str = "documents.refresh";
    type Params = RefreshParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        CommandMeta { origins: Origins::Only(&[Origin::Command, Origin::Event]), ..CommandMeta::default() }
    }

    fn run(ctx: &mut Ctx<'_>, params: RefreshParams) -> Result<(), CommandError> {
        let RefreshParams { doc, view, is_stale } = params;
        let handle: SharedHandle = ctx.slice::<OpenDocuments>()?.get(doc).ok_or_else(not_found)?.handle.clone();
        // The view shows at once what was asked for; the numbers follow
        if view.is_some() {
            update(ctx, doc, |document| document.view = view)?;
        }
        let source = ctx.slice_mut::<Private>()?.sources.get_mut(&doc).ok_or_else(not_found)?;
        // Remembered here, because a later refresh replaces this one
        source.is_stale |= is_stale;
        let listed = source.listed.clone();
        let run = move |_env: &JobEnv<'_>| {
            let state = Some(HandleState::read(&handle.lock(), &listed));
            CommandRequest::of::<Refreshed>(RefreshedParams { doc, state })
        };
        let name = "read what a document says";
        ctx.start_job(JobSpec { pool: Pool::Io, key: Some(refresh_key(doc)), name, run: Box::new(run) });
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct RefreshedParams {
    doc: DocId,
    #[serde(skip)]
    state: Option<HandleState>,
}

/// The handle was read again.
struct Refreshed;

impl Command for Refreshed {
    const ID: &'static str = "documents.refreshed";
    type Params = RefreshedParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        CommandMeta { origins: Origins::Only(&[Origin::Job]), ..CommandMeta::default() }
    }

    fn run(ctx: &mut Ctx<'_>, RefreshedParams { doc, state }: RefreshedParams) -> Result<(), CommandError> {
        // Closing cancels the job, so both are there
        let Some(state) = state else { return Ok(()) };
        let source = ctx.slice_mut::<Private>()?.sources.get_mut(&doc).ok_or_else(not_found)?;
        let is_stale = std::mem::take(&mut source.is_stale);
        let HandleState { count, warnings, late, .. } = state;
        let old = ctx.slice::<OpenDocuments>()?.get(doc).ok_or_else(not_found)?;
        // A document that says the same stays the same object, so nothing is drawn again
        if !is_stale && (old.count, &old.warnings, &old.late_warnings) == (count, &warnings, &late) {
            return Ok(());
        }
        let (name, told) = (old.name.clone(), old.late_warnings.clone());
        tell_late(ctx, &name, &told, &late);
        update(ctx, doc, |document| {
            (document.count, document.warnings, document.late_warnings) = (count, warnings, late);
            document.revision += u32::from(is_stale);
        })?;
        // Told once the new numbers stand
        if is_stale {
            ctx.emit(DocumentRevised(doc));
        }
        Ok(())
    }
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    // The tabs
    installer.command::<Activate>()?;
    installer.command::<Close>()?;
    installer.command::<CloseAll>()?;
    installer.command::<EngineLost>()?;
    // The file and the handle behind one
    installer.command::<Reload>()?;
    installer.command::<Changed>()?;
    installer.command::<DismissChange>()?;
    installer.command::<Refresh>()?;
    installer.command::<Refreshed>()
}
