//! What is on screen: a pure function of the pages, the viewport and the choices of the user.

use std::sync::Arc;

use vd_contracts::{DocumentKind, PageLayoutMode, PictureItem, RectPt, SizePt};
use vd_paged_view::coordinates::{plan_bitmap, render_scale_for};
use vd_paged_view::layout::{PagedOptions, PlacedPage, VisiblePages, layout_pages};
use vd_paged_view::plan::{RenderPlanInput, plan_pages};
use vd_paged_view::tiles::{needs_tiles, plan_tiles};
use vd_paged_view::zoom::CSS_PER_PT;
use vd_viewer_model::fit::{FitMode, fit_reference_page, zoom_for_fit};
use vd_viewer_model::viewport::{
    PAGE_BUFFER, anchored_scroll_top, compute_viewport_state, mounted_pages, scroll_target_for,
};

use crate::{Glide, Scroll, View};

/// Space between pages and around them (`$SRC` tokens `PAGE_GAP`).
pub const PAGE_GAP_CSS: f64 = 16.0;
/// The longest side of a picture of a whole page. Beyond it tiles of the visible part lie on a stretched one.
pub const MAX_BASE_SIDE: u32 = 4096;
/// Tiles are asked for this far around the viewport, so a short scroll finds them ready.
const TILE_MARGIN_CSS: f64 = 128.0;

/// The part of the content that the UI shows, in CSS px.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Screen {
    pub width: f64,
    pub height: f64,
    pub left: f64,
    pub top: f64,
    pub pixel_ratio: f64,
}

/// Everything a layout is made of; the same inputs give the same layout.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Inputs {
    sizes: Arc<Vec<SizePt>>,
    zoom: f64,
    mode: PageLayoutMode,
    width: f64,
    pixel_ratio: f64,
    /// Only where one page is shown at a time.
    current: Option<u32>,
}

/// Slides are shown one at a time, the others as the preference says.
pub(crate) fn mode_of(kind: DocumentKind, preferred: PageLayoutMode) -> PageLayoutMode {
    if kind == DocumentKind::Slides { PageLayoutMode::Single } else { preferred }
}

impl View {
    /// Pages and a viewport are known, so there is something to show.
    pub(crate) fn is_ready(&self) -> bool {
        !self.sizes.is_empty() && self.own.screen.width > 0.0 && self.own.screen.height > 0.0
    }

    /// Works out zoom, layout and the pages on screen.
    pub(crate) fn look(&mut self) {
        let before = self.current;
        self.look_once();
        // The page under the middle decides the zoom of "fit page", so another one may need another zoom. Once: two
        // pages that each make the other one current would go on for ever
        if self.fit == FitMode::Page && self.current != before {
            self.look_once();
        }
    }

    fn look_once(&mut self) {
        self.refit();
        // The pages on screen. One page at a time stays the current one wherever it is scrolled
        let is_single = self.mode == PageLayoutMode::Single;
        let state = compute_viewport_state(&self.layout, self.own.screen.top, self.own.screen.height);
        self.visible = state.visible;
        if self.own.glide.is_some() && state.current == Some(self.current) {
            self.own.glide = None;
        }
        // The pages a glide passes do not count: each could have another zoom, and a new layout stops the glide
        if let Some(current) = state.current.filter(|_| !is_single && self.own.glide.is_none()) {
            self.current = current;
        }
    }

    /// Takes in what the UI shows after it has answered the scroll of this number.
    pub(crate) fn see(&mut self, screen: Screen, scroll: u64) {
        // Drawn before the last scroll was asked for: only its size counts, or the old place would undo that scroll
        if scroll != self.scroll.number {
            let Screen { left, top, .. } = self.own.screen;
            self.own.screen = Screen { left, top, ..screen };
            return;
        }
        // Whoever scrolls away from where a glide leads has stopped it
        self.own.glide = self.own.glide.and_then(|glide| {
            let distance = (glide.to - screen.top).abs();
            (distance <= glide.nearest).then_some(Glide { nearest: distance, ..glide })
        });
        self.own.screen = screen;
    }

    /// Works out the zoom for the current page and the layout for that zoom.
    pub(crate) fn refit(&mut self) {
        let Screen { width, height, pixel_ratio, .. } = self.own.screen;
        // 1. The zoom
        let gap = if self.mode == PageLayoutMode::Facing { PAGE_GAP_CSS } else { 0.0 };
        let reference = fit_reference_page(self.fit, &self.sizes, self.current.into(), self.mode);
        self.zoom = zoom_for_fit(self.fit, self.own.zoom, reference, (width, height), gap);
        // 2. The layout, unless nothing it is made of changed: scrolling through a long document comes here every frame
        let is_single = self.mode == PageLayoutMode::Single;
        let inputs = Inputs {
            sizes: self.sizes.clone(),
            zoom: self.zoom,
            mode: self.mode,
            width,
            pixel_ratio,
            current: is_single.then_some(self.current),
        };
        // Compared as a whole, the sizes by their pointer first
        if self.own.inputs.as_ref() != Some(&inputs) {
            self.lay_out(&inputs);
            self.own.inputs = Some(inputs);
        }
    }

    fn lay_out(&mut self, inputs: &Inputs) {
        let options = PagedOptions {
            zoom: inputs.zoom,
            gap_css: PAGE_GAP_CSS,
            viewport_width_css: inputs.width,
            mode: inputs.mode,
            current: inputs.current,
            // Pages take whole device pixels, so their pictures are shown pixel by pixel
            device_pixel_ratio: Some(inputs.pixel_ratio),
        };
        let layout = layout_pages(&inputs.sizes, &options);
        // The same part of the document stays in view when the content grows or shrinks
        let (old, new) = (self.layout.height_css, layout.height_css);
        if old > 0.0 && old.to_bits() != new.to_bits() {
            let glide = self.own.glide;
            self.scroll_to(anchored_scroll_top(self.own.screen.top, old, new));
            self.layout = Arc::new(layout);
            // Laid out on the way: a wide page has brought a scroll bar, or the window changed. The glide goes on from here
            if let Some(Glide { offset_pt, .. }) = glide {
                self.show_place(offset_pt, true);
            }
            return;
        }
        self.layout = Arc::new(layout);
    }

    /// Scrolls to the top of the current page, or to a point below it.
    pub(crate) fn show_place(&mut self, offset_pt: Option<f64>, is_smooth: bool) {
        // The page knows points, the scroll position the zoom
        let offset_css = offset_pt.map(|points| points * self.zoom * CSS_PER_PT);
        let target = scroll_target_for(&self.layout, self.current, self.own.screen.height, offset_css);
        // A page without a place cannot be scrolled to
        let Some(top_css) = target else { return };
        if is_smooth {
            self.glide_to(top_css, offset_pt);
        } else {
            self.scroll_to(top_css);
        }
    }

    /// Tells the UI to scroll, and goes on as if it had. A glide is over with it.
    fn scroll_to(&mut self, top_css: f64) {
        // Each number is answered once
        let number = self.scroll.number + 1;
        self.scroll = Scroll { number, top_css, is_smooth: false };
        self.own.screen.top = top_css;
        self.own.glide = None;
    }

    /// Tells the UI to glide to a place, which it then reports how far it has come to.
    fn glide_to(&mut self, top_css: f64, offset_pt: Option<f64>) {
        let number = self.scroll.number + 1;
        self.scroll = Scroll { number, top_css, is_smooth: true };
        self.own.glide = Some(Glide { to: top_css, offset_pt, nearest: f64::INFINITY });
    }

    /// Device pixels per point at the zoom of now.
    pub(crate) fn exact_scale(&self) -> f64 {
        render_scale_for(self.zoom, self.own.screen.pixel_ratio)
    }

    /// The pictures to show: pages on screen, tiles above them, then pages near the screen, nearest first.
    pub(crate) fn wanted_pictures(&self) -> Vec<PictureItem> {
        let Some(visible) = self.visible else { return Vec::new() };
        let total = u32::try_from(self.sizes.len()).unwrap_or(u32::MAX);
        let plan =
            plan_pages(&RenderPlanInput { total, visible, buffer: PAGE_BUFFER, is_cached: &|_| false, in_flight: &[] });
        // Only pages that have a place: one at a time has no neighbours
        let mounted = mounted_pages(&self.layout, self.visible);
        let (mut near, mut tiles) = (Vec::new(), Vec::new());
        let mut items = Vec::new();
        for index in plan.render.into_iter().filter(|index| mounted.contains(index)) {
            let Some(size) = self.sizes.get(index as usize).copied() else { continue };
            let is_visible = is_within(visible, index);
            // The scale that gives exactly the pixels of the box the page has on screen
            let scale = plan_bitmap(size.w, size.h, self.own.scale).scale;
            let base = scale.min(f64::from(MAX_BASE_SIDE) / size.w.max(size.h));
            let item = PictureItem { index, scale: base, area: None, step: None, is_visible };
            if is_visible {
                items.push(item)
            } else {
                near.push(item)
            }
            // A page too large for one picture is sharpened where it is looked at
            if is_visible && needs_tiles(size.w, size.h, scale, MAX_BASE_SIDE) {
                let slice = self.slice_of(index, size);
                let areas = slice.map(|slice| plan_tiles(size.w, size.h, slice, scale)).unwrap_or_default();
                tiles.extend(areas.into_iter().map(|area| PictureItem { scale, area: Some(area), ..item }));
            }
        }
        // Most urgent first
        items.append(&mut tiles);
        items.append(&mut near);
        items
    }

    /// The part of a page inside the viewport and its margin, in points.
    fn slice_of(&self, index: u32, size: SizePt) -> Option<RectPt> {
        let PlacedPage { rect, .. } = self.layout.pages.iter().find(|page| page.index == index)?;
        let Screen { width, height, left, top, .. } = self.own.screen;
        let k = self.zoom * CSS_PER_PT;
        // From CSS px of the content to points of the page, cut at its edges
        let along = |start: f64, length: f64, page_start: f64, page_length: f64| {
            let from = ((start - TILE_MARGIN_CSS - page_start) / k).max(0.0);
            let to = ((start + length + TILE_MARGIN_CSS - page_start) / k).min(page_length);
            (from, to - from)
        };
        let ((x, w), (y, h)) = (along(left, width, rect.x, size.w), along(top, height, rect.y, size.h));
        // Scrolled out sideways: nothing of it is seen
        (w > 0.0 && h > 0.0).then_some(RectPt { x, y, w, h })
    }
}

pub(crate) fn is_within(visible: VisiblePages, index: u32) -> bool {
    (visible.first..=visible.last).contains(&index)
}
