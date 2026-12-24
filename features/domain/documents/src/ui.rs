//! The home screen: "Open file" and the recent files, a file that is being opened, and one that could not be.
// Ported: $SRC packages/ui-dom/src/screens/viewer-app.tsx (`renderHomeBody`)

use eframe::egui::Ui;
use serde_json::{Value, json};
use vd_contracts::{CivilDateTime, DocumentKind, ErrorDescription, OpenDocuments, RecentFile, RecentFiles};
use vd_formats::extensions_for;
use vd_kernel::i18n::t;
use vd_kernel::{CommandRequest, ReadView};
use vd_platform::{Dialogs, PickRequest};
use vd_ui_kit::Intents;
use vd_ui_kit::widgets::{
    EmptyState, EmptyStateEvent, ErrorStateEvent, Look, render_empty_state, render_error_state, render_home_bar,
    render_loading_bar, render_skeleton,
};

pub use tabs::{BannerVm, TabsVm, banner_vm, render_document_banner, render_tabs, tabs_vm};

use crate::{Announce, DismissFailure, Open, OpenParams, OpenState, Retry};

mod tabs;

/// What fills the window while no document is open.
#[derive(Clone, Debug, PartialEq)]
pub enum HomeVm {
    Opening,
    Failed {
        error: ErrorDescription,
        can_retry: bool,
    },
    /// Newest first.
    Empty {
        recents: Vec<RecentFile>,
    },
}

/// An open in progress first, then the last failure, else the home screen.
#[must_use]
pub fn home_vm(view: &ReadView) -> HomeVm {
    let state = view.slice::<OpenState>().cloned().unwrap_or_default();
    // The skeleton also covers the failure of the file before
    if !state.opening.is_empty() {
        return HomeVm::Opening;
    }
    // A file that did not open, until the user goes on
    if let Some(failure) = state.failure {
        return HomeVm::Failed { error: failure.error, can_retry: failure.can_retry };
    }
    HomeVm::Empty { recents: view.slice::<RecentFiles>().map(|recents| recents.0.clone()).unwrap_or_default() }
}

/// The clock, for "Today" and "Yesterday" next to the recent files.
#[derive(Clone, Copy)]
pub struct Times<'a> {
    pub now: CivilDateTime,
    pub to_local: &'a dyn Fn(i64) -> CivilDateTime,
}

/// What was clicked on the home screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HomeEvent {
    Home(EmptyStateEvent),
    Failure(ErrorStateEvent),
}

/// The bar at the top, and a page that is still empty.
fn render_opening(ui: &mut Ui, look: Look) {
    render_loading_bar(ui, look, None);
    render_skeleton(ui, look);
}

/// `over` is true while files are dragged over the window.
pub fn render_home(ui: &mut Ui, look: Look, vm: &HomeVm, times: Times<'_>, over: bool, out: &mut Vec<HomeEvent>) {
    // The same bar over each of them, as in `HomeScreen`
    render_home_bar(ui, look);
    // Exactly one of the three
    match vm {
        HomeVm::Opening => render_opening(ui, look),
        HomeVm::Failed { error, can_retry } => render_failure(ui, look, error, *can_retry, out),
        HomeVm::Empty { recents } => render_empty(ui, look, recents, times, over, out),
    }
}

fn render_failure(ui: &mut Ui, look: Look, error: &ErrorDescription, can_retry: bool, out: &mut Vec<HomeEvent>) {
    out.extend(render_error_state(ui, look, error, can_retry).map(HomeEvent::Failure));
}

fn render_empty(
    ui: &mut Ui,
    look: Look,
    recents: &[RecentFile],
    times: Times<'_>,
    over: bool,
    out: &mut Vec<HomeEvent>,
) {
    let state = EmptyState { recents, over, now: times.now, to_local: times.to_local };
    // Its clicks are those of the home screen
    let mut events = Vec::new();
    render_empty_state(ui, look, &state, &mut events);
    out.extend(events.into_iter().map(HomeEvent::Home));
}

/// A file that failed beside an open document is told in a card, and the document stays on screen.
#[must_use]
pub fn announce(view: &ReadView) -> Option<CommandRequest> {
    let has_failed = view.slice::<OpenState>().is_some_and(|state| state.failure.is_some());
    let has_documents = view.slice::<OpenDocuments>().is_some_and(|documents| !documents.list.is_empty());
    // At home the failure fills the window
    (has_failed && has_documents).then(|| CommandRequest::of::<Announce>(()))
}

/// The title of the window: the name of the document in front and that of the app.
#[must_use]
pub fn window_title(view: &ReadView) -> String {
    let app = t("ui.app-name", &[]);
    let documents = view.slice::<OpenDocuments>();
    let active = documents.and_then(|documents| documents.get(documents.active?));
    // Only the app at home
    active.map_or_else(|| app.clone(), |document| format!("{} – {app}", document.name))
}

/// Turns a click into commands. "Open" waits for the file picker, so this is called after the frame is drawn.
pub fn answer(event: HomeEvent, dialogs: &dyn Dialogs, out: &mut Intents) -> vd_platform::Result<()> {
    match event {
        HomeEvent::Home(EmptyStateEvent::Open) => pick(dialogs, out)?,
        // The list belongs to another feature, which is reached by the names of its commands
        HomeEvent::Home(EmptyStateEvent::OpenRecent(id)) => out.push(CommandRequest::named("recents.open", json!(id))),
        HomeEvent::Home(EmptyStateEvent::ClearRecents) => out.push(CommandRequest::named("recents.clear", Value::Null)),
        // Only this feature knows the file
        HomeEvent::Failure(ErrorStateEvent::Retry) => out.push(CommandRequest::of::<Retry>(())),
        HomeEvent::Failure(ErrorStateEvent::Choose) => {
            // The failure goes away also when the picker is cancelled
            out.push(CommandRequest::of::<DismissFailure>(()));
            pick(dialogs, out)?;
        }
    }
    Ok(())
}

/// Lets the user choose files of the kinds that open.
fn pick(dialogs: &dyn Dialogs, out: &mut Intents) -> vd_platform::Result<()> {
    let kinds = [
        DocumentKind::Word,
        DocumentKind::Sheet,
        DocumentKind::Slides,
        DocumentKind::Pdf,
        DocumentKind::Vector,
        DocumentKind::Design,
    ];
    let extensions = extensions_for(&kinds).into_iter().map(str::to_owned).collect();
    // Cancelled: nothing happens
    let Some(paths) = dialogs.pick_files(&PickRequest { extensions, multiple: true })? else { return Ok(()) };
    // A command takes text; a name that is none cannot be opened
    let paths = paths.into_iter().filter_map(|path| path.into_os_string().into_string().ok()).collect();
    out.push(CommandRequest::of::<Open>(OpenParams { paths }));
    Ok(())
}
