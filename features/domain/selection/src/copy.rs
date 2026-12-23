//! Ctrl+C: the selected text, or the selected cells as lines with tabs.

use serde::{Deserialize, Serialize};
use serde_json::json;
use vd_contracts::{DocId, EngineDocument, EngineError, ErrorDescription, ErrorParam, Origin};
use vd_doc_rules::selection::{order_positions, selection_text};
use vd_grid_view::copy::to_tsv;
use vd_kernel::i18n::{Param, t};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Effect, InstallError, Installer, JobEnv, JobKey, JobSpec,
    Pool,
};

use crate::text::paged;
use crate::{Selected, Selection, handle, internal};

/// Copies the selection; without one the clipboard stays as it is.
pub struct Copy;

impl Command for Copy {
    const ID: &'static str = "selection.copy";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        let handle = handle(ctx, doc)?;
        let Some(selection) = ctx.document::<Selected>(doc)?.selection else { return Ok(()) };
        let run = move |_env: &JobEnv<'_>| {
            let result = Some(read(&handle.lock(), selection));
            // Told apart, because only cells are announced
            let is_cells = matches!(selection, Selection::Cells { .. });
            CommandRequest::of::<Copied>(CopiedParams { is_cells, result })
        };
        // Of two quick copies the later one counts
        let key = Some(JobKey(format!("selection.copy/{}", doc.0)));
        ctx.start_job(JobSpec { pool: Pool::Io, key, name: "copy the selection", run: Box::new(run) });
        Ok(())
    }
}

fn read(document: &EngineDocument, selection: Selection) -> Result<String, EngineError> {
    match selection {
        // The engine refuses more cells than one window may have, so a whole sheet is never read at once
        Selection::Cells { sheet, range } => match document {
            EngineDocument::Sheet(book) => Ok(to_tsv(&book.window(sheet, range)?, range)),
            _ => Ok(String::new()),
        },
        Selection::Text { anchor, focus } => {
            // Backwards as well as forwards
            let (from, to) = order_positions(anchor, focus);
            Ok(match (paged(document), document) {
                (Some(handle), _) => handle.text(Some((from, to))),
                (None, EngineDocument::Slides(slides)) => selection_text(from, to, &|index| slides.text_runs(index)),
                (None, _) => String::new(),
            })
        }
    }
}

#[derive(Serialize, Deserialize)]
struct CopiedParams {
    is_cells: bool,
    /// Never written to a log: `skip` keeps it out of everything that is made of the parameters.
    #[serde(skip)]
    result: Option<Result<String, EngineError>>,
}

struct Copied;

impl Command for Copied {
    const ID: &'static str = "selection.copied";
    type Params = CopiedParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, CopiedParams { is_cells, result }: CopiedParams) -> Result<(), CommandError> {
        match result.unwrap_or(Err(EngineError::Cancelled)) {
            // An empty selection leaves the clipboard as it is
            Ok(text) if text.is_empty() => {}
            Ok(text) => {
                ctx.effect(Effect::CopyText(text));
                // Copied text is seen by its highlight, copied cells need a word
                if is_cells {
                    notify(ctx, &t("ui.copied", &[]), "success");
                }
            }
            Err(error) if error.is_gone() => {}
            Err(error) => notify(ctx, &translate(&error.describe()), "error"),
        }
        Ok(())
    }
}

fn notify(ctx: &mut Ctx<'_>, message: &str, level: &str) {
    ctx.enqueue(CommandRequest::named("notifications.show", json!({ "message": message, "level": level })));
}

fn translate(error: &ErrorDescription) -> String {
    // The catalog takes numbers as they are and texts by reference
    let param = |value| match value {
        &ErrorParam::Number(number) => Param::Int(i64::try_from(number).unwrap_or(i64::MAX)),
        ErrorParam::Text(text) => Param::Text(text),
    };
    let params: Vec<_> = error.params.iter().map(|(name, value)| (*name, param(value))).collect();
    t(&error.key, &params)
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    installer.command::<Copy>()?;
    installer.command::<Copied>()
}
