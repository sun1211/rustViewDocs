//! The pixels of a page on the screen: textures are made when they are first shown, and the last picture of a page stays,
//! stretched, until the exact one is there.
// Ported: $SRC packages/ui-dom/src/viewers/page-frame.tsx

mod thumbnails;

use std::collections::BTreeMap;
use std::sync::Arc;

use eframe::egui::{Context, TextureHandle, Ui};
use vd_contracts::{DocId, OpenDocuments, Picture, PictureItem, RectPt, TextRun};
use vd_kernel::ReadView;
use vd_ui_kit::paged_list::{MountedPage, PageLink, PageNoun, PageShown, PageTile, PageView, render_page};
use vd_ui_kit::painter::upload;
use vd_ui_kit::widgets::Look;

pub use thumbnails::{ShownThumbnails, ThumbnailsAsk};

use crate::Pictures;

/// What other features lay over the pixels of a page.
#[derive(Clone, Copy, Default)]
pub struct PageOver<'a> {
    pub selection: &'a [RectPt],
    pub hits: &'a [RectPt],
    /// The place in `hits` of the one the search stands on.
    pub current_hit: Option<usize>,
    pub links: &'a [PageLink],
    /// `None` until it was read.
    pub text: Option<&'a [TextRun]>,
}

/// The page to draw: its place, and the pictures that belong on it.
#[derive(Clone, Copy)]
pub struct PageAsk<'a> {
    pub doc: DocId,
    pub at: &'a MountedPage,
    pub noun: PageNoun,
    pub css_per_pt: f64,
    pub items: &'a [PictureItem],
    pub over: PageOver<'a>,
}

/// What there is to show of a page.
#[derive(Clone, Default)]
pub struct PagePixels {
    pub base: Option<Arc<Picture>>,
    /// Nothing can be shown, and nothing will come.
    pub failed: bool,
    pub tiles: Vec<(PictureItem, Arc<Picture>)>,
}

/// The pictures on screen now. They are held here because the budget may let an old one go before its successor is there.
#[derive(Default)]
pub struct ShownPages {
    /// With the frame that showed it last.
    kept: BTreeMap<(DocId, u32), (u64, Arc<Picture>)>,
}

impl ShownPages {
    /// The pixels of a page in this frame.
    pub fn pixels(&mut self, view: &ReadView, ask: &PageAsk<'_>, frame: u64) -> PagePixels {
        let found = view.slice::<OpenDocuments>().and_then(|documents| documents.get(ask.doc));
        let (Some(document), Some(pictures)) = (found, view.slice::<Pictures>()) else { return PagePixels::default() };
        // The whole page: the exact picture, else the one before it
        let whole = ask.items.iter().find(|item| item.area.is_none());
        let exact = whole.and_then(|item| pictures.get(document, item)).cloned();
        let key = (ask.doc, ask.at.index);
        let base = exact.or_else(|| self.kept.get(&key).map(|(_, picture)| picture.clone()));
        if let Some(picture) = &base {
            self.kept.insert(key, (frame, picture.clone()));
        }
        // Tiles only when they are there: the page below them is complete without
        let tiles = ask.items.iter().filter(|item| item.area.is_some());
        let tiles = tiles.filter_map(|item| Some((*item, pictures.get(document, item)?.clone()))).collect();
        let failed = base.is_none() && whole.is_some_and(|item| pictures.failure(document, item).is_some());
        PagePixels { base, failed, tiles }
    }

    /// Lets go of the pages that were not drawn in this frame. Called when all pages are drawn.
    pub fn end_frame(&mut self, frame: u64) {
        self.kept.retain(|_, (last, _)| *last == frame);
    }

    /// Draws one page, and answers what was done on it.
    pub fn render_shown_page(&mut self, ui: &mut Ui, look: Look, view: &ReadView, ask: &PageAsk<'_>) -> PageShown {
        let pixels = self.pixels(view, ask, ui.ctx().cumulative_frame_nr());
        let base = pixels.base.as_ref().map(|picture| texture_of(ui.ctx(), picture));
        // A picture that the graphics card does not take is a page that cannot be shown
        let failed = pixels.failed || matches!(base, Some(None));
        let base = base.flatten();
        // Tiles lie on the page, so they come after it
        let tiles: Vec<_> = pixels.tiles.iter().filter_map(|(item, at)| tile_of(ui.ctx(), item, at)).collect();
        let tiles: Vec<_> = tiles.iter().map(Tile::shown).collect();
        let page = PageView {
            noun: ask.noun,
            css_per_pt: ask.css_per_pt,
            base: base.as_deref(),
            failed,
            tiles: &tiles,
            selection: ask.over.selection,
            // What the other features gave
            hits: ask.over.hits,
            current_hit: ask.over.current_hit,
            links: ask.over.links,
            text: ask.over.text,
        };
        render_page(ui, look, ask.at, &page)
    }
}

/// The texture of a picture. The first call takes the pixels to the graphics card, and the app keeps none (RS1).
fn texture_of(ctx: &Context, picture: &Picture) -> Option<Arc<TextureHandle>> {
    picture.show(|bitmap| upload(ctx, "page", &bitmap))
}

/// A tile that is on the graphics card.
struct Tile {
    texture: Arc<TextureHandle>,
    x_pt: f64,
    y_pt: f64,
    scale: f64,
}

impl Tile {
    fn shown(&self) -> PageTile<'_> {
        PageTile { texture: &self.texture, x_pt: self.x_pt, y_pt: self.y_pt, scale: self.scale }
    }
}

fn tile_of(ctx: &Context, item: &PictureItem, picture: &Picture) -> Option<Tile> {
    // An item without an area is the page itself
    let area = item.area?;
    Some(Tile { texture: texture_of(ctx, picture)?, x_pt: area.x, y_pt: area.y, scale: item.scale })
}
