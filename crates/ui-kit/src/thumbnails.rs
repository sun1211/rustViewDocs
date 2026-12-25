//! The column of page or slide thumbnails (port of `$SRC` `components/thumbnail-list.tsx`). Only those near the viewport
//! are drawn. Each is wanted at exactly the pixels it covers on the screen, so nothing is resampled; one that is not
//! wanted any more has scrolled away, and its rendering is to be cancelled.

use eframe::egui::accesskit::{Node, Role};
use eframe::egui::{
    CornerRadius, Id, Margin, Painter, Pos2, Rect, ScrollArea, Stroke, StrokeKind, TextureHandle, Ui, Vec2, pos2, vec2,
};
use vd_contracts::SizePt;
use vd_kernel::i18n::t;
use vd_paged_view::coordinates::plan_bitmap;
use vd_viewer_model::virtual_list::{build_offsets, visible_items};

use crate::icons::{IconName, paint};
use crate::paged_list::{PageNoun, show_bars_in_gutter};
use crate::painter::{Picture, fit_rect, paint_picture};
use crate::style::app::{
    MIN_PAGE_WIDTH_PT, SCROLL_GUTTER, THUMB_GAP, THUMB_HIDDEN_ICON, THUMB_HIDDEN_INSET, THUMB_LIST_PADDING,
    THUMB_PAGE_WIDTH, THUMB_SLIDE_WIDTH, VD_THUMB_CANVAS,
};
use crate::style::{VD_THUMB, VD_THUMB_HOVER, VD_THUMB_IMG, VD_THUMB_IS_ACTIVE, VD_THUMB_IS_ACTIVE_THUMB_IMG};
use crate::theme::ColorToken;
use crate::widgets::css::{Css, color};
use crate::widgets::draw::{control, describe, id_of, layout_line, paint_box, paint_focus_ring, paint_text, snap};
use crate::widgets::{Look, TestId};

/// Thumbnails drawn beyond the viewport on each side.
const OVERSCAN: usize = 3;

/// The thumbnails of a document.
#[derive(Debug, Clone, Copy)]
pub struct ThumbnailList<'a> {
    /// The document; each one keeps its own scroll place.
    pub document: &'a str,
    pub noun: PageNoun,
    pub sizes: &'a [SizePt],
    pub current: u32,
    /// Slides that are hidden in the show, by index; may be shorter than `sizes`.
    pub hidden: &'a [bool],
}

/// A thumbnail near the viewport and the scale its bitmap is needed at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WantedThumbnail {
    pub index: u32,
    /// Device pixels per point.
    pub scale: f64,
}

/// What the list shows in this frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThumbnailsShown {
    /// From top to bottom. A request for one that is not here any more is to be cancelled.
    pub wanted: Vec<WantedThumbnail>,
    /// The page the user chose.
    pub selected: Option<u32>,
}

/// The scale at which a page is as wide as `width_css` in whole device pixels. `None` for a page without a width.
pub fn thumbnail_scale(size: SizePt, width_css: f64, pixels_per_point: f64) -> Option<f64> {
    if size.w <= 0.0 || width_css <= 0.0 {
        return None;
    }
    // Whole pixels first, then the scale that gives them
    Some(plan_bitmap(size.w, size.h, (width_css * pixels_per_point).round() / size.w).scale)
}

/// The width of a picture in the sidebar.
fn picture_width(noun: PageNoun) -> f32 {
    // Slides are wider than pages
    match noun {
        PageNoun::Page => THUMB_PAGE_WIDTH,
        PageNoun::Slide => THUMB_SLIDE_WIDTH,
    }
}

/// Width and height of the picture of a page.
fn picture_size(size: SizePt, width: f32) -> Vec2 {
    // The height keeps the shape of the page
    vec2(width, (f64::from(width) * size.h / size.w.max(MIN_PAGE_WIDTH_PT)) as f32)
}

/// What a list remembers between frames: the page it last scrolled to, and the heights at that time.
#[derive(Clone, Copy, PartialEq)]
struct Followed {
    current: u32,
    total: f64,
    height: f32,
}

/// The place to scroll to so that the current thumbnail is seen, when it is not.
fn follow(ui: &Ui, id: Id, list: &ThumbnailList<'_>, offsets: &[f64], height: f32) -> Option<f32> {
    let now = Followed { current: list.current, total: offsets.last().copied().unwrap_or_default(), height };
    let before = ui.data(|data| data.get_temp::<(Followed, f32)>(id));
    let scrolled = before.map_or(0.0, |(_, scrolled)| scrolled);
    // Only after a change, or the user could not scroll away from it
    if before.is_some_and(|(before, _)| before == now) {
        return None;
    }
    let at = usize::try_from(list.current).ok()?;
    let (top, next) = (*offsets.get(at)? as f32, *offsets.get(at.checked_add(1)?)? as f32);
    let bottom = next - THUMB_GAP;
    // Above the viewport, below it, or in view already
    match (top < scrolled, bottom > scrolled + height) {
        (true, _) => Some((top - THUMB_GAP).max(0.0)),
        (false, true) => Some(bottom - height + THUMB_GAP),
        (false, false) => None,
    }
}

/// The scroll area of a list, moved to `jump` before it is drawn.
fn scroll_area(id: Id, jump: Option<f32>) -> ScrollArea {
    let area = ScrollArea::vertical().id_salt(id).auto_shrink(false).content_margin(Margin::ZERO);
    // Without a jump it stays where the user left it
    match jump {
        Some(top) => area.vertical_scroll_offset(top),
        None => area,
    }
}

/// The room for the scroll bar of a list: none while everything is in view.
pub(crate) fn gutter_of(content: f32, view: f32) -> f32 {
    if content > view { SCROLL_GUTTER } else { 0.0 }
}

/// The scrolling column over all the room there is. `texture` gives the bitmap of a page once it is there.
pub fn render_thumbnails<'t>(
    ui: &mut Ui,
    look: Look,
    list: &ThumbnailList<'_>,
    texture: &dyn Fn(u32) -> Option<&'t TextureHandle>,
) -> ThumbnailsShown {
    let id = id_of(ui, &TestId::from("thumbnail-list")).with(list.document);
    let outer = ui.available_rect_before_wrap();
    // Each is as high as its picture with the number and the space around both
    let css = Css::new(&[&VD_THUMB]);
    let chrome = css.inset().sum().y + css.gap() + css.font().line;
    let heights: Vec<f64> =
        list.sizes.iter().map(|size| f64::from(picture_size(*size, picture_width(list.noun)).y + chrome)).collect();
    let offsets = build_offsets(&heights, f64::from(THUMB_GAP));
    let jump = follow(ui, id, list, &offsets, outer.height());
    let total = offsets.last().copied().unwrap_or_default() as f32;
    // The thumbnails move aside for the scroll bar when there is one
    let gutter = gutter_of(total + THUMB_LIST_PADDING * 2.0, outer.height());
    let style = ui.style().clone();
    show_bars_in_gutter(ui);
    let shown = scroll_area(id, jump).show_viewport(ui, |ui, view| {
        ui.set_min_size(vec2(ui.available_width(), total + THUMB_LIST_PADDING * 2.0));
        let range = visible_items(&offsets, f64::from(view.min.y), f64::from(view.height()), OVERSCAN);
        let whole = Rect::from_x_y_ranges(ui.max_rect().x_range(), outer.y_range());
        let column = whole.with_max_x(whole.right() - gutter).shrink2(vec2(THUMB_LIST_PADDING, 0.0));
        let mut out = ThumbnailsShown::default();
        // An empty list has the range 0..=-1, and nothing is drawn
        for index in range.first..=range.last {
            let Some(item) = item_at(list, index, &offsets, column, view.min.y - THUMB_LIST_PADDING) else { continue };
            // Told also while its bitmap is there, so that it is kept
            out.wanted.extend(wanted(ui, &item));
            let clicked = ui.push_id(item.index, |ui| render_thumbnail(ui, look, &item, texture(item.index))).inner;
            out.selected = out.selected.or(clicked.then_some(item.index));
        }
        out
    });
    ui.set_style(style);
    // Where it stands now is what "in view" means when the page changes next
    let now =
        Followed { current: list.current, total: offsets.last().copied().unwrap_or_default(), height: outer.height() };
    ui.data_mut(|data| data.insert_temp(id, (now, shown.state.clamped_offset().y)));
    shown.inner
}

/// One thumbnail: its page and its place on the screen.
pub(crate) struct Item {
    pub index: u32,
    pub size: SizePt,
    pub rect: Rect,
    /// The width of the picture
    pub width: f32,
    /// Its height when that is not the height of the page: the rest of the page is cut off
    pub height: Option<f32>,
    pub noun: PageNoun,
    /// The page being read
    pub current: bool,
    /// Left out of the show
    pub hidden: bool,
    /// Test id and role
    pub node: (&'static str, Role),
}

/// The thumbnail at `index` of the list scrolled by `scrolled`.
fn item_at(list: &ThumbnailList<'_>, index: i64, offsets: &[f64], column: Rect, scrolled: f32) -> Option<Item> {
    let at = usize::try_from(index).ok()?;
    let (size, start) = (*list.sizes.get(at)?, *offsets.get(at)?);
    // The next one starts a gap further down
    let height = (*offsets.get(at.checked_add(1)?)? - start) as f32 - THUMB_GAP;
    let top = column.top() + (start - f64::from(scrolled)) as f32;
    let rect = Rect::from_min_size(pos2(column.left(), top), vec2(column.width(), height));
    // The contracts count pages in u32
    let index = u32::try_from(index).ok()?;
    Some(Item {
        index,
        size,
        rect,
        width: picture_width(list.noun),
        height: None,
        noun: list.noun,
        current: index == list.current,
        // The list may be shorter than the pages
        hidden: list.hidden.get(at).copied().unwrap_or_default(),
        node: ("thumbnail", Role::Button),
    })
}

/// The scale the bitmap of a thumbnail is needed at.
pub(crate) fn wanted(ui: &Ui, item: &Item) -> Option<WantedThumbnail> {
    let scale = thumbnail_scale(item.size, f64::from(item.width), f64::from(ui.pixels_per_point()))?;
    Some(WantedThumbnail { index: item.index, scale })
}

/// The corner of the picture: in the middle of the column, on a whole device pixel.
fn picture_corner(ui: &Ui, item: &Item, css: &Css, width: f32) -> Pos2 {
    let scale = ui.pixels_per_point();
    let left = item.rect.left() + (item.rect.width() - width) / 2.0;
    // Rounded down, as `$SRC` does: a column of an odd width would put it between two pixels
    let top = item.rect.top() + f32::from(css.inset().top);
    pos2((left * scale).floor(), (top * scale).round()) / scale
}

/// A thumbnail with its number. Answers whether it was chosen.
pub(crate) fn render_thumbnail(ui: &Ui, look: Look, item: &Item, texture: Option<&TextureHandle>) -> bool {
    let active = item.current;
    let (test_id, role) = item.node;
    let response = control(ui, item.rect, &TestId::from(test_id), role, &item.noun.name(item.index), true);
    describe(ui, response.id, |node| describe_thumbnail(node, item));
    // The tint of the current one stays under the pointer
    let css = Css::new(&[&VD_THUMB]).when(response.hovered(), &VD_THUMB_HOVER).when(active, &VD_THUMB_IS_ACTIVE);
    paint_box(ui.painter(), item.rect, &css, look);
    // In the grid the box is lower than some slides
    let whole = picture_size(item.size, item.width);
    let size = vec2(whole.x, item.height.unwrap_or(whole.y));
    let picture = snap(Rect::from_min_size(picture_corner(ui, item, &css, size.x), size), ui.pixels_per_point());
    render_picture(ui, look, picture, whole, texture);
    render_marks(ui, look, picture, active, item.hidden);
    // The number stands below, centred like the picture
    let label = layout_line(ui, &css, look, &(u64::from(item.index) + 1).to_string());
    let below = item.rect.top() + f32::from(css.inset().top) + size.y + css.gap();
    paint_text(ui.painter(), pos2(item.rect.center().x - label.size().x / 2.0, below), label);
    paint_focus_ring(ui, &response, &css, look);
    response.clicked()
}

fn describe_thumbnail(node: &mut Node, item: &Item) {
    node.set_selected(item.current);
    // What the crossed-out eye says
    if item.hidden {
        node.set_description(t("ui.sheet.hidden", &[]));
    }
}

/// The white box, and the bitmap in it once it is there.
fn render_picture(ui: &Ui, look: Look, rect: Rect, whole: Vec2, texture: Option<&TextureHandle>) {
    paint_box(ui.painter(), rect, &Css::new(&[&VD_THUMB_IMG]), look);
    let Some(texture) = texture else { return };
    let radius: CornerRadius = Css::new(&[&VD_THUMB_CANVAS]).radius(rect.height());
    // A bitmap from another display is stretched until the right one is there
    // From the upper left corner of the box
    let page = Rect::from_min_size(rect.min, whole);
    let picture = Picture { texture, rect: fit_rect(texture, page, ui.pixels_per_point()) };
    let painter = painter_for(ui, rect, whole);
    paint_picture(&painter, picture, radius);
}

/// As in `$SRC`, what does not fit into the box is not seen.
fn painter_for(ui: &Ui, rect: Rect, whole: Vec2) -> Painter {
    let is_cut = whole.y > rect.height();
    // Only then, so that the shadow around the others stays whole
    if is_cut { ui.painter_at(rect) } else { ui.painter().clone() }
}

/// What the design adds to a picture: the ring of the current page and the eye on a hidden slide.
fn render_marks(ui: &Ui, look: Look, picture: Rect, active: bool, hidden: bool) {
    // A hidden slide can be the current one as well
    if active {
        render_outline(ui, look, picture);
    }
    if hidden {
        render_eye(ui, look, picture);
    }
}

/// The ring around the picture of the current page.
fn render_outline(ui: &Ui, look: Look, picture: Rect) {
    let css = Css::new(&[&VD_THUMB_IMG, &VD_THUMB_IS_ACTIVE_THUMB_IMG]);
    let Some((line, offset)) = css.outline() else { return };
    let stroke = Stroke::new(line.width, color(Some(line.paint), look));
    // The corners grow with the distance
    let radius = css.radius(picture.height()) + CornerRadius::from(offset);
    ui.painter().rect_stroke(picture.expand(offset), radius, stroke, StrokeKind::Outside);
}

/// The crossed-out eye in the top right corner of a hidden slide.
fn render_eye(ui: &Ui, look: Look, picture: Rect) {
    let corner = picture.right_top() + vec2(-THUMB_HIDDEN_INSET - THUMB_HIDDEN_ICON, THUMB_HIDDEN_INSET);
    let place = Rect::from_min_size(corner, Vec2::splat(THUMB_HIDDEN_ICON));
    paint(ui.painter(), place, THUMB_HIDDEN_ICON, ColorToken::TextMuted.color32(look.theme), IconName::EyeOff);
}
