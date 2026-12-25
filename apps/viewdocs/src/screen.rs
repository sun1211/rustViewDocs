//! What fills the window: the active document, or the home screen while none is open.

use eframe::egui::{Context, Ui, ViewportCommand};
use vd_contracts::{DocumentKind, EngineStatus, OpenDocuments, PictureList};
use vd_feature_documents::OpenState;
use vd_feature_documents::ui::{
    HomeEvent, Times, announce, answer, banner_vm, home_vm, render_document_banner, render_home, render_tabs, tabs_vm,
    window_title,
};
use vd_feature_find::ui::{FindVm, cell_hits, find_vm, hits_on, missing_word, render_find_bar, request_of};
use vd_feature_interaction::ui::render_dialogs;
use vd_feature_interaction::{Dialogs, Panel, ShowPanel};
use vd_feature_links::ui::{follow, page_links};
use vd_feature_outline::ui::{OutlineUi, outline_vm, render_outline_panel};
use vd_feature_render::ui::{PageAsk, PageOver, ShownPages, ShownThumbnails, ThumbnailsAsk};
use vd_feature_search::ui::{PaletteUi, other_spellings, palette_vm, render_palette_panel};
use vd_feature_selection::Copy;
use vd_feature_selection::ui::{PagePlace, TextPointer, selection_on};
use vd_feature_sheet::ui::{
    Left, Marks, SheetEvent, SheetParts, SheetScreenVm, SheetUi, Shown, answer as answer_sheet,
    event_of_key as sheet_event_of_key, render_sheet_screen, sheet_screen_vm,
};
use vd_feature_slide_show::ui::{NotesAsk, ShowUi, end_show, hidden_slides, render_show, render_with_notes, show_vm};
use vd_feature_view::ui::{
    ChromeVm, PageSlot, PagedScreenVm, PagedUi, ScreenEvent, answer as answer_screen, choose, chrome_vm, event_of_key,
    paged_screen_vm, render_document_screen, render_paged_screen,
};
use vd_feature_view::{GoTo, GoToParams, View};
use vd_kernel::{CommandRequest, ReadView};
use vd_platform::{LogLevel, Platform};
use vd_shell::{Root, toggle_full_screen};
use vd_ui_kit::Intents;
use vd_ui_kit::theme::Breakpoint;
use vd_ui_kit::widgets::{EmptyStateEvent, Look, SidebarTab, render_drop_veil, render_engine_stopped};
use vd_viewer_model::keys::Command;
use vd_viewer_model::more_items::MoreAction;
use vd_viewer_model::palette::PaletteMode;
use vd_viewer_model::screen_commands::PagedAction;

use crate::restart::Restart;

/// Joins the screens of the features.
pub struct Screen {
    platform: Platform,
    restart: Restart,
    smoke_exit: bool,
    pages: ShownPages,
    thumbnails: ShownThumbnails,
    /// All slides at once.
    grid: ShownThumbnails,
    show: ShowUi,
    paged: PagedUi,
    sheet: SheetUi,
    outline: OutlineUi,
    pointer: TextPointer,
    /// The width the screen was drawn for; a key comes after the drawing.
    size: Breakpoint,
    /// Clicks on the home screen, answered after the frame.
    clicked: Vec<HomeEvent>,
    palette: PaletteUi,
    /// The title the window has.
    title: String,
    /// Commands chosen in the palette, for the shell.
    chosen: Vec<Command>,
}

impl Screen {
    pub(crate) fn new(platform: Platform, restart: Restart, smoke_exit: bool) -> Self {
        Self {
            platform,
            restart,
            smoke_exit,
            // Nothing is shown yet
            pages: ShownPages::default(),
            thumbnails: ShownThumbnails::new(PictureList::Sidebar),
            grid: ShownThumbnails::new(PictureList::Grid),
            show: ShowUi::default(),
            paged: PagedUi::default(),
            sheet: SheetUi::default(),
            outline: OutlineUi::default(),
            pointer: TextPointer::default(),
            // The first frame tells the real one
            size: Breakpoint::Desktop,
            clicked: Vec::new(),
            // Closed, and nothing chosen
            palette: PaletteUi::default(),
            title: String::new(),
            chosen: Vec::new(),
        }
    }

    /// The screen comes from `view`, the pixels of pages and thumbnails from `render`; neither knows the other.
    fn render_document(&mut self, ui: &mut Ui, look: Look, view: &ReadView, vms: &DocumentVms, out: &mut Intents) {
        let (thumbnails, outline) = (&mut self.thumbnails, &mut self.outline);
        let page_parts = PageParts { pages: &mut self.pages, pointer: &mut self.pointer };
        let (mut events, mut asked, mut of_slides) = (Vec::new(), Intents::new(), Vec::new());
        // The thumbnails need the shape of every page
        let sizes = view.document::<View>(vms.paged.doc).map(|shown| shown.sizes.clone()).unwrap_or_default();
        let hidden = hidden_slides(view, vms.paged.doc);
        let ask = ThumbnailsAsk {
            doc: vms.paged.doc,
            noun: vms.paged.noun,
            sizes: sizes.as_slice(),
            current: vms.chrome.current,
            hidden: &hidden,
        };
        // The banner, and the find bar when it is open
        let is_phone = vms.chrome.size == Breakpoint::Phone;
        let mut found = Intents::new();
        let banner = banner_vm(view, vms.paged.doc);
        let search = |ui: &mut Ui| {
            banner
                .into_iter()
                .for_each(|banner| render_document_banner(ui, look, banner, vms.paged.doc, is_phone, &mut found));
            vms.find.iter().for_each(|find| render_find(ui, look, view, find, is_phone, &mut found));
        };
        // Each part is drawn by the feature that has its pixels
        let side = |ui: &mut Ui, tab: SidebarTab| match tab {
            SidebarTab::Thumbs => thumbnails.render_sidebar_thumbnails(ui, look, view, &ask, &mut asked),
            SidebarTab::Outline => render_outline_side(ui, look, view, &vms.chrome, outline, &mut asked),
        };
        let middle = Middle { grid: &mut self.grid, pages: page_parts, ask: &ask };
        let list = |ui: &mut Ui| render_middle(ui, look, view, vms, middle, (&mut of_slides, out));
        render_document_screen(ui, look, &vms.chrome, search, side, list, &mut events);
        out.append(&mut found);
        out.append(&mut asked);
        // Only now: the parts above still borrow what an answer changes
        for event in events.into_iter().chain(of_slides) {
            answer_event(ui.ctx(), event, &vms.chrome, &mut self.paged, out);
        }
    }

    /// A workbook: the cells from `sheet`, the tab and the zoom from `view`, the marks from `find`.
    fn render_workbook(&mut self, ui: &mut Ui, look: Look, view: &ReadView, vm: &SheetScreenVm, out: &mut Intents) {
        let (find, hits) = (find_vm(view, vm.doc), cell_hits(view, vm.doc));
        // The banner, and the find bar when it is open
        let is_phone = vm.size == Breakpoint::Phone;
        let mut found = Intents::new();
        let banner = banner_vm(view, vm.doc);
        let search = |ui: &mut Ui| {
            banner
                .into_iter()
                .for_each(|banner| render_document_banner(ui, look, banner, vm.doc, is_phone, &mut found));
            find.iter().for_each(|find| render_find(ui, look, view, find, is_phone, &mut found));
        };
        let marks = |sheet: u32| Marks { hits: hits.cells_on(sheet), current: hits.current_on(sheet) };
        let parts = SheetParts { view, marks: &marks };
        let events = render_sheet_screen(ui, look, vm, &mut self.sheet, parts, search, out);
        out.append(&mut found);
        // Only now: the screen above still borrows what an answer changes
        for event in events {
            let action = answer_sheet_event(event, vm, &mut self.sheet, out);
            // The shell does it for the key; here the button was clicked
            action
                .iter()
                .filter(|action| **action == PagedAction::Fullscreen)
                .for_each(|_| toggle_full_screen(ui.ctx()));
        }
    }

    /// The active document or the home screen.
    fn render_screens(&mut self, ui: &mut Ui, look: Look, view: &ReadView, out: &mut Intents) {
        let size = self.size;
        // The next show starts afresh
        end_show(&mut self.show);
        // Above every document, whatever its kind
        let tabs = tabs_vm(view);
        let is_add = tabs.is_some_and(|tabs| render_tabs(ui, look, &tabs, size == Breakpoint::Phone, out));
        self.clicked.extend(is_add.then_some(HomeEvent::Home(EmptyStateEvent::Open)));
        let sheet = sheet_vm(view, &mut self.sheet, size);
        let chrome = chrome_of(view, &mut self.paged, size);
        let vms = chrome.zip(paged_screen_vm(view)).map(|((chrome, find), paged)| DocumentVms { chrome, paged, find });
        match (sheet, vms) {
            // A workbook has no pages, though `view` could list none
            (Some(vm), _) => self.render_workbook(ui, look, view, &vm, out),
            (None, Some(vms)) => self.render_document(ui, look, view, &vms, out),
            (None, None) => self.render_home_screen(ui, look, view),
        }
        self.render_palette(ui.ctx(), look, view, out);
        // At home the drop zone itself changes
        if is_dragged_over(ui.ctx()) && has_documents(view) {
            render_drop_veil(ui.ctx(), look);
        }
        render_dialogs(ui.ctx(), look, view, out);
        // Pages and thumbnails that scrolled away are let go
        self.pages.end_frame(ui.ctx().cumulative_frame_nr());
        self.thumbnails.end_frame(out);
        self.grid.end_frame(out);
        // Asked for inside a frame, so a frame has really been built
        let close = self.smoke_exit.then_some(ViewportCommand::Close);
        close.into_iter().for_each(|command| ui.ctx().send_viewport_cmd(command));
    }

    /// The palette over everything but a question, which waits for its answer first.
    fn render_palette(&mut self, ctx: &Context, look: Look, view: &ReadView, out: &mut Intents) {
        let dialogs = view.slice::<Dialogs>();
        self.chosen.extend(self.palette.follow(dialogs.and_then(palette_of), out));
        let vm = palette_vm(view, &self.palette).filter(|_| dialogs.is_none_or(|dialogs| dialogs.current().is_none()));
        // Nothing while it is closed
        vm.iter().for_each(|vm| render_palette_panel(ctx, look, vm, &mut self.palette, out));
    }

    /// The engine was given up on: the only way on is a new run of the app.
    fn render_stopped(&mut self, ui: &mut Ui, look: Look) {
        let is_asked = render_engine_stopped(ui, look);
        is_asked.then(|| self.start_again(ui.ctx()));
    }

    /// Ends this run as the close button does; another one follows it.
    fn start_again(&self, ctx: &Context) {
        self.restart.ask();
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    /// The title follows the document in front.
    fn follow_title(&mut self, ctx: &Context, view: &ReadView) {
        let title = window_title(view);
        // Told once, not in every frame
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn render_home_screen(&mut self, ui: &mut Ui, look: Look, view: &ReadView) {
        let clock = &self.platform.clock;
        // Recent files say "Today" or "Yesterday"
        let times = Times { now: clock.local(), to_local: &|at_ms| clock.local_at(at_ms) };
        render_home(ui, look, &home_vm(view), times, is_dragged_over(ui.ctx()), &mut self.clicked);
    }
}

fn is_stopped(view: &ReadView) -> bool {
    view.slice::<EngineStatus>() == Some(&EngineStatus::Stopped)
}

/// Files are dragged over the window; a text that is dragged is none.
fn is_dragged_over(ctx: &Context) -> bool {
    ctx.input(|input| !input.raw.hovered_files.is_empty())
}

fn has_documents(view: &ReadView) -> bool {
    view.slice::<OpenDocuments>().is_some_and(|documents| !documents.list.is_empty())
}

/// Which palette is open.
fn palette_of(dialogs: &Dialogs) -> Option<PaletteMode> {
    match dialogs.panel? {
        Panel::Palette => Some(PaletteMode::All),
        Panel::PaletteContent => Some(PaletteMode::Content),
        // Drawn by `interaction`
        Panel::Properties | Panel::Shortcuts => None,
    }
}

/// The palette that a key opens; `None` for every other key.
fn palette_for(command: Command, view: &ReadView) -> Option<Panel> {
    // Its own shortcut closes it: the field sees that key first
    match command {
        Command::Palette => Some(Panel::Palette),
        // With no document there is no text to search
        Command::SearchAll if has_documents(view) => Some(Panel::PaletteContent),
        Command::SearchAll => Some(Panel::Palette),
        _ => None,
    }
}

/// The find bar; when nothing was found, with other spellings from the index of `search`.
fn render_find(ui: &mut Ui, look: Look, view: &ReadView, vm: &FindVm, is_phone: bool, out: &mut Intents) {
    let words = other_spellings(view, vm.doc, missing_word(view, vm.doc), out);
    render_find_bar(ui, look, vm, is_phone, &words, out);
}

/// What the screen of a document is drawn from.
struct DocumentVms {
    chrome: ChromeVm,
    paged: PagedScreenVm,
    /// `None` while the find bar is closed.
    find: Option<FindVm>,
}

/// What stands around the pages; `view` does not know whether the find bar is open.
fn chrome_of(view: &ReadView, paged: &mut PagedUi, size: Breakpoint) -> Option<(ChromeVm, Option<FindVm>)> {
    let mut chrome = chrome_vm(view, paged, size)?;
    // The button in the bar and Escape depend on it
    let find = find_vm(view, chrome.doc);
    chrome.is_search_open = find.is_some();
    Some((chrome, find))
}

/// The workbook in front; `None` for every other document.
fn sheet_vm(view: &ReadView, ui: &mut SheetUi, size: Breakpoint) -> Option<SheetScreenVm> {
    // Neither feature knows the other
    let shown = |doc| {
        let shown = view.document::<View>(doc)?;
        Some(Shown { sheet: shown.sheet, zoom: shown.zoom, is_sidebar_open: shown.is_sheet_sidebar_open })
    };
    let mut vm = sheet_screen_vm(view, ui, shown, size)?;
    // The button in the bar and Escape depend on it
    vm.is_search_open = find_vm(view, vm.doc).is_some();
    Some(vm)
}

/// Hands on what the screen of a workbook cannot do itself; answers what only the window can.
fn answer_sheet_event(
    event: SheetEvent,
    vm: &SheetScreenVm,
    ui: &mut SheetUi,
    out: &mut Intents,
) -> Option<PagedAction> {
    match answer_sheet(event, vm, ui, out)? {
        // The menu is that of the other screens
        Left::More(action) => {
            choose(action, vm.doc, out);
            None
        }
        Left::Do(action) => {
            // The search, if it is about it
            out.extend(request_of(action, vm.doc));
            Some(action)
        }
    }
}

/// What draws the pages and what follows the pointer over them.
struct PageParts<'a> {
    pages: &'a mut ShownPages,
    pointer: &'a mut TextPointer,
}

/// What stands in the middle of the screen.
struct Middle<'a> {
    grid: &'a mut ShownThumbnails,
    pages: PageParts<'a>,
    ask: &'a ThumbnailsAsk<'a>,
}

/// The pages, or what slides have in their place.
fn render_middle(
    ui: &mut Ui,
    look: Look,
    view: &ReadView,
    vms: &DocumentVms,
    middle: Middle<'_>,
    asked: (&mut Vec<ScreenEvent>, &mut Intents),
) {
    let (events, out) = asked;
    // Only slides have notes and a grid
    if vms.chrome.kind == DocumentKind::Slides {
        render_slides(ui, look, view, vms, middle, (events, out));
    } else {
        render_pages(ui, look, view, &vms.paged, middle.pages, out);
    }
}

/// One slide or all of them, and the notes below.
fn render_slides(
    ui: &mut Ui,
    look: Look,
    view: &ReadView,
    vms: &DocumentVms,
    middle: Middle<'_>,
    asked: (&mut Vec<ScreenEvent>, &mut Intents),
) {
    let (chrome, (events, out)) = (&vms.chrome, asked);
    let notes = NotesAsk { doc: chrome.doc, slide: chrome.current, is_open: chrome.is_notes_open };
    // The grid takes the place of the slide until one is chosen
    let is_toggled = render_with_notes(ui, look, view, notes, |ui| {
        if chrome.is_grid_open {
            render_all_slides(ui, look, view, middle, events, out);
        } else {
            render_pages(ui, look, view, &vms.paged, middle.pages, out);
        }
    });
    // The heading of the notes
    events.extend(is_toggled.then_some(ScreenEvent::More(MoreAction::Notes)));
}

fn render_all_slides(
    ui: &mut Ui,
    look: Look,
    view: &ReadView,
    middle: Middle<'_>,
    events: &mut Vec<ScreenEvent>,
    out: &mut Intents,
) {
    let picked = middle.grid.render_grid(ui, look, view, middle.ask, out);
    // The grid closes with a choice
    let go_to =
        |slide: u32| [ScreenEvent::Do(PagedAction::GoTo(slide.into())), ScreenEvent::More(MoreAction::SlideGrid)];
    events.extend(picked.map(go_to).into_iter().flatten());
}

fn render_pages(ui: &mut Ui, look: Look, view: &ReadView, vm: &PagedScreenVm, parts: PageParts<'_>, out: &mut Intents) {
    let PageParts { pages, pointer } = parts;
    // Text and links of the pages in view
    let contents = view.document::<View>(vm.doc).map(|shown| shown.contents.clone()).unwrap_or_default();
    let mut followed = None;
    // Called for each page that is on screen or near it
    let mut page = |ui: &mut Ui, slot: &PageSlot<'_>| {
        let PageSlot { doc, at, noun, css_per_pt, ref pictures } = *slot;
        let content = contents.get(&at.index);
        let links = content.map_or(&[][..], |content| &content.links);
        // Each feature gives its layer, and `render` draws them in their order
        let (selection, named) = (selection_on(view, doc, at.index), page_links(links));
        let hits = hits_on(view, doc, at.index);
        let text = content.map(|content| &content.runs[..]);
        let over =
            PageOver { selection: &selection, hits: &hits.rects, current_hit: hits.current, links: &named, text };
        let shown =
            pages.render_shown_page(ui, look, view, &PageAsk { doc, at, noun, css_per_pt, items: pictures, over });
        // At most one link in a frame
        followed = followed.take().or(shown.link.and_then(|index| follow(doc, links, index)));
        pointer.see(PagePlace { page: at.index, rect: at.rect, css_per_pt }, shown.text.as_ref());
    };
    render_paged_screen(ui, look, vm, &mut page, out);
    pointer.end_frame(ui, view, vm.doc, out);
    out.extend(followed);
}

/// The outline, worked out only while it is on screen. The page glides to the heading that was chosen.
fn render_outline_side(
    ui: &mut Ui,
    look: Look,
    view: &ReadView,
    vm: &ChromeVm,
    state: &mut OutlineUi,
    out: &mut Intents,
) -> Option<u32> {
    let outline = outline_vm(view, state, vm.doc, vm.current);
    let page = render_outline_panel(ui, look, &outline, state);
    let go_to = page.map(|page| GoToParams { doc: vm.doc, page, offset_pt: None, is_smooth: true });
    out.extend(go_to.map(CommandRequest::of::<GoTo>));
    // Answered already, unlike a thumbnail, which jumps
    None
}

/// What the screen of the document cannot do itself.
fn answer_event(ctx: &Context, event: ScreenEvent, vm: &ChromeVm, paged: &mut PagedUi, out: &mut Intents) {
    let Some(action) = answer_screen(event, vm, paged, out) else { return };
    // Of the window, and of the search
    if action == PagedAction::Fullscreen {
        toggle_full_screen(ctx);
    }
    out.extend(request_of(action, vm.doc));
}

/// Whether the pages of the document in front are about to be laid out. A sheet has none.
fn is_unmeasured(view: &ReadView) -> bool {
    let documents = view.slice::<OpenDocuments>();
    let active = documents.and_then(|documents| documents.get(documents.active?));
    // Without their sizes there is nothing to draw but an empty screen
    active.filter(|document| document.kind != DocumentKind::Sheet).is_some_and(|document| {
        view.document::<View>(document.id).is_some_and(|shown| shown.sizes.is_empty() && shown.failure.is_none())
    })
}

impl Root for Screen {
    fn is_hurried(&self, view: &ReadView) -> bool {
        // A question, about a password or a large file, waits for the user and not for a job
        let is_asked = view.slice::<Dialogs>().is_some_and(|dialogs| dialogs.current().is_some());
        let is_opening = view.slice::<OpenState>().is_some_and(|state| !state.opening.is_empty());
        !is_asked && (is_opening || is_unmeasured(view))
    }

    fn render_root(&mut self, ui: &mut Ui, look: Look, size: Breakpoint, view: &ReadView, out: &mut Intents) {
        self.size = size;
        // Told in every frame, whatever is on the screen
        self.follow_title(ui.ctx(), view);
        out.extend(announce(view));
        match (is_stopped(view), show_vm(view)) {
            // No engine will come any more, so nothing else can be done
            (true, _) => self.render_stopped(ui, look),
            // The show lies over everything, whatever tab is in front
            (false, Some(show)) => render_show(ui, look, &show, &mut self.show, out),
            (false, None) => self.render_screens(ui, look, view, out),
        }
    }

    fn run(&mut self, command: Command, view: &ReadView, out: &mut Intents) {
        // Its one button is all there is
        if is_stopped(view) {
            return;
        }
        // The file picker keeps the frame waiting, so it is answered after it
        if command == Command::Open {
            self.clicked.push(HomeEvent::Home(EmptyStateEvent::Open));
            return;
        }
        // The show takes its own keys, and nothing below it answers one
        if show_vm(view).is_some() {
            return;
        }
        // Also over the home screen
        if let Some(palette) = palette_for(command, view) {
            out.push(CommandRequest::of::<ShowPanel>(Some(palette)));
            return;
        }
        // The other keys are for the document in front; the shell does full screen itself
        let Some((vm, _)) = chrome_of(view, &mut self.paged, self.size) else { return };
        if command == Command::Copy {
            out.push(CommandRequest::of::<Copy>(vm.doc));
            return;
        }
        // A workbook has a screen of its own
        if let Some(vm) = sheet_vm(view, &mut self.sheet, self.size) {
            let event = sheet_event_of_key(command, &vm);
            event.and_then(|event| answer_sheet_event(event, &vm, &mut self.sheet, out));
            return;
        }
        if let Some(event) = event_of_key(command, &vm) {
            let left = answer_screen(event, &vm, &mut self.paged, out);
            out.extend(left.and_then(|action| request_of(action, vm.doc)));
        }
    }

    fn take_commands(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.chosen)
    }

    fn after_frame(&mut self, out: &mut Intents) {
        for event in std::mem::take(&mut self.clicked) {
            // The kind only: an error can name a file
            if let Err(error) = answer(event, &*self.platform.dialogs, out) {
                self.platform.log.write(LogLevel::Warn, &format!("no file picker: {}", error.kind()));
            }
        }
    }
}
