//! The find bar of a document, the marks on its pages, and what the keys of the screen ask for.
// Ported: $SRC packages/ui-dom/src/screens/{chrome,word-screen}.tsx (`renderSearch`, the hits of `renderPages`)

use std::collections::BTreeSet;
use std::sync::Arc;

use eframe::egui::Ui;
use vd_contracts::{DocId, FindHit, OpenDocuments, RectPt};
use vd_kernel::{CommandRequest, ReadView};
use vd_ui_kit::Intents;
use vd_ui_kit::widgets::{Look, SearchBar, SearchBarEvent, render_search_bar};
use vd_viewer_model::screen_commands::PagedAction;

use crate::{Close, Direction, Find, Found, Open, Query, QueryParams, Step, StepParams};

/// The bar as it is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindVm {
    pub doc: DocId,
    /// As it was typed.
    pub query: String,
    pub match_case: bool,
    pub total: u32,
    /// The hit the reader is at, from 0.
    pub position: Option<u32>,
    pub is_searching: bool,
    /// The sheet of the hit the reader is at.
    pub place: Option<String>,
}

/// `None` while the bar is closed.
#[must_use]
pub fn find_vm(view: &ReadView, doc: DocId) -> Option<FindVm> {
    let find = view.document::<Find>(doc).filter(|find| find.is_open)?;
    // The hits of the last search stay until the next one has ended, so the count does not flicker
    let total = find.found.as_ref().map_or(0, |found| found.hits.len());
    // Always named, for the hits of a workbook lie on several sheets
    let place = match find.current() {
        Some(FindHit::Cell { sheet, .. }) => {
            let sheets = &view.slice::<OpenDocuments>()?.get(doc)?.sheets;
            sheets.get(*sheet as usize).map(|sheet| sheet.name.clone())
        }
        _ => None,
    };
    // Counted from 0, the bar shows it from 1
    Some(FindVm {
        doc,
        query: find.query.clone(),
        match_case: find.match_case,
        total: u32::try_from(total).unwrap_or(u32::MAX),
        position: find.position().and_then(|position| u32::try_from(position).ok()),
        is_searching: find.is_searching,
        place,
    })
}

/// The hits on one page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageHits {
    pub rects: Vec<RectPt>,
    /// The place in `rects` of the hit the reader is at.
    pub current: Option<usize>,
}

/// What the page has to mark.
#[must_use]
pub fn hits_on(view: &ReadView, doc: DocId, page: u32) -> PageHits {
    let Some(find) = view.document::<Find>(doc) else { return PageHits::default() };
    let Some(found) = &find.found else { return PageHits::default() };
    // Grouped when the search ended: a page looks only at its own
    let places = found.by_page.get(&page).map_or(&[][..], Vec::as_slice);
    // Cells are marked by the grid
    let rect = |at: &usize| match found.hits.get(*at) {
        Some(FindHit::Paged { rect, .. }) => Some(*rect),
        _ => None,
    };
    let position = find.position();
    PageHits {
        rects: places.iter().filter_map(rect).collect(),
        current: places.iter().position(|at| Some(*at) == position),
    }
}

/// The cells that were hit, for the grid to mark. Shared: a word can be in many thousand cells.
#[derive(Clone, Debug, Default)]
pub struct CellHits {
    found: Option<Arc<Found>>,
    /// The hit the reader is at: sheet, row and column.
    current: Option<(u32, u32, u32)>,
}

impl CellHits {
    /// The cells of one sheet, by row and column.
    #[must_use]
    pub fn cells_on(&self, sheet: u32) -> &BTreeSet<(u32, u32)> {
        static NONE: BTreeSet<(u32, u32)> = BTreeSet::new();
        self.found.as_ref().and_then(|found| found.cells.get(&sheet)).unwrap_or(&NONE)
    }

    /// The current one, if it is on this sheet.
    #[must_use]
    pub fn current_on(&self, sheet: u32) -> Option<(u32, u32)> {
        self.current.filter(|(at, ..)| *at == sheet).map(|(_, row, col)| (row, col))
    }
}

#[must_use]
pub fn cell_hits(view: &ReadView, doc: DocId) -> CellHits {
    let Some(find) = view.document::<Find>(doc) else { return CellHits::default() };
    let current = match find.current() {
        Some(FindHit::Cell { sheet, row, col, .. }) => Some((*sheet, *row, *col)),
        // Pages have marks of another kind
        _ => None,
    };
    CellHits { found: find.found.clone(), current }
}

/// The word to offer other spellings for: one that this document was searched for and does not have.
#[must_use]
pub fn missing_word(view: &ReadView, doc: DocId) -> Option<&str> {
    let find = view.document::<Find>(doc)?;
    (find.is_without_hits() && !find.query.trim().is_empty()).then_some(find.query.as_str())
}

/// The bar under the top bar. `suggestions` are other spellings, shown while nothing was found.
pub fn render_find_bar(
    ui: &mut Ui,
    look: Look,
    vm: &FindVm,
    is_phone: bool,
    suggestions: &[String],
    out: &mut Intents,
) {
    let bar = SearchBar {
        query: &vm.query,
        match_case: vm.match_case,
        total: vm.total,
        position: vm.position,
        searching: vm.is_searching,
        // Only a workbook has places with a name
        place: vm.place.as_deref(),
        suggestions,
        phone: is_phone,
    };
    // Drawn first, answered after
    let mut events = Vec::new();
    render_search_bar(ui, look, &bar, &mut events);
    out.extend(events.into_iter().map(|event| request_of_bar(event, vm)));
}

fn request_of_bar(event: SearchBarEvent, vm: &FindVm) -> CommandRequest {
    // The kernel searches after a pause, so every letter may be told
    let (doc, match_case) = (vm.doc, vm.match_case);
    match event {
        SearchBarEvent::Query(query) | SearchBarEvent::Suggestion(query) => {
            CommandRequest::of::<Query>(QueryParams { doc, query, match_case })
        }
        // The same query, asked in the other way
        SearchBarEvent::MatchCase(match_case) => {
            CommandRequest::of::<Query>(QueryParams { doc, query: vm.query.clone(), match_case })
        }
        SearchBarEvent::Next => step(doc, Direction::Next),
        SearchBarEvent::Previous => step(doc, Direction::Previous),
        SearchBarEvent::Close => CommandRequest::of::<Close>(doc),
    }
}

fn step(doc: DocId, direction: Direction) -> CommandRequest {
    CommandRequest::of::<Step>(StepParams { doc, direction })
}

/// What a key or button of the screen asks of the search; `None` for one that is not about it.
#[must_use]
pub fn request_of(action: PagedAction, doc: DocId) -> Option<CommandRequest> {
    match action {
        PagedAction::OpenSearch => Some(CommandRequest::of::<Open>(doc)),
        PagedAction::CloseSearch => Some(CommandRequest::of::<Close>(doc)),
        // Also while the bar is not focused
        PagedAction::SearchNext => Some(step(doc, Direction::Next)),
        PagedAction::SearchPrevious => Some(step(doc, Direction::Previous)),
        // Pages, zoom and the window
        _ => None,
    }
}
