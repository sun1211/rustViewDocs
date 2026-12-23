//! How the engine shows a document: paper, tracked changes, field codes, and the way Word text is laid out.

use serde::{Deserialize, Serialize};
use serde_json::json;
use vd_contracts::{
    CancelToken, DocId, EngineDocument, EngineError, Origin, PaperTheme, PdfView, SharedHandle, WordMode, WordView,
};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobEnv, JobKey, JobSpec, Pool,
};

use crate::View;
use crate::pages::{document, internal};

/// `None` leaves a choice as it is. PDF, vector and design pages know only the paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ViewPatch {
    pub mode: Option<WordMode>,
    pub markup: Option<bool>,
    pub field_codes: Option<bool>,
    pub paper: Option<PaperTheme>,
    pub web_width_pt: Option<f64>,
}

impl ViewPatch {
    fn apply(&self, view: WordView) -> WordView {
        WordView {
            // The way it is laid out
            mode: self.mode.unwrap_or(view.mode),
            web_width_pt: self.web_width_pt.or(view.web_width_pt),
            // What is shown on it
            markup: self.markup.unwrap_or(view.markup),
            field_codes: self.field_codes.unwrap_or(view.field_codes),
            paper: self.paper.unwrap_or(view.paper),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChangeParams {
    pub doc: DocId,
    pub patch: ViewPatch,
}

/// Changes how one document is shown. The saved preference is not touched: `settings.update` does that.
pub struct Change;

impl Command for Change {
    const ID: &'static str = "view.change";
    type Params = ChangeParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, ChangeParams { doc, patch }: ChangeParams) -> Result<(), CommandError> {
        let document = document(ctx, doc)?;
        // Slides and sheets have no such view
        let shown = document.view.ok_or_else(|| EngineError::Validation { field: "kind".into() })?;
        let own = &mut ctx.document_mut::<View>(doc)?.own;
        // On top of a change that is still on its way, or the first of two quick ones would be lost
        let view = patch.apply(own.asked.unwrap_or(shown));
        own.asked = Some(view);
        let handle = document.handle.clone();
        // On a pool thread: Word lays the whole document out again
        let run = move |env: &JobEnv<'_>| {
            let result = Some(set_view(&handle, view, env.cancel));
            CommandRequest::of::<Changed>(ChangedParams { doc, view, result })
        };
        let key = Some(JobKey(format!("view.change/{}", doc.0)));
        ctx.start_job(JobSpec { pool: Pool::Io, key, name: "change the view", run: Box::new(run) });
        Ok(())
    }
}

fn set_view(handle: &SharedHandle, view: WordView, cancel: &CancelToken) -> Result<(), EngineError> {
    let paper = PdfView { paper: view.paper };
    let mut document = handle.lock();
    // A newer change may have been quicker to get the handle, and must stay the last one
    if cancel.is_cancelled() {
        return Err(EngineError::Cancelled);
    }
    match &mut *document {
        // The whole view
        EngineDocument::Word(handle) => return handle.set_view(view),
        // Fixed pages: the paper
        EngineDocument::Pdf(handle) => handle.set_view(paper),
        EngineDocument::Vector(handle) => handle.set_view(paper),
        EngineDocument::Design(handle) => handle.set_view(paper),
        EngineDocument::Slides(_) | EngineDocument::Sheet(_) => {}
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct ChangedParams {
    doc: DocId,
    view: WordView,
    #[serde(skip)]
    result: Option<Result<(), EngineError>>,
}

/// The engine shows it the new way.
struct Changed;

impl Command for Changed {
    const ID: &'static str = "view.changed";
    type Params = ChangedParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, ChangedParams { doc, view, result }: ChangedParams) -> Result<(), CommandError> {
        // Closed meanwhile
        let Ok(state) = ctx.document_mut::<View>(doc) else { return Ok(()) };
        match result.unwrap_or(Err(EngineError::Cancelled)) {
            Ok(()) => {
                // `asked` stays: the document says so only after the refresh, and a change can come before that.
                // The revision grows, and with it everything read from the old layout goes
                let refresh = json!({ "doc": doc, "view": view, "is_stale": true });
                ctx.enqueue(CommandRequest::named("documents.refresh", refresh));
            }
            Err(error) => {
                // The document still shows what it showed before
                state.own.asked = None;
                if !error.is_gone() {
                    state.failure = Some(error.describe());
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    installer.command::<Change>()?;
    installer.command::<Changed>()
}
