//! L3: what is selected in a document, text or cells, and copying it.
//!
//! The UI says where the pointer went down and where it is; the engine says which characters are there and which
//! rectangles to highlight. Cells are chosen in `sheet`, which tells this feature, because Ctrl+C is one command.
// Ported: $SRC packages/core/src/services/selection-service.ts

mod copy;
mod text;
#[cfg(feature = "ui")]
pub mod ui;

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vd_contracts::{
    CellRange, DocId, DocumentRevised, EngineError, OpenDocuments, Origin, PageRect, Pos, SharedHandle,
};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, InstallError, Installer, JobKey, Origins,
};

pub use copy::Copy;
pub use text::{Place, Text, TextParams};

/// What is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    /// From where the user began to where the pointer went, which can be before it.
    Text {
        anchor: Pos,
        focus: Pos,
    },
    Cells {
        sheet: u32,
        range: CellRange,
    },
}

/// The selection of one document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selected {
    pub selection: Option<Selection>,
    /// The highlight of selected text, in points of each page.
    pub rects: Arc<Vec<PageRect>>,
    /// Where the text selection began; a place until the engine has said which character is there.
    anchor: Option<Place>,
}

/// For commands that only this feature's own jobs and handlers may run.
fn internal(origins: &'static [Origin]) -> CommandMeta {
    CommandMeta { origins: Origins::Only(origins), ..CommandMeta::default() }
}

fn handle(ctx: &Ctx<'_>, doc: DocId) -> Result<SharedHandle, CommandError> {
    let missing = || EngineError::NotFound { what: "document".into() };
    Ok(ctx.slice::<OpenDocuments>()?.get(doc).ok_or_else(missing)?.handle.clone())
}

/// Each move of the pointer replaces the question about the one before.
fn text_key(doc: DocId) -> JobKey {
    JobKey(format!("selection.text/{}", doc.0))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellsParams {
    pub doc: DocId,
    pub sheet: u32,
    pub range: CellRange,
}

/// Cells were selected.
pub struct Cells;

impl Command for Cells {
    const ID: &'static str = "selection.cells";
    type Params = CellsParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, CellsParams { doc, sheet, range }: CellsParams) -> Result<(), CommandError> {
        ctx.document_mut::<Selected>(doc)?.selection = Some(Selection::Cells { sheet, range });
        Ok(())
    }
}

/// Selects nothing.
pub struct Clear;

impl Command for Clear {
    const ID: &'static str = "selection.clear";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        // An answer about the pointer that comes later must not select again
        ctx.cancel_job(&text_key(doc));
        *ctx.document_mut::<Selected>(doc)? = Selected::default();
        Ok(())
    }
}

/// The document was laid out again or recalculated.
struct Revised;

impl Command for Revised {
    const ID: &'static str = "selection.revised";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        // Closed again before its turn came
        let Ok(selected) = ctx.document_mut::<Selected>(doc) else { return Ok(()) };
        // Other characters are at the old positions; the cells are where they were
        if !matches!(selected.selection, Some(Selection::Cells { .. })) {
            *selected = Selected::default();
            ctx.cancel_job(&text_key(doc));
        }
        Ok(())
    }
}

pub struct SelectionFeature;

impl Feature for SelectionFeature {
    fn id(&self) -> &'static str {
        "selection"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // One per document
        installer.document_slice(Selected::default())?;
        installer.command::<Cells>()?;
        installer.command::<Clear>()?;
        installer.command::<Revised>()?;
        // Text and the clipboard
        text::install(installer)?;
        copy::install(installer)?;
        installer.on(|_view, event: &DocumentRevised, out| out.push(CommandRequest::of::<Revised>(event.0)));
        Ok(())
    }
}
