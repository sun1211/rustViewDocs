//! The screen of a document made of pages: the scrolling list of the active document. The pixels of a page belong to the
//! `render` feature, so whoever joins the two hands them in.
// Ported: $SRC packages/ui-dom/src/viewers/paged-viewer.tsx (what it tells the host)

mod chrome;

use std::sync::Arc;

use eframe::egui::Ui;
use vd_contracts::{DocId, DocumentKind, OpenDocuments, PictureItem};
use vd_kernel::{CommandRequest, ReadView};
use vd_paged_view::layout::PagedLayout;
use vd_paged_view::zoom::CSS_PER_PT;
use vd_ui_kit::Intents;
use vd_ui_kit::paged_list::{
    MountedPage, PageNoun, PagedList, PagedViewport, ScrollRequest, render_paged_list, room_without_bars,
};
use vd_ui_kit::widgets::Look;

pub use chrome::{ChromeVm, PagedUi, ScreenEvent, answer, choose, chrome_vm, event_of_key, render_document_screen};

use crate::look::Screen;
use crate::{Scroll, View, Viewport, ViewportParams, Zoom, ZoomChange, ZoomParams};

/// The list of pages of the active document.
#[derive(Clone, Debug)]
pub struct PagedScreenVm {
    pub doc: DocId,
    pub noun: PageNoun,
    pub css_per_pt: f64,
    pub layout: Arc<PagedLayout>,
    pub scroll: Scroll,
    pub pictures: Arc<Vec<PictureItem>>,
    /// The viewport as it was reported last.
    reported: Screen,
    /// The sizes of the pages are known.
    has_pages: bool,
}

/// The active document; `None` when none is open.
#[must_use]
pub fn paged_screen_vm(view: &ReadView) -> Option<PagedScreenVm> {
    // The document of the tab in front
    let documents = view.slice::<OpenDocuments>()?;
    let document = documents.get(documents.active?)?;
    let shown = view.document::<View>(document.id)?;
    let noun = if document.kind == DocumentKind::Slides { PageNoun::Slide } else { PageNoun::Page };
    // Shared, not copied: a long document has many pages
    Some(PagedScreenVm {
        doc: document.id,
        noun,
        css_per_pt: shown.zoom * CSS_PER_PT,
        layout: shown.layout.clone(),
        scroll: shown.scroll,
        pictures: shown.pictures.clone(),
        reported: shown.own.screen,
        has_pages: !shown.sizes.is_empty(),
    })
}

/// A page to be drawn, and the pictures that belong on it: the whole page first, then tiles.
pub struct PageSlot<'a> {
    pub doc: DocId,
    pub at: &'a MountedPage,
    pub noun: PageNoun,
    pub css_per_pt: f64,
    pub pictures: Vec<PictureItem>,
}

impl PagedScreenVm {
    fn slot<'a>(&self, at: &'a MountedPage) -> PageSlot<'a> {
        let pictures = self.pictures.iter().filter(|item| item.index == at.index).copied().collect();
        PageSlot { doc: self.doc, at, noun: self.noun, css_per_pt: self.css_per_pt, pictures }
    }

    /// Where to scroll to, in a list of this height. Each number counts once, so asking again does no harm.
    fn request(&self, height_css: f64) -> Option<ScrollRequest> {
        // Number 0 is a document that nobody has scrolled yet
        let Scroll { number, top_css, is_smooth } = self.scroll;
        let request = ScrollRequest::to_top(&self.layout, top_css, height_css, number, is_smooth);
        request.filter(|_| number > 0)
    }

    /// The command that tells what is shown now; `None` when that was told already.
    fn report(&self, shown: &PagedViewport, pixel_ratio: f64) -> Option<CommandRequest> {
        // The sidebar comes with the pages and narrows the list: told before, every first page would be drawn twice
        if !self.has_pages {
            return None;
        }
        let view = shown.view;
        let screen = Screen { width: view.w, height: view.h, left: view.x, top: view.y, pixel_ratio };
        // A list that is told the same again would be drawn for ever
        let Screen { width, height, left, top, pixel_ratio } = Some(screen).filter(|now| *now != self.reported)?;
        // The list answers a request in the frame that it comes with
        let scroll = self.scroll.number;
        let params = ViewportParams { doc: self.doc, width, height, left, top, pixel_ratio, scroll };
        Some(CommandRequest::of::<Viewport>(params))
    }
}

/// The list over all the room there is. `page` draws the pixels of one page.
pub fn render_paged_screen(
    ui: &mut Ui,
    look: Look,
    vm: &PagedScreenVm,
    page: &mut dyn FnMut(&mut Ui, &PageSlot<'_>),
    out: &mut Intents,
) {
    // The id keeps the scroll places of two documents apart
    let document = vm.doc.0.to_string();
    let request = vm.request(f64::from(room_without_bars(ui.available_size(), &vm.layout).y));
    // As in `$SRC`, the arrows go from slide to slide
    let arrows_scroll = vm.noun == PageNoun::Page;
    let list = PagedList { document: &document, layout: &vm.layout, request, arrows_scroll };
    let shown = render_paged_list(ui, look, &list, &mut |ui, at| page(ui, &vm.slot(at)));
    out.extend(vm.report(&shown, f64::from(ui.pixels_per_point())));
    // Ctrl+wheel or a pinch
    let zoom = shown.zoom_by.map(|factor| ZoomParams { doc: vm.doc, change: ZoomChange::By(factor) });
    out.extend(zoom.map(CommandRequest::of::<Zoom>));
}
