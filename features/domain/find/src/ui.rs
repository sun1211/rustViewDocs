//! The find bar of a document, the marks on its pages, and what the keys of the screen ask for.
// Ported: $SRC packages/ui-dom/src/screens/{chrome,word-screen}.tsx (`renderSearch`, the hits of `renderPages`)

use eframe::egui::Ui;
use vd_contracts::{DocId, FindHit, RectPt};
use vd_kernel::{CommandRequest, ReadView};
use vd_ui_kit::Intents;
use vd_ui_kit::widgets::{Look, SearchBar, SearchBarEvent, render_search_bar};
use vd_viewer_model::screen_commands::PagedAction;

use crate::{Close, Direction, Find, Open, Query, QueryParams, Step, StepParams};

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
}

/// `None` while the bar is closed.
#[must_use]
pub fn find_vm(view: &ReadView, doc: DocId) -> Option<FindVm> {
    let find = view.document::<Find>(doc).filter(|find| find.is_open)?;
    // The hits of the last search stay until the next one has ended, so the count does not flicker
    let total = find.found.as_ref().map_or(0, |found| found.hits.len());
    // Counted from 0, the bar shows it from 1
    Some(FindVm {
        doc,
        query: find.query.clone(),
        match_case: find.match_case,
        total: u32::try_from(total).unwrap_or(u32::MAX),
        position: find.position().and_then(|position| u32::try_from(position).ok()),
        is_searching: find.is_searching,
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

/// The bar under the top bar.
pub fn render_find_bar(ui: &mut Ui, look: Look, vm: &FindVm, is_phone: bool, out: &mut Intents) {
    let bar = SearchBar {
        query: &vm.query,
        match_case: vm.match_case,
        total: vm.total,
        position: vm.position,
        searching: vm.is_searching,
        // Only a workbook has places with a name (P6-05)
        place: None,
        // Other spellings come with the index (P6-08)
        suggestions: &[],
        phone: is_phone,
    };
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
