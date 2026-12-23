//! Selecting text: from places on a page to characters and the rectangles that show them.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vd_contracts::{DocId, EngineDocument, Origin, PageRect, PagedHandle, PointPt, Pos};
use vd_doc_rules::selection::{order_positions, position_at, selection_rects};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobEnv, JobSpec, Pool,
};

use crate::{Selected, Selection, handle, internal, text_key};

/// A character, or what is under a point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    At(Pos),
    /// In points from the top left corner of the page or slide.
    Point {
        page: u32,
        point: PointPt,
    },
}

/// The documents whose engine selects text itself; `None` for slides, whose runs are asked instead, and for sheets.
pub(crate) fn paged(document: &EngineDocument) -> Option<&dyn PagedHandle> {
    match document {
        // Pages of text
        EngineDocument::Word(handle) => Some(&**handle),
        EngineDocument::Pdf(handle) => Some(&**handle),
        // Artboards and screens alike
        EngineDocument::Vector(handle) => Some(&**handle),
        EngineDocument::Design(handle) => Some(&**handle),
        EngineDocument::Slides(_) | EngineDocument::Sheet(_) => None,
    }
}

/// The character at a place; `None` where there is no text.
fn position(document: &EngineDocument, place: Place) -> Option<Pos> {
    let (page, point) = match place {
        // Known already
        Place::At(pos) => return Some(pos),
        Place::Point { page, point } => (page, point),
    };
    // The engine knows best; where it has no answer, the nearest edge between two characters counts
    let (hit, runs) = match (paged(document), document) {
        (Some(handle), _) => (handle.hit_test(page, point), handle.text_runs(page)),
        (None, EngineDocument::Slides(handle)) => (handle.hit_test(page, point), handle.text_runs(page)),
        (None, _) => return None,
    };
    hit.and_then(|hit| hit.pos).or_else(|| position_at(page, &runs, point))
}

/// The highlight between two characters, in either order.
fn rects(document: &EngineDocument, anchor: Pos, focus: Pos) -> Vec<PageRect> {
    let (from, to) = order_positions(anchor, focus);
    match (paged(document), document) {
        // These engines know the height of a line better than its runs do
        (Some(handle), _) => handle.selection_rects(from, to),
        (None, EngineDocument::Slides(handle)) => selection_rects(from, to, &|index| handle.text_runs(index)),
        (None, _) => Vec::new(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextParams {
    pub doc: DocId,
    /// Where the selection begins (the pointer went down); without it the one that stands is extended.
    #[serde(default)]
    pub anchor: Option<Place>,
    pub focus: Place,
}

/// Selects the text between two places.
pub struct Text;

impl Command for Text {
    const ID: &'static str = "selection.text";
    type Params = TextParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, TextParams { doc, anchor, focus }: TextParams) -> Result<(), CommandError> {
        let handle = handle(ctx, doc)?;
        let selected = ctx.document_mut::<Selected>(doc)?;
        // Kept as it was given: the pointer can move on before the engine has answered about where it went down
        let anchor = anchor.or(selected.anchor).unwrap_or(focus);
        selected.anchor = Some(anchor);
        let run = move |env: &JobEnv<'_>| {
            let document = handle.lock();
            // The pointer has moved on while this waited for the handle
            let found = if env.cancel.is_cancelled() { None } else { find(&document, anchor, focus) };
            CommandRequest::of::<Found>(FoundParams { doc, found })
        };
        ctx.start_job(JobSpec { pool: Pool::Io, key: Some(text_key(doc)), name: "select text", run: Box::new(run) });
        Ok(())
    }
}

/// The two ends and what to highlight between them.
struct Ends {
    anchor: Pos,
    focus: Pos,
    rects: Vec<PageRect>,
}

fn find(document: &EngineDocument, anchor: Place, focus: Place) -> Option<Ends> {
    let anchor = position(document, anchor)?;
    let focus = position(document, focus)?;
    Some(Ends { anchor, focus, rects: rects(document, anchor, focus) })
}

#[derive(Serialize, Deserialize)]
struct FoundParams {
    doc: DocId,
    #[serde(skip)]
    found: Option<Ends>,
}

/// The engine knows the characters.
struct Found;

impl Command for Found {
    const ID: &'static str = "selection.found";
    type Params = FoundParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, FoundParams { doc, found }: FoundParams) -> Result<(), CommandError> {
        // Closed, or a page without text: nothing changes
        let (Ok(selected), Some(found)) = (ctx.document_mut::<Selected>(doc), found) else { return Ok(()) };
        let Ends { anchor, focus, rects } = found;
        // From now on the anchor needs no second look
        selected.anchor = Some(Place::At(anchor));
        selected.selection = Some(Selection::Text { anchor, focus });
        selected.rects = Arc::new(rects);
        Ok(())
    }
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    installer.command::<Text>()?;
    installer.command::<Found>()
}
