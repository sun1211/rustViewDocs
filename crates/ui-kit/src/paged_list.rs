//! The scrolling list of pages (port of `$SRC` `viewers/{paged-viewer,page-frame}.tsx`). Only the pages near the viewport
//! are drawn. The list loads nothing: it tells which pages are mounted and where the viewport is, and the `render`
//! feature loads, cancels and hands the textures in.

use eframe::egui::accesskit::Role;
use eframe::egui::scroll_area::State as AreaState;
use eframe::egui::style::ScrollAnimation;
use eframe::egui::{
    Align, Color32, CornerRadius, CursorIcon, EventFilter, Id, Key, Margin, Modifiers, Pos2, Rect, Response,
    ScrollArea, Sense, TextureHandle, Ui, Vec2, vec2,
};
use vd_contracts::{RectCss, RectPt, SizePt, TextRun};
use vd_kernel::i18n::{Param, t};
use vd_paged_view::layout::PagedLayout;
use vd_viewer_model::viewport::{
    ViewportState, anchored_scroll_top, compute_viewport_state, mounted_pages, scroll_target_for,
};

use crate::painter::{Picture, exact_rect, fit_rect, multiply_tint, paint_picture, paint_tinted, snap_to_pixel};
use crate::style::app::{
    ARROW_SCROLL, GLIDE_END, NO_ZOOM, SAME_WIDTH, SCROLL_BAR, SCROLL_BAR_EDGE, SCROLL_BAR_HOVER, SCROLL_BAR_OPACITY,
    SCROLL_BAR_PRESSED, SCROLL_BAR_REST, SCROLL_GUTTER, SCROLL_TRACK_OPACITY, THIRDS, TILE_MARGIN, TILE_SCROLL_STEP,
    VD_OVERLAY_CUR, VD_OVERLAY_HIT, VD_PAGEBOX, VD_PAGEBOX_FAILED, VD_PAGEBOX_PENDING, VD_TEXT_SELECTION,
};
use crate::widgets::css::Css;
use crate::widgets::draw::{
    announce, control, describe, id_of, layout_line, note, paint_box, paint_focus_ring, paint_text, snap,
};
use crate::widgets::{Look, TestId};

/// A wish to scroll to a page, or to a point inside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollRequest {
    pub page: u32,
    /// Tells two requests for the same page apart; each one scrolls once.
    pub nonce: u64,
    /// CSS px below the top of the page, for a search hit.
    pub offset_css: Option<f64>,
    pub smooth: bool,
}

impl ScrollRequest {
    /// To a place in the content, in CSS px from its top, in a list whose [`room_without_bars`] is this high. `None` when no page is placed.
    pub fn to_top(layout: &PagedLayout, top_css: f64, height_css: f64, nonce: u64, smooth: bool) -> Option<Self> {
        let page = layout.pages.first()?;
        // A request inside a page puts its point a third below the upper edge, so that much is added here
        Some(Self { page: page.index, nonce, offset_css: Some(top_css - page.rect.y + height_css / THIRDS), smooth })
    }
}

/// The pages of one document at one zoom.
#[derive(Debug, Clone, Copy)]
pub struct PagedList<'a> {
    /// The document; each one keeps its own scroll place.
    pub document: &'a str,
    pub layout: &'a PagedLayout,
    pub request: Option<ScrollRequest>,
    /// The arrow keys scroll. For slides they are left for the window, which goes to another slide.
    pub arrows_scroll: bool,
}

/// A page near the viewport and its place on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MountedPage {
    pub index: u32,
    pub rect: Rect,
    /// In the viewport, not only near it.
    pub visible: bool,
}

/// What the list shows in this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct PagedViewport {
    /// The pages in view and the one being read.
    pub state: ViewportState,
    /// The drawn pages. A page that is not here any more needs no bitmap.
    pub mounted: Vec<u32>,
    /// The part of the content in view, in CSS px. Its size is what a fit zoom is reckoned from.
    pub view: RectCss,
    /// Ctrl+wheel or a pinch: multiply the zoom by this.
    pub zoom_by: Option<f64>,
}

/// What a list remembers between frames.
#[derive(Clone, Copy, Default)]
struct Memory {
    height_css: f64,
    top_css: f64,
    answered: Option<u64>,
    /// Where it glides to, and the scroll area that does so.
    glide: Option<(f64, Id)>,
}

/// Ends the glide that is on its way before another scroll starts; answers where to start from. `egui` would go on with
/// it after a jump, back to where it led.
fn end_glide(ui: &Ui, memory: &Memory, jump: Option<f64>, smooth: Option<f64>) -> Option<Vec2> {
    let (_, area) = memory.glide.filter(|_| jump.is_some() || smooth.is_some())?;
    let state = AreaState::load(ui.ctx(), area)?;
    // Only the place is kept: a glide cannot be taken out of it
    AreaState::default().store(ui.ctx(), area);
    let place = state.clamped_offset();
    Some(vec2(place.x, jump.map_or(place.y, |top| top as f32)))
}

/// The place to scroll to before this frame is drawn, and the place to move to smoothly.
fn next_scroll(list: &PagedList<'_>, memory: &Memory, height: f64, look: Look) -> (Option<f64>, Option<f64>) {
    let request = list.request.filter(|request| memory.answered != Some(request.nonce));
    // A page that is not placed cannot be scrolled to
    let target = request
        .and_then(|request| Some((scroll_target_for(list.layout, request.page, height, request.offset_css)?, request)));
    let smooth = target.filter(|(_, request)| request.smooth && !look.reduced_motion).map(|(top, _)| top);
    let jump = target.map(|(top, _)| top).filter(|_| smooth.is_none());
    // The same part of the document stays in view when the content gets another height
    let is_known = memory.height_css > 0.0;
    let changed = is_known && memory.height_css.total_cmp(&list.layout.height_css).is_ne();
    let anchored = changed.then(|| anchored_scroll_top(memory.top_css, memory.height_css, list.layout.height_css));
    // Not past the end: `egui` would show the empty space for one frame
    let last = (list.layout.height_css - height).max(0.0);
    (jump.or(anchored).map(|top| top.min(last)), smooth.map(|top| top.min(last)))
}

/// The scroll area of a list, moved to `jump` before it is drawn, or to `restart` when a glide was ended.
fn scroll_area(id: Id, jump: Option<f64>, restart: Option<Vec2>) -> ScrollArea {
    let area = ScrollArea::both().id_salt(id).auto_shrink(false).content_margin(Margin::ZERO);
    // Without a jump it stays where the user left it
    match (restart, jump) {
        (Some(place), _) => area.scroll_offset(place),
        (None, Some(top)) => area.vertical_scroll_offset(top as f32),
        (None, None) => area,
    }
}

/// Scroll bars that always show, for a list that keeps [`SCROLL_GUTTER`] free for them. `egui` itself reserves no room: it
/// would do so over several frames, and a page that fits the width would change its size in each of them.
pub(crate) fn show_bars_in_gutter(ui: &mut Ui) {
    let scroll = &mut ui.spacing_mut().scroll;
    (scroll.floating, scroll.foreground_color) = (true, false);
    // The same width at rest and under the pointer
    (scroll.bar_width, scroll.floating_width, scroll.bar_outer_margin) = (SCROLL_BAR, SCROLL_BAR, SCROLL_BAR_EDGE);
    scroll.dormant_handle_opacity = SCROLL_BAR_OPACITY;
    scroll.active_handle_opacity = SCROLL_BAR_OPACITY;
    scroll.interact_handle_opacity = SCROLL_BAR_OPACITY;
    // No track
    scroll.dormant_background_opacity = SCROLL_TRACK_OPACITY;
    scroll.active_background_opacity = SCROLL_TRACK_OPACITY;
    scroll.interact_background_opacity = SCROLL_TRACK_OPACITY;
    // `egui` paints the bar like one of its buttons
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.bg_fill = SCROLL_BAR_REST;
    widgets.hovered.bg_fill = SCROLL_BAR_HOVER;
    widgets.active.bg_fill = SCROLL_BAR_PRESSED;
}

/// The room for the pages in a list of size `outer`, without the scroll bars. The one below is only there for pages that
/// are wider than the room.
pub fn room_without_bars(outer: Vec2, layout: &PagedLayout) -> Vec2 {
    let width = outer.x - SCROLL_GUTTER;
    let is_wide = layout.width_css as f32 > width + SAME_WIDTH;
    vec2(width, outer.y - if is_wide { SCROLL_GUTTER } else { 0.0 }).max(Vec2::ZERO)
}

/// Starts to move the scroll area around `ui` so that `top` comes to its upper edge.
fn move_smoothly(ui: &Ui, view: Rect, top: Option<f64>) {
    let Some(top) = top else { return };
    // The content starts at the corner of `ui`; sideways nothing moves
    let line = Rect::from_min_size(ui.max_rect().min + vec2(view.min.x, top as f32), Vec2::ZERO);
    ui.scroll_to_rect_animation(line, Some(Align::Min), ScrollAnimation::default());
}

/// How far the arrow keys move the pages in this frame. They do so while the list has the focus, which a click on it
/// gives, as in a browser.
fn arrow_scroll(ui: &Ui, viewport: &Response, is_on: bool) -> Vec2 {
    if ui.input(|input| input.pointer.any_pressed()) && ui.rect_contains_pointer(viewport.rect) {
        viewport.request_focus();
    }
    if !viewport.has_focus() {
        return Vec2::ZERO;
    }
    // Else `egui` would move the focus to another widget
    let filter = EventFilter { vertical_arrows: true, horizontal_arrows: true, ..EventFilter::default() };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(viewport.id, filter));
    if !is_on {
        return Vec2::ZERO;
    }
    // A key that is held down counts each time it repeats
    let presses = |key: Key| ui.input_mut(|input| input.count_and_consume_key(Modifiers::NONE, key)) as f32;
    let right = presses(Key::ArrowRight) - presses(Key::ArrowLeft);
    vec2(right, presses(Key::ArrowDown) - presses(Key::ArrowUp)) * ARROW_SCROLL
}

/// The scrolling list over all the room there is. `page` draws one mounted page.
pub fn render_paged_list(
    ui: &mut Ui,
    look: Look,
    list: &PagedList<'_>,
    page: &mut dyn FnMut(&mut Ui, &MountedPage),
) -> PagedViewport {
    let outer = ui.available_rect_before_wrap();
    let test_id = TestId::from("paged-viewport");
    let id = id_of(ui, &test_id).with(list.document);
    let memory: Memory = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    let room = room_without_bars(outer.size(), list.layout);
    let (jump, smooth) = next_scroll(list, &memory, f64::from(room.y), look);
    // It can have the focus, but the pages lie above it and get the clicks
    let viewport = ui.interact(outer, id, Sense::focusable_noninteractive());
    announce(ui, &viewport, &test_id, Role::ScrollView, "", true);
    let by_keys = arrow_scroll(ui, &viewport, list.arrows_scroll);
    // The scroll area takes this spacing off the place that it moves to
    let spacing = std::mem::take(&mut ui.spacing_mut().item_spacing);
    // Workaround: `egui` knows only the height of the frame before. In a document that has grown it would take the new place
    // for one past the end, and the pages would glide back for seconds
    let style = ui.style().clone();
    show_bars_in_gutter(ui);
    ui.spacing_mut().scroll.kinetic.rubber_band &= jump.is_none();
    let restart = end_glide(ui, &memory, jump, smooth);
    let shown = scroll_area(id, jump, restart).show_viewport(ui, |ui, view| {
        // Nothing in here is laid out: the content only has its size, and each page its place
        let bars = outer.size() - room;
        ui.set_min_size(vec2(list.layout.width_css as f32, list.layout.height_css as f32) + bars);
        move_smoothly(ui, view, smooth);
        ui.scroll_with_delta_animation(-by_keys, ScrollAnimation::none());
        render_pages(ui, list.layout, outer.min, view, page)
    });
    ui.set_style(style);
    ui.spacing_mut().item_spacing = spacing;
    // How far it goes sideways, for a screen reader and for the tests
    describe(ui, viewport.id, |node| {
        node.set_scroll_x(f64::from(shown.state.clamped_offset().x));
        node.set_scroll_x_max(f64::from((shown.content_size.x - shown.inner_rect.width()).max(0.0)));
    });
    let (state, mounted, view) = shown.inner;
    // What the pages are fitted to
    let view = RectCss { w: f64::from(room.x), h: f64::from(room.y), ..view };
    let answered = list.request.map(|request| request.nonce).or(memory.answered);
    let top_css = f64::from(shown.state.clamped_offset().y);
    // Over with a jump, or when it was there in the frame before: `egui` goes on for one more frame
    let running = memory.glide.filter(|(to, _)| jump.is_none() && (to - memory.top_css).abs() > GLIDE_END);
    let glide = smooth.map(|to| (to, shown.id)).or(running);
    let memory = Memory { height_css: list.layout.height_css, top_css, answered, glide };
    ui.data_mut(|data| data.insert_temp(id, memory));
    PagedViewport { state, mounted, view, zoom_by: zoom_gesture(ui, outer) }
}

/// Draws the pages near the viewport.
fn render_pages(
    ui: &mut Ui,
    layout: &PagedLayout,
    corner: Pos2,
    view: Rect,
    page: &mut dyn FnMut(&mut Ui, &MountedPage),
) -> (ViewportState, Vec<u32>, RectCss) {
    let (left, top) = (f64::from(view.min.x), f64::from(view.min.y));
    let state = compute_viewport_state(layout, top, f64::from(view.height()));
    let mounted = mounted_pages(layout, state.visible);
    let placed = layout.pages.iter().filter(|placed| mounted.binary_search(&placed.index).is_ok());
    for placed in placed {
        // Reckoned from the viewport in f64: far down a long document an f32 no longer holds single pixels
        let offset = vec2((placed.rect.x - left) as f32, (placed.rect.y - top) as f32);
        let min = snap_to_pixel(corner + offset, ui.pixels_per_point());
        let rect = Rect::from_min_size(min, vec2(placed.rect.w as f32, placed.rect.h as f32));
        let visible = state.visible.is_some_and(|range| (range.first..=range.last).contains(&placed.index));
        let mounted = MountedPage { index: placed.index, rect, visible };
        // The parts of a page have the same test ids on every page
        ui.push_id(placed.index, |ui| page(ui, &mounted));
    }
    let view = RectCss { x: left, y: top, w: f64::from(view.width()), h: f64::from(view.height()) };
    (state, mounted, view)
}

/// The factor of a zoom gesture over the list.
fn zoom_gesture(ui: &Ui, area: Rect) -> Option<f64> {
    // `egui` makes a factor of Ctrl+wheel and of a pinch, and does not scroll by them
    let factor = f64::from(ui.input(|input| input.zoom_delta()));
    (ui.rect_contains_pointer(area) && factor.total_cmp(&NO_ZOOM).is_ne()).then_some(factor)
}

/// The part of a page that needs tiles at a very high zoom, in points: what is in view and a margin around it. `view` is
/// that of [`PagedViewport`], `css_per_pt` the zoom. `None` when the page is out of view.
pub fn tiled_part(page: RectCss, size: SizePt, view: RectCss, css_per_pt: f64) -> Option<RectPt> {
    // In coarse steps, so that most scrolling asks for the same tiles
    let step = |at: f64| (at / TILE_SCROLL_STEP).floor() * TILE_SCROLL_STEP;
    let (left, top) = (step(view.x) - page.x, step(view.y) - page.y);
    // From the content to the page, clipped to the page
    let x0 = ((left - TILE_MARGIN) / css_per_pt).max(0.0);
    let x1 = ((left + view.w + TILE_MARGIN) / css_per_pt).min(size.w);
    let y0 = ((top - TILE_MARGIN) / css_per_pt).max(0.0);
    let y1 = ((top + view.h + TILE_MARGIN) / css_per_pt).min(size.h);
    // Nothing is left when the page has been scrolled away
    (x1 > x0 && y1 > y0).then_some(RectPt { x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
}

/// What a page is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageNoun {
    Page,
    Slide,
}

impl PageNoun {
    /// "Page 3" for the page at index 2.
    pub fn name(self, index: u32) -> String {
        // Counted from one
        let number = Param::Int(i64::from(index) + 1);
        match self {
            Self::Page => t("ui.thumb.page", &[("n", number)]),
            Self::Slide => t("ui.thumb.slide", &[("n", number)]),
        }
    }

    /// "Loading page 3…"
    fn loading(self, index: u32) -> String {
        // Counted from one
        let number = Param::Int(i64::from(index) + 1);
        match self {
            Self::Page => t("ui.loading.page", &[("n", number)]),
            Self::Slide => t("ui.loading.slide", &[("n", number)]),
        }
    }
}

/// A sharp piece of a page at a very high zoom.
#[derive(Clone, Copy)]
pub struct PageTile<'a> {
    pub texture: &'a TextureHandle,
    /// Its corner on the page, in points.
    pub x_pt: f64,
    pub y_pt: f64,
    /// The scale it was rendered at, in device pixels per point.
    pub scale: f64,
}

/// A link on a page: its place in points, and the name that is read out.
#[derive(Debug, Clone, PartialEq)]
pub struct PageLink {
    pub rect: RectPt,
    pub name: String,
}

/// The pixels of a page and what lies over them.
#[derive(Clone, Copy)]
pub struct PageView<'a> {
    pub noun: PageNoun,
    /// CSS px per point at the present zoom.
    pub css_per_pt: f64,
    /// None until the bitmap is there; one of another scale is stretched.
    pub base: Option<&'a TextureHandle>,
    pub failed: bool,
    pub tiles: &'a [PageTile<'a>],
    pub selection: &'a [RectPt],
    pub hits: &'a [RectPt],
    /// The index in `hits` of the hit that the search stands on.
    pub current_hit: Option<usize>,
    pub links: &'a [PageLink],
    /// The text of the page, for screen readers and the pointer. `None` until it was read.
    pub text: Option<&'a [TextRun]>,
}

/// What the user did on a page.
#[derive(Debug, Default)]
pub struct PageShown {
    /// The index of the link that was activated.
    pub link: Option<usize>,
    /// Clicks and drags on the text, which select it; a page without text has none.
    pub text: Option<Response>,
}

/// One page: its box, pixels, text, selection, search marks and links.
pub fn render_page(ui: &mut Ui, look: Look, at: &MountedPage, view: &PageView<'_>) -> PageShown {
    note(ui, at.rect, &TestId::from("page-frame"), Role::Group, &view.noun.name(at.index));
    paint_box(ui.painter(), at.rect, &Css::new(&[&VD_PAGEBOX]), look);
    if view.base.is_none() {
        render_page_label(ui, look, at, view);
    }
    // Nothing on the page is drawn beyond its edge
    let outside = ui.clip_rect();
    ui.set_clip_rect(outside.intersect(at.rect));
    let pictures = page_pictures(ui, at, view);
    pictures.iter().for_each(|picture| paint_picture(ui.painter(), *picture, CornerRadius::ZERO));
    let text = view.text.map(|runs| render_text_layer(ui, at, runs, view.css_per_pt));
    render_marks(ui, look, at, view, &pictures);
    // The links last, so that nothing takes their clicks
    let link = render_links(ui, look, at, view);
    ui.set_clip_rect(outside);
    PageShown { link, text }
}

/// The text of a page. Its pixels are in the picture, so it is not drawn: the pointer selects it and a screen reader
/// reads it, line by line.
fn render_text_layer(ui: &mut Ui, at: &MountedPage, runs: &[TextRun], css_per_pt: f64) -> Response {
    // Over the whole page: a drag may begin beside the text
    let test_id = TestId::from("text-layer");
    let layer = ui.interact(at.rect, id_of(ui, &test_id), text_sense(ui));
    announce(ui, &layer, &test_id, Role::Group, "", true);
    // Hundreds of nodes for each page, so only while somebody reads them
    if ui.ctx().has_accesskit_node(layer.id) {
        render_runs_for_reader(ui, at, runs, css_per_pt);
    }
    layer.on_hover_cursor(CursorIcon::Text)
}

/// A finger scrolls, as in a browser. No focus: Tab goes from link to link.
fn text_sense(ui: &Ui) -> Sense {
    let is_touch = ui.input(|input| input.any_touches());
    if is_touch { Sense::CLICK } else { Sense::CLICK | Sense::DRAG }
}

fn render_runs_for_reader(ui: &mut Ui, at: &MountedPage, runs: &[TextRun], css_per_pt: f64) {
    ui.push_id("runs", |ui| {
        // In the order of the document
        for (index, run) in runs.iter().enumerate() {
            note_run(ui, on_screen(ui, at, run.rect, css_per_pt), index, &run.text);
        }
    });
}

fn note_run(ui: &Ui, place: Rect, index: usize, text: &str) {
    let response = ui.interact(place, ui.scope_id().with(index), Sense::hover());
    announce(ui, &response, &TestId::from("text-run"), Role::Label, text, true);
}

/// "Loading page 3…" in the middle of an empty page, in the danger colour when it could not be drawn.
fn render_page_label(ui: &Ui, look: Look, at: &MountedPage, view: &PageView<'_>) {
    // The danger colour comes with a heavier font
    let css = Css::new(&[&VD_PAGEBOX_PENDING]).when(view.failed, &VD_PAGEBOX_FAILED);
    let galley = layout_line(ui, &css, look, &view.noun.loading(at.index));
    // The page may be smaller than its label
    paint_text(
        &ui.painter().with_clip_rect(ui.clip_rect().intersect(at.rect)),
        centered(at.rect, galley.size()),
        galley,
    );
}

/// The corner of something of `size` in the middle of `rect`.
fn centered(rect: Rect, size: Vec2) -> Pos2 {
    rect.center() - size / 2.0
}

/// The textures of a page from back to front: the whole page, then its tiles.
fn page_pictures<'a>(ui: &Ui, at: &MountedPage, view: &PageView<'a>) -> Vec<Picture<'a>> {
    let scale = ui.pixels_per_point();
    let base = view.base.map(|texture| {
        // The node tells that the pixels are there
        note(ui, at.rect, &TestId::from("page-canvas"), Role::Image, "");
        Picture { texture, rect: fit_rect(texture, at.rect, scale) }
    });
    let tiles = view.tiles.iter().enumerate().map(|(index, tile)| {
        // Tiles are whole device pixels apart, counted from the corner of the page
        let device = |pt: f64| (pt * tile.scale).round() as f32 / scale;
        let rect = exact_rect(tile.texture, at.rect.min + vec2(device(tile.x_pt), device(tile.y_pt)), scale);
        note_nth(ui, rect, "page-tile", index);
        Picture { texture: tile.texture, rect }
    });
    base.into_iter().chain(tiles).collect()
}

/// A node for one of several equal parts, so a test can find it.
fn note_nth(ui: &Ui, rect: Rect, test_id: &'static str, index: usize) {
    let response = ui.interact(rect, ui.scope_id().with((test_id, index)), Sense::hover());
    announce(ui, &response, &TestId::from(test_id), Role::GenericContainer, "", true);
}

/// A rectangle of the page on the screen, on whole device pixels.
fn on_screen(ui: &Ui, at: &MountedPage, rect: RectPt, css_per_pt: f64) -> Rect {
    let css = |pt: f64| (pt * css_per_pt) as f32;
    let place = Rect::from_min_size(at.rect.min + vec2(css(rect.x), css(rect.y)), vec2(css(rect.w), css(rect.h)));
    snap(place, ui.pixels_per_point())
}

/// The pixels under a mark once more, multiplied with its colour; the empty page while there are none.
fn paint_mark(ui: &Ui, place: Rect, radius: CornerRadius, tint: Color32, pictures: &[Picture<'_>]) {
    // Paint over the pixels would show in the round corners, so it is one or the other
    if pictures.is_empty() {
        ui.painter().rect_filled(place, radius, tint);
    }
    pictures.iter().for_each(|picture| paint_tinted(ui.painter(), *picture, place, radius, tint));
}

fn hit_test_id(is_current: bool) -> &'static str {
    if is_current { "search-hit-current" } else { "search-hit" }
}

/// Selected text and search hits.
fn render_marks(ui: &Ui, look: Look, at: &MountedPage, view: &PageView<'_>, pictures: &[Picture<'_>]) {
    let selection = Css::new(&[&VD_TEXT_SELECTION]).fill(look);
    // The selection is a plain layer over the page
    for rect in view.selection {
        ui.painter().rect_filled(on_screen(ui, at, *rect, view.css_per_pt), CornerRadius::ZERO, selection);
    }
    for (index, rect) in view.hits.iter().enumerate() {
        // The one the search stands on is orange, the others yellow
        let is_current = view.current_hit == Some(index);
        let css = Css::new(&[&VD_OVERLAY_HIT]).when(is_current, &VD_OVERLAY_CUR);
        let place = on_screen(ui, at, *rect, view.css_per_pt);
        let (radius, tint) = (css.radius(place.height()), multiply_tint(css.fill(look), css.opacity()));
        paint_mark(ui, place, radius, tint, pictures);
        note_nth(ui, place, hit_test_id(is_current), index);
    }
}

/// The areas of the links, above everything else. Answers the one that was clicked or activated with a key.
fn render_links(ui: &mut Ui, look: Look, at: &MountedPage, view: &PageView<'_>) -> Option<usize> {
    let mut activated = None;
    for (index, link) in view.links.iter().enumerate() {
        // Links share their test id, so each one gets a scope
        let place = on_screen(ui, at, link.rect, view.css_per_pt);
        let response =
            ui.push_id(index, |ui| control(ui, place, &TestId::from("page-link"), Role::Link, &link.name, true)).inner;
        paint_focus_ring(ui, &response, &Css::default(), look);
        // Two at once are not possible; the first one would win
        activated = activated.or(response.clicked().then_some(index));
        response.on_hover_cursor(CursorIcon::PointingHand);
    }
    activated
}
