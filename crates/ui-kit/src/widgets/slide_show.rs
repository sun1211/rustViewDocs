//! The parts of the slide show (port of `$SRC` `components/slideshow-parts.tsx`): the control bar over the stage and the
//! grid of all slides.

use eframe::egui::accesskit::Role;
use eframe::egui::{Align2, CornerRadius, Margin, Rect, ScrollArea, Sense, TextureHandle, Ui, pos2, vec2};
use vd_contracts::{MediaKind, SizePt};
use vd_kernel::i18n::{Param, t};

use super::button::{IconButtonPlace, render_icon_button_on};
use super::css::{Css, px};
use super::draw::{announce, control, id_of, layout_line, note, paint_box, paint_focus_ring, paint_text};
use super::layout::{keep_size, known_size, row_in};
use super::{IconButton, Look, TestId};
use crate::icons::{IconName, paint};
use crate::paged_list::PageNoun;
use crate::painter::{Picture, fit_rect, paint_picture};
use crate::style::app::{SHOW_FADE_MS, SLIDE_SHAPE};
use crate::style::{
    VD_ICON, VD_ICONBTN, VD_SHOW, VD_SHOWBAR, VD_SHOWBAR_ICONBTN, VD_SHOWBAR_ICONBTN_HOVER, VD_SLIDEGRID,
    VD_SLIDEGRID_THUMB, VD_THUMB,
};
use crate::theme::MS_PER_S;
use crate::thumbnails::{Item, ThumbnailsShown, render_thumbnail, wanted};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlideShowEvent {
    Previous,
    Next,
    Exit,
}

/// The black stage over the whole window. Answers whether it was clicked beside everything that lies on it.
pub fn render_show_stage(ui: &Ui, look: Look, stage: Rect) -> bool {
    note(ui, stage, &TestId::from("show-root"), Role::Group, "");
    paint_box(ui.painter(), stage, &Css::new(&[&VD_SHOW]), look);
    // A place to click, not a button: keys have their own meaning in a show
    let test_id = TestId::from("slideshow");
    let response = ui.interact(stage, id_of(ui, &test_id), Sense::CLICK);
    announce(ui, &response, &test_id, Role::GenericContainer, "", true);
    response.clicked()
}

/// A frame of the show, pixel by pixel; one of another size is stretched until the right one is there.
pub fn render_show_frame(ui: &Ui, area: Rect, texture: &TextureHandle) {
    let rect = fit_rect(texture, area, ui.pixels_per_point());
    paint_picture(ui.painter(), Picture { texture, rect }, CornerRadius::ZERO);
    note(ui, area, &TestId::from("show-canvas"), Role::Image, "");
}

/// The node of a player, and what it is called.
fn media_names(kind: MediaKind) -> (&'static str, &'static str) {
    // The names of `$SRC`, where the browser had players
    match kind {
        MediaKind::Video => ("slide-video", "ui.show.play-video"),
        MediaKind::Audio => ("slide-audio", "ui.show.play-audio"),
    }
}

/// A play button over the picture of audio or video. Answers whether it was clicked, anywhere on the picture.
pub fn render_media_button(ui: &Ui, look: Look, area: Rect, kind: MediaKind) -> bool {
    let (test_id, name) = media_names(kind);
    // The whole picture is the target
    let response = control(ui, area, &TestId::from(test_id), Role::Button, &t(name, &[]), true);
    // A round button like the controls, in the middle
    let css = Css::new(&[&VD_SHOWBAR]);
    let round = Align2::CENTER_CENTER.align_size_within_rect(Css::new(&[&VD_ICONBTN]).size(), area);
    paint_box(ui.painter(), round, &css, look);
    paint(ui.painter(), round, Css::new(&[&VD_ICON]).width(), css.ink(look), IconName::Play);
    paint_focus_ring(ui, &response, &css, look);
    response.clicked()
}

/// What the controls say.
pub struct ShowBar {
    pub page: u32,
    pub total: u32,
    pub is_shown: bool,
}

/// 0 to 1 while the controls fade in or out.
fn bar_opacity(ui: &Ui, look: Look, is_shown: bool) -> f32 {
    let time = if look.reduced_motion { 0.0 } else { (f64::from(SHOW_FADE_MS) / MS_PER_S) as f32 };
    ui.ctx().animate_bool_with_time(ui.scope_id().with("show-bar-fade"), is_shown, time)
}

/// Previous, "5 / 30", next and exit at the lower edge of the stage. When it hides is the slide show's to say.
pub fn render_show_bar(ui: &mut Ui, look: Look, stage: Rect, bar: &ShowBar) -> Option<SlideShowEvent> {
    let ShowBar { page, total, is_shown } = *bar;
    let css = Css::new(&[&VD_SHOWBAR]);
    // Hidden it is still there, for screen readers and for whoever knows its place
    let opacity = bar_opacity(ui, look, is_shown);
    ui.set_opacity(opacity);
    let id = ui.scope_id().with("show-bar-width");
    let inset = css.inset();
    let size = vec2(known_size(ui, id).x, Css::new(&[&VD_ICONBTN]).height()) + inset.sum();
    // In the middle, a little above the edge
    let bottom = stage.bottom() - px(VD_SHOWBAR.bottom());
    let rect = Rect::from_min_size(pos2(stage.center().x - size.x / 2.0, bottom - size.y), size);
    paint_box(ui.painter(), rect, &css, look);
    note(ui, rect, &TestId::from("show-bar"), Role::Toolbar, &t("ui.show.controls", &[]));
    // A click between the buttons is none on the stage
    ui.interact(rect, id_of(ui, &TestId::from("show-bar-rest")), Sense::CLICK);
    // The buttons inside the pill
    let mut row = ui.new_child(row_in(rect - inset));
    row.spacing_mut().item_spacing = vec2(css.gap(), 0.0);
    let event = render_show_controls(&mut row, look, &css, page, total);
    keep_size(ui, id, vec2(row.min_rect().width(), 0.0));
    event
}

fn render_show_controls(ui: &mut Ui, look: Look, css: &Css, page: u32, total: u32) -> Option<SlideShowEvent> {
    // Light on the dark stage in both themes
    let place = IconButtonPlace {
        css: Css::new(&[&VD_ICONBTN, &VD_SHOWBAR_ICONBTN]),
        hover: Css::new(&[&VD_SHOWBAR_ICONBTN_HOVER]),
        icon: Css::new(&[&VD_ICON]).width(),
    };
    let button = |ui: &mut Ui, id: &'static str, icon, key: &str, shortcut| {
        let button = IconButton::new(id, icon, t(key, &[])).shortcut(shortcut);
        render_icon_button_on(ui, look, &button, Some(&place)).clicked()
    };
    let previous = button(ui, "show-previous", IconName::Left, "ui.show.previous", "←");
    let numbers = [("current", Param::Int(i64::from(page))), ("total", Param::Int(i64::from(total)))];
    let text = t("ui.show.count", &numbers);
    let galley = layout_line(ui, css, look, &text);
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    paint_text(ui.painter(), rect.min, galley);
    note(ui, rect, &TestId::from("show-count"), Role::Label, &text);
    // The number stands between the two steps
    let next = button(ui, "show-next", IconName::Right, "ui.show.next", "→");
    let exit = button(ui, "show-exit", IconName::Close, "ui.show.exit", "Esc");
    // One click at most is of this frame
    let events = [(previous, SlideShowEvent::Previous), (next, SlideShowEvent::Next), (exit, SlideShowEvent::Exit)];
    events.into_iter().find(|(clicked, _)| *clicked).map(|(_, event)| event)
}

/// All slides at once.
#[derive(Debug, Clone, Copy)]
pub struct SlideGrid<'a> {
    pub sizes: &'a [SizePt],
    pub current: u32,
    /// Slides that are hidden in the show, by index; may be shorter than `sizes`
    pub hidden: &'a [bool],
}

/// The columns of the grid: as many as fit at their smallest width, and each as wide as that leaves.
struct Columns {
    count: usize,
    width: f32,
}

fn columns(css: &Css, room: f32) -> Columns {
    let step = css.column_min() + css.gap();
    // One column also in a very narrow window
    let count = ((room + css.gap()) / step).floor() as usize;
    let count = count.max(1);
    Columns { count, width: ((room + css.gap()) / count as f32 - css.gap()).max(0.0) }
}

/// The slides in rows. `texture` gives the bitmap of a slide once it is there; only those in view are wanted.
pub fn render_slide_grid<'t>(
    ui: &mut Ui,
    look: Look,
    grid: &SlideGrid<'_>,
    texture: &dyn Fn(u32) -> Option<&'t TextureHandle>,
) -> ThumbnailsShown {
    let css = Css::new(&[&VD_SLIDEGRID]);
    let inset = css.inset();
    let outer = ui.available_rect_before_wrap();
    note(ui, outer, &TestId::from("slide-grid"), Role::ListBox, &t("ui.slide-grid.label", &[]));
    let columns = columns(&css, outer.width() - inset.sum().x);
    let cell = Css::new(&[&VD_THUMB, &VD_SLIDEGRID_THUMB]);
    let around = cell.inset().sum();
    // Every cell is as high as a slide of 16:9 with its number; of a higher slide the lower part is cut off, as in `$SRC`
    let picture = columns.width - around.x;
    let height = picture * SLIDE_SHAPE + around.y + cell.gap() + cell.font().line;
    // The last row may be short
    let rows = grid.sizes.len().div_ceil(columns.count);
    let area = ScrollArea::vertical().id_salt("slide-grid").auto_shrink(false).content_margin(Margin::ZERO);
    let shown = area.show(ui, |ui| {
        // A row with the gap below it
        let step = height + css.gap();
        let all = rows as f32 * step - css.gap() + inset.sum().y;
        let (whole, _) = ui.allocate_exact_size(vec2(outer.width(), all.max(0.0)), Sense::hover());
        let mut out = ThumbnailsShown::default();
        let origin = whole.min + vec2(f32::from(inset.left), f32::from(inset.top));
        let place = |at: usize| {
            let (column, row) = ((at % columns.count) as f32, (at / columns.count) as f32);
            let corner = origin + vec2(column * (columns.width + css.gap()), row * step);
            Rect::from_min_size(corner, vec2(columns.width, height))
        };
        // Out of view a slide is neither drawn nor wanted
        let seen = (0u32..).zip(grid.sizes).map(|(index, size)| (index, size, place(index as usize)));
        let seen: Vec<_> = seen.filter(|(_, _, rect)| ui.is_rect_visible(*rect)).collect();
        for (index, size, rect) in seen {
            // The same picture as in the sidebar, only larger
            let item = Item {
                index,
                size: *size,
                rect,
                width: picture,
                height: Some(picture * SLIDE_SHAPE),
                noun: PageNoun::Slide,
                current: index == grid.current,
                hidden: grid.hidden.get(index as usize).copied().unwrap_or_default(),
                node: ("slide-grid-item", Role::ListBoxOption),
            };
            // Told also while its bitmap is there, so that it is kept
            out.wanted.extend(wanted(ui, &item));
            let clicked = ui.push_id(index, |ui| render_thumbnail(ui, look, &item, texture(index))).inner;
            out.selected = out.selected.or(clicked.then_some(index));
        }
        out
    });
    shown.inner
}
