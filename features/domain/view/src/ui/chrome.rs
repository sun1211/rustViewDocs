//! What stands around the pages of a document: the top bar, the sidebar, the go-to popover and the status bar, and what
//! the buttons, the menu and the keys of the screen do.
// Ported: $SRC packages/ui-dom/src/screens/{word-screen,paged-chrome,chrome}.tsx, screens/more-actions.ts

use eframe::egui::{Rect, Ui};
use serde_json::{Value, json};
use vd_contracts::{DocId, DocumentKind, OpenDocuments, PageLayoutMode, ViewSettings};
use vd_kernel::i18n::{Param, t};
use vd_kernel::{CommandRequest, ReadView};
use vd_ui_kit::Intents;
use vd_ui_kit::theme::Breakpoint;
use vd_ui_kit::widgets::{
    self, BodyShown, GoTo as GoToField, GoToEvent, GoToNoun, Look, Pager, PagerEvent, PagerNoun, Sidebar, StatusBar,
    TopBar, TopBarEvent, ZoomEvent, render_go_to_over, render_page_indicator_over, render_top_bar, render_viewer_body,
    render_viewer_shell, translate,
};
use vd_viewer_model::fit::{FitMode, zoom_label};
use vd_viewer_model::keys::Command as Key;
use vd_viewer_model::more_items::{MoreAction, MoreContext, MoreItem, build_more_items};
use vd_viewer_model::pager::{clamp_index, page_input_text, parse_page_input};
use vd_viewer_model::screen_commands::{PagedAction, PagedState, paged_action};
use vd_viewer_model::view_settings::ViewSettingsPatch;

use crate::paper::{Change, ChangeParams, ViewPatch};
use crate::{GoTo, GoToParams, Panels, PanelsPatch, SidebarTab, View, Zoom, ZoomChange, ZoomParams};

/// What only the window remembers. Another document starts with everything closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PagedUi {
    doc: Option<DocId>,
    is_goto_open: bool,
    /// The sidebar over the page of a narrow window; a wide one follows the saved preference.
    is_drawer_open: bool,
}

/// Everything around the pages.
#[derive(Clone, Debug)]
pub struct ChromeVm {
    pub doc: DocId,
    pub kind: DocumentKind,
    pub name: String,
    pub current: u32,
    pub count: u32,
    pub fit: FitMode,
    pub zoom: widgets::Zoom,
    pub size: Breakpoint,
    pub sidebar: Option<Sidebar>,
    pub more: Vec<MoreItem>,
    /// The place, and how pages are laid out, which slides leave out. `None` when the status bar is hidden.
    pub status: Option<(String, Option<String>)>,
    /// Of slides: the strip of notes, and the grid of all slides in place of the one.
    pub is_notes_open: bool,
    pub is_grid_open: bool,
    pub is_goto_open: bool,
    /// Set by the caller: another feature has the search.
    pub is_search_open: bool,
}

/// What the user did on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScreenEvent {
    Do(PagedAction),
    More(MoreAction),
    Tab(SidebarTab),
    /// A click beside the drawer.
    CloseDrawer,
    /// Starts the slide show.
    Present,
}

fn mode_text(mode: PageLayoutMode) -> String {
    // The name in the status bar
    t(
        match mode {
            // The same names as in the More menu
            PageLayoutMode::Continuous => "ui.status.mode-continuous",
            PageLayoutMode::Single => "ui.status.mode-single",
            PageLayoutMode::Facing => "ui.status.mode-facing",
        },
        &[],
    )
}

/// What the status bar says.
fn status_of(kind: DocumentKind, shown: &View, count: u32) -> (String, Option<String>) {
    let place = Param::Int(i64::from(shown.current) + 1);
    let count = Param::Int(i64::from(count));
    // Slides come one at a time, so there is no layout to name
    match kind {
        DocumentKind::Slides => (t("viewer.slide-of", &[("slide", place), ("count", count)]), None),
        _ => (t("viewer.page-of", &[("page", place), ("count", count)]), Some(mode_text(shown.mode))),
    }
}

/// The active document; `None` when none is open. `ui` starts afresh with another document.
#[must_use]
pub fn chrome_vm(view: &ReadView, ui: &mut PagedUi, size: Breakpoint) -> Option<ChromeVm> {
    let documents = view.slice::<OpenDocuments>()?;
    let document = documents.get(documents.active?)?;
    let shown = view.document::<View>(document.id)?;
    let settings = view.slice::<ViewSettings>()?;
    // 1. A popover belongs to the document it was opened in
    if ui.doc != Some(document.id) {
        *ui = PagedUi { doc: Some(document.id), ..PagedUi::default() };
    }
    // 2. Wide windows keep the sidebar beside the page, others show it over the page
    let is_wide = size == Breakpoint::Desktop;
    let is_sidebar_open = if is_wide { settings.show_sidebar } else { ui.is_drawer_open };
    let tab = match shown.sidebar_tab {
        SidebarTab::Thumbs => widgets::SidebarTab::Thumbs,
        SidebarTab::Outline => widgets::SidebarTab::Outline,
    };
    // 3. The texts
    let count = u32::try_from(shown.sizes.len()).unwrap_or(u32::MAX);
    let status = status_of(document.kind, shown, count);
    let label = zoom_label(shown.fit, shown.zoom, &t("ui.fit.width", &[]), &t("ui.fit.page", &[]));
    let more = MoreContext {
        kind: document.kind,
        view: settings,
        capabilities: None,
        notes_open: shown.is_notes_open,
        // Only of the VS Code editor
        embedded: false,
        can_reopen_as_text: false,
    };
    Some(ChromeVm {
        doc: document.id,
        kind: document.kind,
        name: document.name.clone(),
        current: shown.current,
        count,
        fit: shown.fit,
        zoom: widgets::Zoom { zoom: shown.zoom, fit: shown.fit, label, merge_fit: size == Breakpoint::Tablet },
        size,
        // Without page sizes there is nothing to list
        // Slides have no headings, so no tabs either
        sidebar: (is_sidebar_open && count > 0)
            .then_some(Sidebar { tab: (document.kind != DocumentKind::Slides).then_some(tab), drawer: !is_wide }),
        more: build_more_items(&more, &translate),
        status: settings.show_status_bar.then_some(status),
        is_notes_open: shown.is_notes_open,
        is_grid_open: shown.is_grid_open,
        is_goto_open: ui.is_goto_open && count > 0,
        is_search_open: false,
    })
}

impl ChromeVm {
    fn is_slides(&self) -> bool {
        self.kind == DocumentKind::Slides
    }

    /// What the page box and Go to call a page.
    fn nouns(&self) -> (PagerNoun, GoToNoun) {
        if self.is_slides() { (PagerNoun::Slide, GoToNoun::Slide) } else { (PagerNoun::Page, GoToNoun::Page) }
    }

    fn is_phone(&self) -> bool {
        self.size == Breakpoint::Phone
    }

    /// The page that a typed number names.
    fn page_of(&self, text: &str) -> Option<ScreenEvent> {
        parse_page_input(text, self.count).map(|page| ScreenEvent::Do(PagedAction::GoTo(i64::from(page))))
    }

    /// What an event of the top bar means. `None` is a text that names no page.
    fn of_top_bar(&self, event: TopBarEvent) -> Option<ScreenEvent> {
        let current = i64::from(self.current);
        // Mostly what a key does as well
        let action = match event {
            TopBarEvent::ToggleSidebar => PagedAction::ToggleSidebar,
            TopBarEvent::File => return Some(ScreenEvent::More(MoreAction::Properties)),
            TopBarEvent::Pager(PagerEvent::Previous) => PagedAction::GoTo(current - 1),
            TopBarEvent::Pager(PagerEvent::Next) => PagedAction::GoTo(current + 1),
            TopBarEvent::Pager(PagerEvent::Submit(text)) => return self.page_of(&text),
            // The zoom group
            TopBarEvent::Zoom(ZoomEvent::In) => PagedAction::ZoomIn,
            TopBarEvent::Zoom(ZoomEvent::Out) => PagedAction::ZoomOut,
            TopBarEvent::Zoom(ZoomEvent::Zoom(zoom)) => PagedAction::SetZoom(zoom),
            TopBarEvent::Zoom(ZoomEvent::Fit(fit)) => PagedAction::SetFit(fit),
            // The button closes the bar as well, unlike the key
            TopBarEvent::Search if self.is_search_open => PagedAction::CloseSearch,
            TopBarEvent::Search => PagedAction::OpenSearch,
            TopBarEvent::Present => return Some(ScreenEvent::Present),
            TopBarEvent::Fullscreen => PagedAction::Fullscreen,
            TopBarEvent::More(action) => return Some(ScreenEvent::More(action)),
        };
        Some(ScreenEvent::Do(action))
    }
}

/// The whole screen. `search` draws the find bar, `side` the content of the sidebar (it answers the page that was
/// chosen there), `pages` the list.
pub fn render_document_screen(
    ui: &mut Ui,
    look: Look,
    vm: &ChromeVm,
    search: impl FnOnce(&mut Ui),
    side: impl FnOnce(&mut Ui, widgets::SidebarTab) -> Option<u32>,
    pages: impl FnOnce(&mut Ui),
    out: &mut Vec<ScreenEvent>,
) {
    render_bar(ui, look, vm, out);
    search(ui);
    let status = vm.status.as_ref().map(|(left, mode)| StatusBar {
        left,
        mode: mode.as_deref(),
        // Slides say neither
        zoom: mode.is_some().then_some(vm.zoom.zoom),
    });
    // The bar at the bottom takes its room first
    let body = render_viewer_shell(ui, look, status.as_ref(), |ui| {
        let tab = vm.sidebar.and_then(|sidebar| sidebar.tab).unwrap_or(widgets::SidebarTab::Thumbs);
        render_viewer_body(ui, look, vm.sidebar.as_ref(), |ui| side(ui, tab), pages)
    });
    out.extend(of_body(&body));
    // What floats over both, last
    if vm.is_goto_open {
        render_go_to_page(ui, look, vm, body.room, out);
    }
    if vm.is_phone() && vm.count > 0 {
        render_page_indicator_over(ui.ctx(), look, body.room, vm.current + 1, vm.count);
    }
}

fn render_bar(ui: &mut Ui, look: Look, vm: &ChromeVm, out: &mut Vec<ScreenEvent>) {
    let accepts = |text: &str| parse_page_input(text, vm.count).is_some();
    // The page box counts from one
    let pager = Pager { noun: vm.nouns().0, value: vm.current + 1, total: vm.count, accepts: &accepts };
    let mut events = Vec::new();
    let bar = TopBar {
        kind: vm.kind,
        name: &vm.name,
        phone: vm.is_phone(),
        sidebar_open: vm.sidebar.is_some(),
        // Its button looks pressed while the bar is open
        search_open: vm.is_search_open,
        pager: Some(pager),
        // A phone zooms with two fingers; a tablet has the fit in the zoom menu
        zoom: (!vm.is_phone()).then_some(&vm.zoom),
        fit: (vm.size == Breakpoint::Desktop).then_some(vm.fit),
        // Slides have "Present" in its place
        can_fullscreen: !vm.is_slides(),
        more: &vm.more,
    };
    render_top_bar(ui, look, &bar, &mut events);
    out.extend(events.into_iter().filter_map(|event| vm.of_top_bar(event)));
}

/// What was done in the sidebar or beside the drawer.
fn of_body(body: &BodyShown<Option<u32>>) -> impl Iterator<Item = ScreenEvent> + use<> {
    let tab = body.tab.map(|tab| match tab {
        widgets::SidebarTab::Thumbs => ScreenEvent::Tab(SidebarTab::Thumbs),
        widgets::SidebarTab::Outline => ScreenEvent::Tab(SidebarTab::Outline),
    });
    let page = body.sidebar.flatten().map(|page| ScreenEvent::Do(PagedAction::GoTo(i64::from(page))));
    // At most one of them in one frame
    [tab, page, body.dismissed.then_some(ScreenEvent::CloseDrawer)].into_iter().flatten()
}

fn render_go_to_page(ui: &mut Ui, look: Look, vm: &ChromeVm, room: Rect, out: &mut Vec<ScreenEvent>) {
    let accepts = |text: &str| parse_page_input(text, vm.count).is_some();
    // It opens with the page being read
    let initial = page_input_text(vm.current);
    let field = GoToField { noun: vm.nouns().1, initial: &initial, accepts: &accepts };
    let event = render_go_to_over(ui.ctx(), look, room, &field);
    out.extend(event.into_iter().flat_map(|event| of_go_to(&event, vm)));
}

/// Both answers of the popover close it.
fn of_go_to(event: &GoToEvent, vm: &ChromeVm) -> impl Iterator<Item = ScreenEvent> + use<> {
    let page = match event {
        // The popover lets only a page of this document through
        GoToEvent::Submit(text) => vm.page_of(text),
        GoToEvent::Close => None,
    };
    page.into_iter().chain([ScreenEvent::Do(PagedAction::CloseGoto)])
}

/// What a key does on this screen; `None` for one that it does not know.
#[must_use]
pub fn event_of_key(command: Key, vm: &ChromeVm) -> Option<ScreenEvent> {
    if vm.is_slides()
        && let Some(event) = event_of_slide_key(command, vm)
    {
        return Some(event);
    }
    let state = PagedState {
        // Where the reader is, for "next" and "previous"
        count: vm.count,
        current: vm.current,
        search_open: vm.is_search_open,
        goto_open: vm.is_goto_open,
        can_fullscreen: true,
    };
    // The table of keys is that of all shells
    paged_action(command, &state).map(ScreenEvent::Do)
}

/// What only slides answer; the other keys are those of every document.
fn event_of_slide_key(command: Key, vm: &ChromeVm) -> Option<ScreenEvent> {
    match command {
        Key::ToggleNotes => Some(ScreenEvent::More(MoreAction::Notes)),
        Key::ToggleGrid => Some(ScreenEvent::More(MoreAction::SlideGrid)),
        // The show is what fills the screen
        Key::Present | Key::Fullscreen => Some(ScreenEvent::Present),
        // Before Go to and the search
        Key::Escape if vm.is_grid_open => Some(ScreenEvent::More(MoreAction::SlideGrid)),
        _ => None,
    }
}

/// Does what the user asked for. Answers what this feature cannot do itself: the search and full screen.
pub fn answer(event: ScreenEvent, vm: &ChromeVm, ui: &mut PagedUi, out: &mut Intents) -> Option<PagedAction> {
    match event {
        // What this feature cannot do goes back to the caller
        ScreenEvent::Do(action) => return act(action, vm, ui, out),
        ScreenEvent::More(MoreAction::Notes) => {
            out.push(CommandRequest::of::<Panels>(PanelsPatch {
                notes: Some(!vm.is_notes_open),
                ..PanelsPatch::of(vm.doc)
            }));
        }
        ScreenEvent::More(MoreAction::SlideGrid) => {
            let patch = PanelsPatch { grid: Some(!vm.is_grid_open), ..PanelsPatch::of(vm.doc) };
            out.push(CommandRequest::of::<Panels>(patch));
        }
        ScreenEvent::More(action) => choose(action, vm.doc, out),
        // From the slide on screen. The show belongs to another feature
        ScreenEvent::Present => {
            let params = json!({ "doc": vm.doc, "options": { "fromSlide": vm.current } });
            out.push(CommandRequest::named("show.start", params));
        }
        ScreenEvent::CloseDrawer => ui.is_drawer_open = false,
        // Kept for each document
        ScreenEvent::Tab(tab) => {
            let patch = PanelsPatch { sidebar_tab: Some(tab), ..PanelsPatch::of(vm.doc) };
            out.push(CommandRequest::of::<Panels>(patch));
        }
    }
    None
}

fn act(action: PagedAction, vm: &ChromeVm, ui: &mut PagedUi, out: &mut Intents) -> Option<PagedAction> {
    let zoom = |change: ZoomChange| CommandRequest::of::<Zoom>(ZoomParams { doc: vm.doc, change });
    match action {
        PagedAction::GoTo(page) => {
            // One past an end stays at that end
            let page = u32::try_from(clamp_index(page, i64::from(vm.count))).unwrap_or(0);
            let params = GoToParams { doc: vm.doc, page, offset_pt: None, is_smooth: false };
            out.push(CommandRequest::of::<GoTo>(params));
        }
        PagedAction::ZoomIn => out.push(zoom(ZoomChange::In)),
        PagedAction::ZoomOut => out.push(zoom(ZoomChange::Out)),
        PagedAction::SetZoom(to) => out.push(zoom(ZoomChange::To(to))),
        PagedAction::SetFit(fit) => out.push(zoom(ZoomChange::Fit(fit))),
        // Only the window knows these
        PagedAction::OpenGoto => ui.is_goto_open = true,
        PagedAction::CloseGoto => ui.is_goto_open = false,
        PagedAction::ToggleSidebar if vm.size == Breakpoint::Desktop => {
            // Saved, for every document
            out.push(save(ViewSettingsPatch { show_sidebar: Some(vm.sidebar.is_none()), ..Default::default() }));
        }
        PagedAction::ToggleSidebar => ui.is_drawer_open = !ui.is_drawer_open,
        PagedAction::OpenSearch
        | PagedAction::CloseSearch
        | PagedAction::SearchNext
        | PagedAction::SearchPrevious
        | PagedAction::Fullscreen => return Some(action),
    }
    None
}

/// The preferences belong to another feature, which is reached by the name of its command.
fn save(patch: ViewSettingsPatch) -> CommandRequest {
    // Nothing in a patch can fail to be written
    CommandRequest::named("settings.update", serde_json::to_value(patch).unwrap_or(Value::Null))
}

/// An item of the More menu, on every screen. A preference is saved first, so that the file and the document do not differ after a fault.
pub fn choose(action: MoreAction, doc: DocId, out: &mut Intents) {
    let patch = ViewSettingsPatch::default();
    let change = |patch: ViewPatch| CommandRequest::of::<Change>(ChangeParams { doc, patch });
    match action {
        // These only need the settings: the view follows them
        MoreAction::Layout(layout) => out.push(save(ViewSettingsPatch { layout: Some(layout), ..patch })),
        MoreAction::Status(is_shown) => out.push(save(ViewSettingsPatch { show_status_bar: Some(is_shown), ..patch })),
        MoreAction::Theme(theme) => out.push(save(ViewSettingsPatch { app_theme: Some(theme), ..patch })),
        MoreAction::Gridlines(is_shown) => {
            out.push(save(ViewSettingsPatch { show_gridlines: Some(is_shown), ..patch }));
        }
        // The engine draws these, so the document changes as well
        MoreAction::Paper(paper) => out.extend([
            save(ViewSettingsPatch { paper: Some(paper), ..patch }),
            change(ViewPatch { paper: Some(paper), ..ViewPatch::default() }),
        ]),
        MoreAction::Markup(is_shown) => out.extend([
            save(ViewSettingsPatch { show_markup: Some(is_shown), ..patch }),
            change(ViewPatch { markup: Some(is_shown), ..ViewPatch::default() }),
        ]),
        MoreAction::FieldCodes(is_shown) => out.extend([
            save(ViewSettingsPatch { show_field_codes: Some(is_shown), ..patch }),
            change(ViewPatch { field_codes: Some(is_shown), ..ViewPatch::default() }),
        ]),
        // Dialogs lie over every screen, so another feature has them
        MoreAction::Properties => out.push(CommandRequest::named("interaction.showPanel", json!("properties"))),
        MoreAction::Shortcuts => out.push(CommandRequest::named("interaction.showPanel", json!("shortcuts"))),
        // The cells belong to `sheet`
        MoreAction::Recalc => out.push(CommandRequest::named("sheet.recalc", json!(doc))),
        // `answer` knows whether these are open; the last is of the VS Code editor
        MoreAction::Notes | MoreAction::SlideGrid | MoreAction::ReopenAsText => {}
    }
}
