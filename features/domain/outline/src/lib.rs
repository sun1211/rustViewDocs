//! L3: the outline of a document: headings, slide titles and sections, sheet tabs.
//!
//! Read when a document opens and again when it is laid out again. The UI makes its rows of it
//! (`vd_viewer_model::outline`), and which headings are collapsed is its own business.
// Ported: $SRC packages/core/src/services/outline-service.ts

#[cfg(feature = "ui")]
pub mod ui;

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vd_contracts::{
    DocId, DocumentOpened, DocumentRevised, EngineDocument, EngineError, OpenDocuments, Origin, OutlineItem,
};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, InstallError, Installer, JobEnv, JobKey, JobSpec,
    Origins, Pool,
};

/// The outline of one document; `None` until it was read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub items: Option<Arc<Vec<OutlineItem>>>,
}

fn read(document: &EngineDocument) -> Vec<OutlineItem> {
    match document {
        // Headings and bookmarks
        EngineDocument::Word(handle) => handle.outline(),
        EngineDocument::Pdf(handle) => handle.outline(),
        // Artboards and screens
        EngineDocument::Vector(handle) => handle.outline(),
        EngineDocument::Design(handle) => handle.outline(),
        // Slides and tabs
        EngineDocument::Slides(handle) => handle.outline(),
        EngineDocument::Sheet(handle) => handle.outline(),
    }
}

/// Reads the outline, in place of what is known of it.
pub struct Load;

impl Command for Load {
    const ID: &'static str = "outline.load";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        let missing = || EngineError::NotFound { what: "document".into() };
        let handle = ctx.slice::<OpenDocuments>()?.get(doc).ok_or_else(missing)?.handle.clone();
        // The pages it names may be others now
        ctx.document_mut::<Outline>(doc)?.items = None;
        let run = move |_: &JobEnv<'_>| {
            let items = read(&handle.lock());
            CommandRequest::of::<Loaded>(LoadedParams { doc, items })
        };
        // The newest layout wins
        let key = Some(JobKey(format!("outline/{}", doc.0)));
        ctx.start_job(JobSpec { pool: Pool::Io, key, name: "read outline", run: Box::new(run) });
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct LoadedParams {
    doc: DocId,
    #[serde(skip)]
    items: Vec<OutlineItem>,
}

struct Loaded;

impl Command for Loaded {
    const ID: &'static str = "outline.loaded";
    type Params = LoadedParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        CommandMeta { origins: Origins::Only(&[Origin::Job]), ..CommandMeta::default() }
    }

    fn run(ctx: &mut Ctx<'_>, LoadedParams { doc, items }: LoadedParams) -> Result<(), CommandError> {
        // Closed while it was read: nothing to keep
        if let Ok(outline) = ctx.document_mut::<Outline>(doc) {
            outline.items = Some(Arc::new(items));
        }
        Ok(())
    }
}

pub struct OutlineFeature;

impl Feature for OutlineFeature {
    fn id(&self) -> &'static str {
        "outline"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        installer.document_slice(Outline::default())?;
        installer.command::<Load>()?;
        installer.command::<Loaded>()?;
        // A document that opened and closed at once is not there any more
        installer.on(|view, event: &DocumentOpened, out| load(view, event.doc, out));
        installer.on(|view, event: &DocumentRevised, out| load(view, event.0, out));
        Ok(())
    }
}

fn load(view: &vd_kernel::ReadView, doc: DocId, out: &mut vd_kernel::Enqueue) {
    if view.document::<Outline>(doc).is_some() {
        out.push(CommandRequest::of::<Load>(doc));
    }
}
