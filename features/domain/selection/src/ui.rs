//! Selecting text with the pointer: from where it went down to where it is, also over several pages.
// Ported: $SRC packages/ui-dom/src/viewers/text-layer.tsx, paged-viewer.tsx (`onCopy`); there the browser selects

use eframe::egui::{PointerButton, Pos2, Rect, Response, Ui};
use vd_contracts::{DocId, PointPt, RectPt};
use vd_kernel::{CommandRequest, ReadView};
use vd_ui_kit::Intents;

use crate::{Clear, Place, Selected, Text, TextParams};

/// The highlight on one page.
#[must_use]
pub fn selection_on(view: &ReadView, doc: DocId, page: u32) -> Vec<RectPt> {
    let Some(selected) = view.document::<Selected>(doc) else { return Vec::new() };
    selected.rects.iter().filter(|rect| rect.page == page).map(|rect| rect.rect).collect()
}

/// A page and its place on the screen.
#[derive(Clone, Copy, Debug)]
pub struct PagePlace {
    pub page: u32,
    pub rect: Rect,
    pub css_per_pt: f64,
}

impl PagePlace {
    fn place(&self, at: Pos2) -> Place {
        // Outside the page as well: the nearest character counts
        let from_corner = at - self.rect.min;
        let pt = |css: f32| f64::from(css) / self.css_per_pt;
        Place::Point { page: self.page, point: PointPt { x: pt(from_corner.x), y: pt(from_corner.y) } }
    }
}

/// The page nearest to a point: between two pages, and beside them, there is one too.
fn place_at(pages: &[PagePlace], at: Pos2) -> Option<Place> {
    let distance = |page: &&PagePlace| page.rect.distance_sq_to_pos(at);
    pages.iter().min_by(|a, b| distance(a).total_cmp(&distance(b))).map(|page| page.place(at))
}

/// Follows the pointer from frame to frame.
#[derive(Debug, Default)]
pub struct TextPointer {
    /// The pages of this frame.
    pages: Vec<PagePlace>,
    /// Where a drag began in this frame.
    began: Option<Place>,
    is_clicked: bool,
    /// The button is down since a drag began, and this place was told last. Kept here, because the page on which it began
    /// may scroll away meanwhile.
    dragging: Option<Place>,
}

impl TextPointer {
    /// A page was drawn; `text` is the response of its text.
    pub fn see(&mut self, page: PagePlace, text: Option<&Response>) {
        self.pages.push(page);
        let Some(text) = text else { return };
        self.is_clicked |= text.clicked();
        // The drag is noticed some points after the button went down
        if text.drag_started_by(PointerButton::Primary) {
            self.began = text.ctx.input(|input| input.pointer.press_origin()).map(|at| page.place(at));
        }
    }

    /// All pages were drawn: asks for what the pointer selects now.
    pub fn end_frame(&mut self, ui: &Ui, view: &ReadView, doc: DocId, out: &mut Intents) {
        let pages = std::mem::take(&mut self.pages);
        // A click selects nothing, as in every text
        let is_selected = view.document::<Selected>(doc).is_some_and(|selected| selected.selection.is_some());
        if std::mem::take(&mut self.is_clicked) && is_selected {
            out.push(CommandRequest::of::<Clear>(doc));
        }
        // From the first move until the button goes up
        let (is_down, at) = ui.input(|input| (input.pointer.primary_down(), input.pointer.interact_pos()));
        let began = self.began.take();
        let before = began.or(self.dragging.filter(|_| is_down));
        self.dragging = before;
        let (Some(before), Some(at)) = (before, at) else { return };
        let Some(focus) = place_at(&pages, at) else { return };
        // A pointer that rests asks nothing, or the window would never sleep
        if began.is_none() && focus == before {
            return;
        }
        self.dragging = Some(focus);
        out.push(CommandRequest::of::<Text>(TextParams { doc, anchor: began, focus }));
    }
}
