//! The screen of a workbook: bars, cell bar, grid, sheet tabs, and what the reader does with them.
// Ported: $SRC packages/ui-dom/src/screens/sheet-screen.tsx

mod grid;
mod painter;

use std::collections::BTreeMap;

use eframe::egui::{Rect, Ui};
use serde_json::{Value, json};
use vd_contracts::{DocId, DocumentKind, OpenDocuments, SheetSummary, ViewSettings};
use vd_doc_rules::a1::a1;
use vd_grid_view::stats::QuickStats;
use vd_kernel::i18n::{Param, t};
use vd_kernel::{CommandRequest, ReadView};
use vd_ui_kit::Intents;
use vd_ui_kit::theme::Breakpoint;
use vd_ui_kit::widgets::{
    self, BodyShown, CellBar, GoTo as GoToField, GoToEvent, GoToNoun, Look, SheetStats, SheetTabs, Sidebar, StatusBar,
    TopBar, TopBarEvent, ZoomEvent, render_cell_bar, render_go_to_over, render_sheet_list, render_sheet_tabs,
    render_top_bar, render_viewer_body, render_viewer_shell, translate,
};
use vd_viewer_model::capabilities::PlatformCapabilities;
use vd_viewer_model::fit::{FitMode, zoom_label};
use vd_viewer_model::format::format_number;
use vd_viewer_model::goto::{CellLocation, resolve_cell_location};
use vd_viewer_model::keys::Command as Key;
use vd_viewer_model::more_items::{MoreAction, MoreContext, MoreItem, build_more_items};
use vd_viewer_model::screen_commands::{PagedAction, PagedState, paged_action};

use grid::GridUi;
pub use painter::Marks;

use crate::{GoTo, GoToParams, SheetView};

/// In place of the average of cells without numbers.
const NO_AVERAGE: &str = "–";

/// What only the window remembers.
#[derive(Default)]
pub struct SheetUi {
    /// Popovers belong to the document they were opened in.
    doc: Option<DocId>,
    is_goto_open: bool,
    /// The sheet list over the grid of a narrow window; a wide one has it beside the grid.
    is_drawer_open: bool,
    /// The scroll place of each workbook.
    grids: BTreeMap<DocId, GridUi>,
}

/// What the `view` feature keeps about a workbook.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub sheet: u32,
    pub zoom: f64,
    pub is_sidebar_open: bool,
}

/// Everything around the cells.
#[derive(Clone, Debug)]
pub struct SheetScreenVm {
    pub doc: DocId,
    pub name: String,
    pub sheets: Vec<SheetSummary>,
    pub shown: Shown,
    pub zoom: widgets::Zoom,
    pub size: Breakpoint,
    pub is_sidebar_open: bool,
    /// Set by the caller: another feature has the search.
    pub is_search_open: bool,
    pub is_goto_open: bool,
    /// The active cell as "B7".
    pub address: String,
    /// Its formula, or its value.
    pub formula: String,
    pub stats: Option<SheetStats>,
    pub more: Vec<MoreItem>,
    /// `None` when the status bar is hidden.
    pub status: Option<String>,
    /// Both the reader and the file want them.
    pub show_gridlines: bool,
}

/// Sums as the reader sees them; there is no average without numbers.
fn stats_text(stats: &QuickStats) -> SheetStats {
    let average = stats.average.map_or_else(|| NO_AVERAGE.to_owned(), format_number);
    SheetStats { sum: format_number(stats.sum), average, count: stats.count.to_string() }
}

/// The active document; `None` when it is no workbook. `shown_of` answers what `view` keeps about it.
#[must_use]
pub fn sheet_screen_vm(
    view: &ReadView,
    ui: &mut SheetUi,
    shown_of: impl FnOnce(DocId) -> Option<Shown>,
    size: Breakpoint,
) -> Option<SheetScreenVm> {
    let documents = view.slice::<OpenDocuments>()?;
    let document = documents.get(documents.active?).filter(|document| document.kind == DocumentKind::Sheet)?;
    let (cells, settings) = (view.document::<SheetView>(document.id)?, view.slice::<ViewSettings>()?);
    // The tab, the zoom and the panels
    let shown = shown_of(document.id)?;
    // 1. Another document starts with everything closed; closed documents are forgotten
    if ui.doc != Some(document.id) {
        (ui.doc, ui.is_goto_open, ui.is_drawer_open) = (Some(document.id), false, false);
        ui.grids.retain(|doc, _| documents.get(*doc).is_some());
    }
    // 2. The size of the sheet, once it is read
    let geometry = cells.data.as_ref().map(|data| data.metrics.geometry());
    let status = geometry.map(|geometry| {
        let sheet = document.sheets.get(shown.sheet as usize).map_or("", |sheet| &sheet.name);
        let (rows, cols) = (i64::from(geometry.used_rows), i64::from(geometry.used_cols));
        let params = [("sheet", Param::Text(sheet)), ("rows", Param::Int(rows)), ("cols", Param::Int(cols))];
        t("ui.status.sheet", &params)
    });
    let more = MoreContext {
        kind: DocumentKind::Sheet,
        view: settings,
        capabilities: view.slice::<PlatformCapabilities>(),
        notes_open: false,
        // Only of the VS Code editor
        embedded: false,
        can_reopen_as_text: false,
    };
    // 3. What the cell bar says
    let active = cells.selection.active;
    let info = cells.info.as_ref();
    let formula = info.map(|info| info.formula.as_ref().unwrap_or(&info.raw).as_str()).unwrap_or_default();
    let is_wide = size == Breakpoint::Desktop;
    Some(SheetScreenVm {
        doc: document.id,
        name: document.name.clone(),
        sheets: document.sheets.clone(),
        shown,
        // A sheet has no width to fit
        zoom: widgets::Zoom {
            zoom: shown.zoom,
            fit: FitMode::None,
            label: zoom_label(FitMode::None, shown.zoom, "", ""),
            merge_fit: false,
        },
        size,
        is_sidebar_open: if is_wide { shown.is_sidebar_open } else { ui.is_drawer_open },
        is_search_open: false,
        is_goto_open: ui.is_goto_open,
        address: a1(active.row, active.col),
        formula: formula.to_owned(),
        stats: cells.stats.as_ref().map(stats_text),
        more: build_more_items(&more, &translate),
        status: settings.show_status_bar.then(|| status.unwrap_or_default()),
        show_gridlines: settings.show_gridlines && geometry.is_none_or(|geometry| geometry.show_gridlines),
    })
}

/// What the user did around the cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SheetEvent {
    Do(PagedAction),
    More(MoreAction),
    /// Another tab.
    Sheet(u32),
    /// The Go to box named a cell.
    Cell(CellLocation),
    /// A click beside the drawer.
    CloseDrawer,
}

/// What the grid is drawn with besides the cells.
#[derive(Clone, Copy)]
pub struct SheetParts<'a> {
    pub view: &'a ReadView,
    /// The search marks of the sheet that is asked for.
    pub marks: &'a dyn Fn(u32) -> Marks<'a>,
}

/// The whole screen. `search` draws the find bar.
pub fn render_sheet_screen(
    ui: &mut Ui,
    look: Look,
    vm: &SheetScreenVm,
    state: &mut SheetUi,
    parts: SheetParts<'_>,
    search: impl FnOnce(&mut Ui),
    out: &mut Intents,
) -> Vec<SheetEvent> {
    // From the top down, so Tab follows what is seen
    let mut events = Vec::new();
    render_bar(ui, look, vm, &mut events);
    search(ui);
    let bar = CellBar { address: &vm.address, formula: &vm.formula, phone: vm.size == Breakpoint::Phone };
    events.extend(render_cell_bar(ui, look, &bar).then_some(SheetEvent::Do(PagedAction::OpenGoto)));
    let status = vm.status.as_ref().map(|left| StatusBar { left, mode: None, zoom: Some(vm.shown.zoom) });
    let grid = state.grids.entry(vm.doc).or_default();
    // The bars at the bottom take their room first
    let room = render_viewer_shell(ui, look, status.as_ref(), |ui| {
        render_tabs_below(ui, look, vm, &mut events, |ui, events| {
            let body = render_body(ui, look, vm, |ui| grid.render_grid(ui, look, vm, parts, out));
            events.extend(of_body(&body));
            body.room
        })
    });
    // What floats over the grid, last
    if vm.is_goto_open {
        render_go_to_cell(ui, look, vm, room, &mut events);
    }
    events
}

fn render_bar(ui: &mut Ui, look: Look, vm: &SheetScreenVm, out: &mut Vec<SheetEvent>) {
    // A phone has no room for the zoom
    let is_phone = vm.size == Breakpoint::Phone;
    let bar = TopBar {
        kind: DocumentKind::Sheet,
        name: &vm.name,
        phone: is_phone,
        sidebar_open: vm.is_sidebar_open,
        search_open: vm.is_search_open,
        // Sheets have no pages, and nothing to fit
        pager: None,
        zoom: (!is_phone).then_some(&vm.zoom),
        fit: None,
        can_fullscreen: true,
        more: &vm.more,
    };
    // Told after the bar is drawn
    let mut events = Vec::new();
    render_top_bar(ui, look, &bar, &mut events);
    out.extend(events.into_iter().filter_map(|event| of_top_bar(&event, vm)));
}

/// What an event of the top bar means; `None` for one that this bar does not have.
fn of_top_bar(event: &TopBarEvent, vm: &SheetScreenVm) -> Option<SheetEvent> {
    // Mostly what a key does as well
    let action = match event {
        TopBarEvent::ToggleSidebar => PagedAction::ToggleSidebar,
        TopBarEvent::File => return Some(SheetEvent::More(MoreAction::Properties)),
        TopBarEvent::More(action) => return Some(SheetEvent::More(*action)),
        TopBarEvent::Zoom(ZoomEvent::In) => PagedAction::ZoomIn,
        TopBarEvent::Zoom(ZoomEvent::Out) => PagedAction::ZoomOut,
        TopBarEvent::Zoom(ZoomEvent::Zoom(zoom)) => PagedAction::SetZoom(*zoom),
        // The button closes the bar as well, unlike the key
        TopBarEvent::Search if vm.is_search_open => PagedAction::CloseSearch,
        TopBarEvent::Search => PagedAction::OpenSearch,
        TopBarEvent::Fullscreen => PagedAction::Fullscreen,
        TopBarEvent::Pager(_) | TopBarEvent::Zoom(ZoomEvent::Fit(_)) | TopBarEvent::Present => return None,
    };
    Some(SheetEvent::Do(action))
}

/// The grid with the tabs under it, over the whole width.
fn render_tabs_below<R>(
    ui: &mut Ui,
    look: Look,
    vm: &SheetScreenVm,
    out: &mut Vec<SheetEvent>,
    body: impl FnOnce(&mut Ui, &mut Vec<SheetEvent>) -> R,
) -> R {
    // With the sums of the selected cells
    let tabs = SheetTabs { sheets: &vm.sheets, active: vm.shown.sheet, stats: vm.stats.as_ref() };
    let (shown, sheet) =
        widgets::render_above_sheet_tabs(ui, |ui| body(ui, out), |ui| render_sheet_tabs(ui, look, &tabs));
    out.extend(sheet.map(SheetEvent::Sheet));
    shown
}

/// The sheet list, if it is open, and the grid.
fn render_body(ui: &mut Ui, look: Look, vm: &SheetScreenVm, grid: impl FnOnce(&mut Ui)) -> BodyShown<Option<u32>> {
    // Beside the grid where there is room for both
    let drawer = vm.size != Breakpoint::Desktop;
    let sidebar = vm.is_sidebar_open.then_some(Sidebar { tab: None, drawer });
    let list = |ui: &mut Ui| render_sheet_list(ui, look, &vm.sheets, vm.shown.sheet);
    render_viewer_body(ui, look, sidebar.as_ref(), list, grid)
}

fn of_body(body: &BodyShown<Option<u32>>) -> impl Iterator<Item = SheetEvent> + use<> {
    let sheet = body.sidebar.flatten().map(SheetEvent::Sheet);
    // At most one of them in one frame
    [sheet, body.dismissed.then_some(SheetEvent::CloseDrawer)].into_iter().flatten()
}

/// The cell that a typed text names: "B7" on this sheet, or "Notes!B7".
fn cell_of(text: &str, vm: &SheetScreenVm) -> Option<CellLocation> {
    let names: Vec<&str> = vm.sheets.iter().map(|sheet| &*sheet.name).collect();
    resolve_cell_location(text, &names, vm.shown.sheet as usize)
}

fn render_go_to_cell(ui: &mut Ui, look: Look, vm: &SheetScreenVm, room: Rect, out: &mut Vec<SheetEvent>) {
    let accepts = |text: &str| cell_of(text, vm).is_some();
    // It opens with the active cell
    let field = GoToField { noun: GoToNoun::Cell, initial: &vm.address, accepts: &accepts };
    let event = render_go_to_over(ui.ctx(), look, room, &field);
    out.extend(event.into_iter().flat_map(|event| of_go_to(&event, vm)));
}

/// Both answers of the popover close it.
fn of_go_to(event: &GoToEvent, vm: &SheetScreenVm) -> impl Iterator<Item = SheetEvent> + use<> {
    // The popover lets only a cell of this workbook through
    let cell = match event {
        GoToEvent::Submit(text) => cell_of(text, vm),
        GoToEvent::Close => None,
    };
    cell.map(SheetEvent::Cell).into_iter().chain([SheetEvent::Do(PagedAction::CloseGoto)])
}

/// What a key does on this screen; `None` for one that it does not know.
#[must_use]
pub fn event_of_key(command: Key, vm: &SheetScreenVm) -> Option<SheetEvent> {
    // The table of keys is that of all screens; a sheet has no pages to go to
    let state = PagedState {
        count: 0,
        current: 0,
        search_open: vm.is_search_open,
        goto_open: vm.is_goto_open,
        can_fullscreen: true,
    };
    let action = paged_action(command, &state)?;
    // Page Down and Home belong to the grid
    let is_of_pages = matches!(action, PagedAction::GoTo(_) | PagedAction::SetFit(_));
    (!is_of_pages).then_some(SheetEvent::Do(action))
}

/// What this feature cannot do itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Left {
    /// The search and full screen.
    Do(PagedAction),
    /// The menu is the same on all screens.
    More(MoreAction),
}

/// Does what the user asked for, or answers what is for others to do.
pub fn answer(event: SheetEvent, vm: &SheetScreenVm, ui: &mut SheetUi, out: &mut Intents) -> Option<Left> {
    // Other features are reached by the names of their commands
    let doc = vm.doc;
    match event {
        SheetEvent::Do(action) => return act(action, vm, ui, out).map(Left::Do),
        SheetEvent::More(action) => return Some(Left::More(action)),
        SheetEvent::Sheet(sheet) => {
            out.push(CommandRequest::named("view.sheet", json!({ "doc": doc, "sheet": sheet })))
        }
        SheetEvent::Cell(CellLocation { sheet, row, col }) => {
            // The names of the sheets were counted here, so the number fits
            let sheet = u32::try_from(sheet).unwrap_or_default();
            out.push(CommandRequest::of::<GoTo>(GoToParams { doc, sheet, row, col }));
        }
        SheetEvent::CloseDrawer => ui.is_drawer_open = false,
    }
    None
}

fn act(action: PagedAction, vm: &SheetScreenVm, ui: &mut SheetUi, out: &mut Intents) -> Option<PagedAction> {
    // Zoom and panels belong to `view`, which is reached by the names of its commands
    let zoom = |change: Value| CommandRequest::named("view.zoom", json!({ "doc": vm.doc, "change": change }));
    match action {
        PagedAction::ZoomIn => out.push(zoom(json!("in"))),
        PagedAction::ZoomOut => out.push(zoom(json!("out"))),
        PagedAction::SetZoom(to) => out.push(zoom(json!({ "to": to }))),
        // Only the window knows these
        PagedAction::OpenGoto => ui.is_goto_open = true,
        PagedAction::CloseGoto => ui.is_goto_open = false,
        PagedAction::ToggleSidebar if vm.size == Breakpoint::Desktop => {
            let patch = json!({ "doc": vm.doc, "sheetSidebar": !vm.is_sidebar_open });
            out.push(CommandRequest::named("view.panels", patch));
        }
        PagedAction::ToggleSidebar => ui.is_drawer_open = !ui.is_drawer_open,
        // Not on this screen
        PagedAction::GoTo(_) | PagedAction::SetFit(_) => {}
        PagedAction::OpenSearch
        | PagedAction::CloseSearch
        | PagedAction::SearchNext
        | PagedAction::SearchPrevious
        | PagedAction::Fullscreen => return Some(action),
    }
    None
}
