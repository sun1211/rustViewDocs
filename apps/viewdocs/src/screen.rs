//! What fills the window: the active document, or the home screen while none is open.

use eframe::egui::{Context, Ui, ViewportCommand};
use vd_feature_documents::ui::{HomeEvent, Times, answer, home_vm, render_home};
use vd_feature_find::ui::{FindVm, find_vm, hits_on, render_find_bar, request_of};
use vd_feature_interaction::ui::render_dialogs;
use vd_feature_links::ui::{follow, page_links};
use vd_feature_outline::ui::{OutlineUi, outline_vm, render_outline_panel};
use vd_feature_render::ui::{PageAsk, PageOver, ShownPages, ShownThumbnails, ThumbnailsAsk};
use vd_feature_selection::Copy;
use vd_feature_selection::ui::{PagePlace, TextPointer, selection_on};
use vd_feature_view::ui::{
    ChromeVm, PageSlot, PagedScreenVm, PagedUi, ScreenEvent, answer as answer_screen, chrome_vm, event_of_key,
    paged_screen_vm, render_document_screen, render_paged_screen,
};
use vd_feature_view::{GoTo, GoToParams, View};
use vd_kernel::{CommandRequest, ReadView};
use vd_platform::{LogLevel, Platform};
use vd_shell::{Root, toggle_full_screen};
use vd_ui_kit::Intents;
use vd_ui_kit::theme::Breakpoint;
use vd_ui_kit::widgets::{EmptyStateEvent, Look, SidebarTab};
use vd_viewer_model::keys::Command;
use vd_viewer_model::screen_commands::PagedAction;

/// Joins the screens of the features.
pub struct Screen {
    platform: Platform,
    smoke_exit: bool,
    pages: ShownPages,
    thumbnails: ShownThumbnails,
    paged: PagedUi,
    outline: OutlineUi,
    pointer: TextPointer,
    /// The width the screen was drawn for; a key comes after the drawing.
    size: Breakpoint,
    /// Clicks on the home screen, answered after the frame.
    clicked: Vec<HomeEvent>,
}

impl Screen {
    pub(crate) fn new(platform: Platform, smoke_exit: bool) -> Self {
        Self {
            platform,
            smoke_exit,
            // Nothing is shown yet
            pages: ShownPages::default(),
            thumbnails: ShownThumbnails::default(),
            paged: PagedUi::default(),
            outline: OutlineUi::default(),
            pointer: TextPointer::default(),
            // The first frame tells the real one
            size: Breakpoint::Desktop,
            clicked: Vec::new(),
        }
    }

    /// The screen comes from `view`, the pixels of pages and thumbnails from `render`; neither knows the other.
    fn render_document(&mut self, ui: &mut Ui, look: Look, view: &ReadView, vms: &DocumentVms, out: &mut Intents) {
        let (thumbnails, outline) = (&mut self.thumbnails, &mut self.outline);
        let page_parts = PageParts { pages: &mut self.pages, pointer: &mut self.pointer };
        let (mut events, mut asked) = (Vec::new(), Intents::new());
        // The thumbnails need the shape of every page
        let sizes = view.document::<View>(vms.paged.doc).map(|shown| shown.sizes.clone()).unwrap_or_default();
        let ask = ThumbnailsAsk {
            doc: vms.paged.doc,
            noun: vms.paged.noun,
            sizes: sizes.as_slice(),
            current: vms.chrome.current,
        };
        // The find bar, when it is open
        let is_phone = vms.chrome.size == Breakpoint::Phone;
        let mut found = Intents::new();
        let search = |ui: &mut Ui| {
            vms.find.iter().for_each(|find| render_find_bar(ui, look, find, is_phone, &mut found));
        };
        // Each part is drawn by the feature that has its pixels
        let side = |ui: &mut Ui, tab: SidebarTab| match tab {
            SidebarTab::Thumbs => thumbnails.render_sidebar_thumbnails(ui, look, view, &ask, &mut asked),
            SidebarTab::Outline => render_outline_side(ui, look, view, &vms.chrome, outline, &mut asked),
        };
        let list = |ui: &mut Ui| render_pages(ui, look, view, &vms.paged, page_parts, out);
        render_document_screen(ui, look, &vms.chrome, search, side, list, &mut events);
        out.append(&mut found);
        out.append(&mut asked);
        // Only now: the parts above still borrow what an answer changes
        for event in events {
            answer_event(ui.ctx(), event, &vms.chrome, &mut self.paged, out);
        }
    }
    fn render_home_screen(&mut self, ui: &mut Ui, look: Look, view: &ReadView) {
        let clock = &self.platform.clock;
        // Recent files say "Today" or "Yesterday"
        let times = Times { now: clock.local(), to_local: &|at_ms| clock.local_at(at_ms) };
        render_home(ui, look, &home_vm(view), times, &mut self.clicked);
    }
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

/// What draws the pages and what follows the pointer over them.
struct PageParts<'a> {
    pages: &'a mut ShownPages,
    pointer: &'a mut TextPointer,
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

impl Root for Screen {
    fn render_root(&mut self, ui: &mut Ui, look: Look, size: Breakpoint, view: &ReadView, out: &mut Intents) {
        self.size = size;
        let chrome = chrome_of(view, &mut self.paged, size);
        let vms = chrome.zip(paged_screen_vm(view)).map(|((chrome, find), paged)| DocumentVms { chrome, paged, find });
        match vms {
            Some(vms) => self.render_document(ui, look, view, &vms, out),
            None => self.render_home_screen(ui, look, view),
        }
        render_dialogs(ui.ctx(), look, view, out);
        // Pages and thumbnails that scrolled away are let go
        self.pages.end_frame(ui.ctx().cumulative_frame_nr());
        self.thumbnails.end_frame(out);
        // Asked for inside a frame, so a frame has really been built
        let close = self.smoke_exit.then_some(ViewportCommand::Close);
        close.into_iter().for_each(|command| ui.ctx().send_viewport_cmd(command));
    }

    fn run(&mut self, command: Command, view: &ReadView, out: &mut Intents) {
        // The file picker keeps the frame waiting, so it is answered after it
        if command == Command::Open {
            self.clicked.push(HomeEvent::Home(EmptyStateEvent::Open));
            return;
        }
        // The other keys are for the document in front; the shell does full screen itself
        let Some((vm, _)) = chrome_of(view, &mut self.paged, self.size) else { return };
        if command == Command::Copy {
            out.push(CommandRequest::of::<Copy>(vm.doc));
            return;
        }
        if let Some(event) = event_of_key(command, &vm) {
            let left = answer_screen(event, &vm, &mut self.paged, out);
            out.extend(left.and_then(|action| request_of(action, vm.doc)));
        }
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
