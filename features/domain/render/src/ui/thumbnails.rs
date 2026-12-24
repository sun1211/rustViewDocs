//! The thumbnails of the sidebar and of the grid of slides: the list tells which are near the viewport, and only those are drawn and kept.
// Ported: $SRC packages/ui-dom/src/components/thumbnail-list.tsx (what it loads)

use std::collections::BTreeMap;
use std::sync::Arc;

use eframe::egui::{TextureHandle, Ui};
use vd_contracts::{DocId, OpenDocuments, PictureItem, PictureList, SizePt};
use vd_kernel::{CommandRequest, ReadView};
use vd_ui_kit::Intents;
use vd_ui_kit::paged_list::PageNoun;
use vd_ui_kit::thumbnails::{ThumbnailList, WantedThumbnail, render_thumbnails};
use vd_ui_kit::widgets::{Look, SlideGrid, render_slide_grid};

use super::texture_of;
use crate::{Pictures, Plan, PlanParams};

/// The pages to list.
#[derive(Clone, Copy)]
pub struct ThumbnailsAsk<'a> {
    pub doc: DocId,
    pub noun: PageNoun,
    pub sizes: &'a [SizePt],
    pub current: u32,
    /// Slides that the show leaves out, by index.
    pub hidden: &'a [bool],
}

/// The list that was asked for last, and the thumbnails on screen.
pub struct ShownThumbnails {
    /// The sidebar or the grid.
    list: PictureList,
    /// With the version of the document, whose pictures are others.
    planned: Option<(DocId, u32, Vec<PictureItem>)>,
    textures: BTreeMap<u32, Arc<TextureHandle>>,
    is_drawn: bool,
}

fn item_of(wanted: &WantedThumbnail) -> PictureItem {
    // Background work: none is as urgent as a page
    PictureItem { index: wanted.index, scale: wanted.scale, area: None, step: None, is_visible: false }
}

impl ShownThumbnails {
    #[must_use]
    pub fn new(list: PictureList) -> Self {
        // Nothing was asked for
        Self { list, planned: None, textures: BTreeMap::new(), is_drawn: false }
    }

    /// The textures that are there by now. The one of before stays until its successor is drawn.
    fn load(&mut self, ui: &Ui, view: &ReadView, doc: DocId) {
        let found = view.slice::<OpenDocuments>().and_then(|documents| documents.get(doc));
        let (Some(document), Some(pictures)) = (found, view.slice::<Pictures>()) else { return };
        // Another document has other pages
        let planned = self.planned.as_ref().filter(|(of, _, _)| *of == doc).map_or(&[][..], |(_, _, items)| items);
        self.textures.retain(|index, _| planned.iter().any(|item| item.index == *index));
        // The engine answers in any order, so each one is asked for
        for item in planned {
            let texture = pictures.get(document, item).and_then(|picture| texture_of(ui.ctx(), picture));
            self.textures.extend(texture.map(|texture| (item.index, texture)));
        }
    }

    /// Asks for the pictures of this frame, once for each change.
    fn plan(&mut self, view: &ReadView, doc: DocId, items: Vec<PictureItem>, out: &mut Intents) {
        let found = view.slice::<OpenDocuments>().and_then(|documents| documents.get(doc));
        // Closed since this frame began
        let Some(document) = found else { return };
        let now = Some((doc, document.revision, items));
        // Asked again in every frame, the window would never sleep
        if self.planned != now {
            self.planned = now;
            let items = self.planned.iter().flat_map(|(_, _, items)| items).copied().collect();
            out.push(CommandRequest::of::<Plan>(PlanParams { doc, list: self.list, items }));
        }
    }

    /// Draws the list. Answers the page that was chosen.
    pub fn render_sidebar_thumbnails(
        &mut self,
        ui: &mut Ui,
        look: Look,
        view: &ReadView,
        ask: &ThumbnailsAsk<'_>,
        out: &mut Intents,
    ) -> Option<u32> {
        self.is_drawn = true;
        self.load(ui, view, ask.doc);
        // The id keeps the scroll places of two documents apart
        let document = ask.doc.0.to_string();
        let ThumbnailsAsk { noun, sizes, current, hidden, .. } = *ask;
        let list = ThumbnailList { document: &document, noun, sizes, current, hidden };
        let shown = render_thumbnails(ui, look, &list, &|index| self.textures.get(&index).map(|texture| &**texture));
        // What scrolled away is given up
        self.plan(view, ask.doc, shown.wanted.iter().map(item_of).collect(), out);
        shown.selected
    }

    /// Draws all slides at once. Answers the one that was chosen.
    pub fn render_grid(
        &mut self,
        ui: &mut Ui,
        look: Look,
        view: &ReadView,
        ask: &ThumbnailsAsk<'_>,
        out: &mut Intents,
    ) -> Option<u32> {
        self.is_drawn = true;
        self.load(ui, view, ask.doc);
        // The same pictures as in the sidebar, only larger
        let grid = SlideGrid { sizes: ask.sizes, current: ask.current, hidden: ask.hidden };
        let shown = render_slide_grid(ui, look, &grid, &|index| self.textures.get(&index).map(|texture| &**texture));
        self.plan(view, ask.doc, shown.wanted.iter().map(item_of).collect(), out);
        shown.selected
    }

    /// After a frame: a list that is closed wants nothing.
    pub fn end_frame(&mut self, out: &mut Intents) {
        if std::mem::take(&mut self.is_drawn) {
            return;
        }
        // Once, when it closes
        self.textures.clear();
        // An empty list was never drawn, so there is nothing to give up
        let planned = self.planned.take().filter(|(_, _, items)| !items.is_empty());
        let list = self.list;
        let nothing = |doc| CommandRequest::of::<Plan>(PlanParams { doc, list, items: Vec::new() });
        out.extend(planned.map(|(doc, _, _)| nothing(doc)));
    }
}
