//! L3: find in one document: the query, its hits and the hit the reader is at.
//!
//! Typing waits a moment before the engine is asked, and a newer query replaces one that still runs. Going from hit to
//! hit moves the page (`view`) or the cell (`sheet`).
// Ported: $SRC packages/core/src/services/search-service.ts, packages/react/src/{use-search,use-search-handoff}.ts

mod run;
#[cfg(feature = "ui")]
pub mod ui;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::json;
use vd_contracts::{ChunkLocation, DocId, DocumentClosed, DocumentRevised, ErrorDescription, FindHit, OpenLimits};
use vd_kernel::{Command, CommandError, CommandRequest, Ctx, Feature, InstallError, Installer};
use vd_search::{SearchSession, is_at_or_after};

pub use run::TYPING_PAUSE;

/// The find bar of one document.
#[derive(Clone, Default)]
pub struct Find {
    pub is_open: bool,
    /// As it was typed.
    pub query: String,
    pub match_case: bool,
    /// The hits belong to an older query until this is over.
    pub is_searching: bool,
    /// What the last search found; `None` before the first one.
    pub found: Option<Arc<Found>>,
    /// The last search did not end well.
    pub failure: Option<ErrorDescription>,
    /// Walks over the places in `found.hits`.
    session: Option<SearchSession<usize>>,
    /// Where stepping starts, for the next search only.
    anchor: Option<ChunkLocation>,
}

impl Find {
    /// The number of the hit the reader is at, from 0.
    #[must_use]
    pub fn position(&self) -> Option<usize> {
        self.session.as_ref()?.position()
    }

    /// The hit the reader is at.
    #[must_use]
    pub fn current(&self) -> Option<&FindHit> {
        self.found.as_ref()?.hits.get(self.position()?)
    }

    /// The query was answered, and with nothing: the moment to offer other spellings.
    #[must_use]
    pub fn is_without_hits(&self) -> bool {
        !self.is_searching && self.found.as_ref().is_some_and(|found| found.hits.is_empty())
    }

    /// Forgets what was found.
    fn reset(&mut self) {
        // The query stays: the bar still shows it
        (self.found, self.session) = (None, None);
        (self.is_searching, self.failure) = (false, None);
    }

    /// Takes the hits of a search over. The next step lands on the first one, or on the first one from the anchor.
    fn fill(&mut self, found: Found) {
        let mut session = SearchSession::new(self.query.clone(), (0..found.hits.len()).collect());
        // Used once: later searches start from the top again
        if let Some(anchor) = self.anchor.take() {
            session.seek(|at| found.hits.get(*at).is_some_and(|hit| is_at_or_after(hit, &anchor)));
        }
        (self.session, self.found) = (Some(session), Some(Arc::new(found)));
    }
}

/// The hits of one search.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// In the order of the document.
    pub hits: Vec<FindHit>,
    /// The hits of each page or slide, as places in `hits`; cells are not on a page.
    pub by_page: BTreeMap<u32, Vec<usize>>,
    /// The cells that were hit on each sheet, by row and column.
    pub cells: BTreeMap<u32, BTreeSet<(u32, u32)>>,
}

impl Found {
    #[must_use]
    pub fn new(hits: Vec<FindHit>) -> Self {
        let mut by_page: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        let mut cells: BTreeMap<u32, BTreeSet<(u32, u32)>> = BTreeMap::new();
        // Grouped once, because every frame asks for what is on screen
        for (at, hit) in hits.iter().enumerate() {
            match hit {
                FindHit::Paged { index, .. } => by_page.entry(*index).or_default().push(at),
                // A cell is marked once, however often the word is in it
                FindHit::Cell { sheet, row, col, .. } => drop(cells.entry(*sheet).or_default().insert((*row, *col))),
            }
        }
        // The list itself keeps the order of the document
        Self { hits, by_page, cells }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Next,
    Previous,
}

/// Moves to the next or previous hit and brings it into view.
fn step(ctx: &mut Ctx<'_>, doc: DocId, direction: Direction) -> Result<(), CommandError> {
    let find = ctx.document_mut::<Find>(doc)?;
    let Some(session) = &mut find.session else { return Ok(()) };
    // Past either end it goes on at the other
    match direction {
        Direction::Next => session.next_hit(),
        Direction::Previous => session.previous_hit(),
    };
    // Nothing to land on
    let Some(hit) = find.current() else { return Ok(()) };
    let request = match hit {
        FindHit::Paged { index, rect, .. } => go_to_page(doc, *index, Some(rect.y)),
        FindHit::Cell { sheet, row, col, .. } => go_to_cell(doc, *sheet, *row, *col),
    };
    ctx.enqueue(request);
    Ok(())
}

fn go_to_page(doc: DocId, page: u32, offset_pt: Option<f64>) -> CommandRequest {
    CommandRequest::named("view.goTo", json!({ "doc": doc, "page": page, "offsetPt": offset_pt }))
}

fn go_to_cell(doc: DocId, sheet: u32, row: u32, col: u32) -> CommandRequest {
    CommandRequest::named("sheet.goTo", json!({ "doc": doc, "sheet": sheet, "row": row, "col": col }))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryParams {
    pub doc: DocId,
    pub query: String,
    pub match_case: bool,
}

/// The text of the bar changed, or its option.
pub struct Query;

impl Command for Query {
    const ID: &'static str = "find.query";
    type Params = QueryParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, QueryParams { doc, query, match_case }: QueryParams) -> Result<(), CommandError> {
        let find = ctx.document_mut::<Find>(doc)?;
        // Typing starts from the top of the document again
        if find.query != query {
            find.anchor = None;
        }
        // Shown in the bar as it is, searched for without its spaces
        (find.query, find.match_case) = (query, match_case);
        run::plan(ctx, doc)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartParams {
    pub doc: DocId,
    /// A word that occurs there; empty only shows the place.
    pub query: String,
    pub anchor: ChunkLocation,
}

/// Shows a place that the search over all documents found, and goes on finding from there.
pub struct Start;

impl Command for Start {
    const ID: &'static str = "find.start";
    type Params = StartParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, StartParams { doc, query, anchor }: StartParams) -> Result<(), CommandError> {
        // The place first, so a passage whose word the engine does not find is shown all the same
        ctx.enqueue(match anchor {
            ChunkLocation::Page { index } | ChunkLocation::Slide { index } => go_to_page(doc, index, None),
            ChunkLocation::Cell { sheet, row, col } => go_to_cell(doc, sheet, row, col),
        });
        let find = ctx.document_mut::<Find>(doc)?;
        if query.is_empty() {
            return Ok(());
        }
        // The bar opens with the word in it
        find.is_open = true;
        find.query = query;
        find.anchor = Some(anchor);
        run::plan(ctx, doc)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepParams {
    pub doc: DocId,
    pub direction: Direction,
}

/// Next or previous hit.
pub struct Step;

impl Command for Step {
    const ID: &'static str = "find.step";
    type Params = StepParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, StepParams { doc, direction }: StepParams) -> Result<(), CommandError> {
        step(ctx, doc, direction)
    }
}

/// Opens the bar.
pub struct Open;

impl Command for Open {
    const ID: &'static str = "find.open";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        ctx.document_mut::<Find>(doc)?.is_open = true;
        Ok(())
    }
}

/// Closes the bar and forgets the query and its hits.
pub struct Close;

impl Command for Close {
    const ID: &'static str = "find.close";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        run::stop(ctx, doc);
        // The option is a habit of the reader and stays
        let find = ctx.document_mut::<Find>(doc)?;
        *find = Find { match_case: find.match_case, ..Find::default() };
        Ok(())
    }
}

pub struct FindFeature {
    limits: OpenLimits,
}

impl FindFeature {
    #[must_use]
    pub fn new(limits: OpenLimits) -> Self {
        Self { limits }
    }
}

impl Feature for FindFeature {
    fn id(&self) -> &'static str {
        "find"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // One bar per document
        installer.document_slice(Find::default())?;
        installer.command::<Query>()?;
        installer.command::<Start>()?;
        installer.command::<Step>()?;
        installer.command::<Open>()?;
        installer.command::<Close>()?;
        run::install(installer, self.limits)?;
        // Its text moved to other pages or changed
        installer.on(|_view, event: &DocumentRevised, out| out.push(CommandRequest::of::<run::Again>(event.0)));
        installer.on(|_view, event: &DocumentClosed, out| out.push(CommandRequest::of::<run::Stop>(event.0)));
        Ok(())
    }
}
