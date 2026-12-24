//! What stands in the window without a document (port of `$SRC` `components/states.tsx`): the home screen, a file that
//! cannot be opened, the engine that has stopped, and the page that is still loading.

use eframe::egui::accesskit::Role;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Align, Context, Id, LayerId, Margin, Order, Rect, Response, ScrollArea, Sense, Ui, UiBuilder, Vec2, pos2, vec2,
};
use vd_contracts::{CivilDateTime, DocumentKind, ErrorDescription, ErrorParam, RecentFile};
use vd_kernel::i18n::{Param, t};
use vd_viewer_model::format::{describe_error_params, describe_recents, format_kind_label};
use vd_viewer_model::recents::{filter_recent_files, kind_id};

use super::button::render_button_as;
use super::css::Css;
use super::draw::{
    control, describe, id_of, in_row, layout_line, layout_text, note, paint_box, paint_focus_ring, paint_text, panel,
    render_text, text_format,
};
use super::field::render_filter_field;
use super::layout::{centred_column, keep_size, known_size, row_in};
use super::{Button, Look, TestId, render_button, translate};
use crate::icons::{IconName, kind_icon, paint};
use crate::style::app::{ICON_INLINE, SKELETON_SHAPE, VD_RECENT_FILTER, VD_SKELETON, VD_STATE_DETAIL};
use crate::style::{
    VD_BTN, VD_DROP, VD_DROP_IS_OVER, VD_FORMATS, VD_FORMATS_SPAN, VD_ICON, VD_RECENT, VD_RECENT_BUTTON,
    VD_RECENT_BUTTON_HOVER, VD_RECENT_H5, VD_RECENT_ICON, VD_RECENT_SMALL, VD_SCRIM, VD_SKEL_I, VD_SKEL_I_H,
    VD_SKEL_I_S, VD_STATE, VD_STATE_ACTIONS, VD_STATE_ICON, VD_STATE_ICON_ICON, VD_STATE_ICON_IS_ERROR, VD_STATE_TEXT,
    VD_STATE_TITLE,
};

/// Recent files on the home screen.
pub const HOME_RECENT_LIMIT: usize = 5;
/// Matches shown while the user filters: the filter is there to reach those that the list of five hides.
pub const FILTERED_RECENT_LIMIT: usize = 8;

/// The home screen.
#[derive(Clone, Copy)]
pub struct EmptyState<'a> {
    /// Newest first
    pub recents: &'a [RecentFile],
    /// A file is being dragged over the window
    pub over: bool,
    /// Local time, for "Today" and "Yesterday"
    pub now: CivilDateTime,
    pub to_local: &'a dyn Fn(i64) -> CivilDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmptyStateEvent {
    /// Show the file picker
    Open,
    /// The source id of a recent file
    OpenRecent(String),
    ClearRecents,
}

/// A screen of its own: one column in the middle, which scrolls when the window is too low.
fn render_state<R>(ui: &mut Ui, node: (&'static str, Role, &str), content: impl FnOnce(&mut Ui) -> R) -> R {
    let css = Css::new(&[&VD_STATE]);
    let outer = ui.available_rect_before_wrap();
    note(ui, outer, &TestId::from(node.0), node.1, node.2);
    let area = ScrollArea::vertical().id_salt(node.0).auto_shrink(false).content_margin(Margin::ZERO);
    // The room without the scrolled place
    area.show(ui, |ui| {
        let corner = ui.cursor().min;
        let room = Rect::from_min_size(corner, outer.size()) - css.inset();
        let drawn = centred_column(ui, "state", room, css.gap(), content);
        // The space around it counts also below a column that is too high
        ui.add_space(f32::from(css.inset().bottom));
        drawn
    })
    .inner
}

/// Text in the middle, wrapped at the width of its rule.
fn render_centred(ui: &mut Ui, look: Look, css: &Css, text: &str, test_id: &'static str) {
    let width = css.max_width_in(f32::INFINITY).min(ui.available_width());
    let mut job = LayoutJob::single_section(text.to_owned(), text_format(css, look));
    job.wrap = TextWrapping { max_width: width, ..Default::default() };
    // Every row in the middle, not only the block
    job.halign = Align::Center;
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    // Centred rows reach to both sides of the point they are drawn at
    paint_text(ui.painter(), pos2(rect.center().x, rect.top()), galley);
    note(ui, rect, &TestId::from(test_id), Role::Label, text);
}

/// The icon in its tile above a headline.
fn render_state_icon(ui: &mut Ui, look: Look, icon: IconName, error: bool) {
    let css = Css::new(&[&VD_STATE_ICON]).when(error, &VD_STATE_ICON_IS_ERROR);
    let (rect, _) = ui.allocate_exact_size(css.size(), Sense::hover());
    // The tile, then the icon in its colour
    paint_box(ui.painter(), rect, &css, look);
    paint(ui.painter(), rect, Css::new(&[&VD_STATE_ICON_ICON]).width(), css.ink(look), icon);
}

/// Parts in one row that stands in the middle.
fn render_middle_row<R>(ui: &mut Ui, id: &'static str, height: f32, gap: f32, parts: impl FnOnce(&mut Ui) -> R) -> R {
    let id: Id = ui.scope_id().with(id);
    let width = known_size(ui, id).x;
    // As wide as it was; it is drawn again when that was wrong. It never widens the box around it
    let (rect, _) = ui.allocate_exact_size(vec2(width.min(ui.available_width()), height), Sense::hover());
    // A row that is too long reaches over both edges by the same, as in v1.0
    let left = rect.center().x - width / 2.0;
    let mut row = ui.new_child(row_in(rect.with_min_x(left).with_max_x(f32::INFINITY)));
    row.spacing_mut().item_spacing = vec2(gap, 0.0);
    let drawn = parts(&mut row);
    // Its width is known now
    keep_size(ui, id, vec2(row.min_rect().width(), 0.0));
    drawn
}

/// The home screen: the place to drop a file, "Open file", the formats, and the files opened last.
pub fn render_empty_state(ui: &mut Ui, look: Look, state: &EmptyState<'_>, out: &mut Vec<EmptyStateEvent>) {
    render_state(ui, ("empty-state", Role::Group, ""), |ui| {
        // The zone comes first
        if render_drop_zone(ui, look, state.over) {
            out.push(EmptyStateEvent::Open);
        }
        // Nothing stands there before the first file
        if !state.recents.is_empty() {
            render_recents(ui, look, state, out);
        }
    });
}

/// The line under the headline changes while a file is over the window.
fn drop_text(over: bool) -> String {
    if over { t("ui.empty.drop-hint", &[]) } else { t("ui.empty.text", &[]) }
}

/// The dashed box; true when "Open file" was clicked.
fn render_drop_zone(ui: &mut Ui, look: Look, over: bool) -> bool {
    let css = Css::new(&[&VD_DROP]).when(over, &VD_DROP_IS_OVER);
    let width = css.width_in(ui.available_width());
    // The dashed box with everything in it
    let shown = panel(ui, &css, look, width, |ui| {
        ui.with_layout(eframe::egui::Layout::top_down(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, css.gap());
            render_state_icon(ui, look, IconName::Upload, false);
            render_centred(ui, look, &Css::new(&[&VD_STATE_TITLE]), &t("ui.empty.title", &[]), "state-title");
            render_centred(ui, look, &Css::new(&[&VD_STATE_TEXT]), &drop_text(over), "state-text");
            // The one primary button of the screen
            let open = Button {
                test_id: TestId::from("open-file-button"),
                label: t("ui.open-file", &[]),
                primary: true,
                enabled: true,
            };
            let height = Css::new(&[&VD_BTN]).height();
            let clicked = render_button_as(ui, look, &open, Some(IconName::Folder), height).clicked();
            render_formats(ui, look);
            clicked
        })
        .inner
    });
    // A screen reader is told that a file can be let go here
    let zone = note(ui, shown.response.rect, &TestId::from("drop-zone"), Role::Group, "");
    describe(ui, zone.id, |node| node.set_selected(over));
    shown.inner
}

/// The veil over an open document while files are dragged over the window. It takes no pointer: the drop is for the app.
pub fn render_drop_veil(ctx: &Context, look: Look) {
    let layer = LayerId::new(Order::Foreground, Id::unique("drop-veil"));
    let window = ctx.content_rect();
    let mut ui = Ui::new(ctx.clone(), layer.id, UiBuilder::new().layer_id(layer).max_rect(window));
    // The document stays visible below it
    ui.painter().rect_filled(window, 0.0, Css::new(&[&VD_SCRIM]).fill(look));
    // The dashed box of the home screen, in the middle
    let css = Css::new(&[&VD_DROP, &VD_DROP_IS_OVER]);
    let title = Css::new(&[&VD_STATE_TITLE]);
    let icon = Css::new(&[&VD_STATE_ICON]);
    let height = css.inset().sum().y + icon.height() + css.gap() + title.font().line;
    let place = Rect::from_center_size(window.center(), vec2(css.width_in(window.width()), height));
    let mut child = ui.new_child(UiBuilder::new().max_rect(place));
    panel(&mut child, &css, look, place.width(), |ui| {
        ui.with_layout(eframe::egui::Layout::top_down(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, css.gap());
            render_state_icon(ui, look, IconName::Upload, false);
            render_centred(ui, look, &title, &t("ui.empty.drop-hint", &[]), "state-title");
        });
    });
    // What happens on letting go, for a screen reader too
    note(&ui, window, &TestId::from("drop-veil"), Role::Group, &t("ui.empty.drop-hint", &[]));
}

/// The formats with their icons.
fn render_formats(ui: &mut Ui, look: Look) {
    let css = Css::new(&[&VD_FORMATS]);
    let part = Css::new(&[&VD_FORMATS, &VD_FORMATS_SPAN]);
    // Every kind the app opens
    let kinds = [
        DocumentKind::Word,
        DocumentKind::Sheet,
        DocumentKind::Slides,
        DocumentKind::Pdf,
        DocumentKind::Vector,
        DocumentKind::Design,
    ];
    let inner = part.gap();
    render_middle_row(ui, "formats", ICON_INLINE, css.gap(), |ui| {
        for kind in kinds {
            let label = format_kind_label(kind, &translate);
            let name = layout_line(ui, &css, look, &label);
            // Icon and name side by side
            let size = vec2(ICON_INLINE + inner + name.size().x, ICON_INLINE);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            // The icon only decorates; the name is what is read
            let icon = in_row(rect, rect.left(), Vec2::splat(ICON_INLINE));
            paint(ui.painter(), icon, ICON_INLINE, css.ink(look), kind_icon(kind));
            paint_text(ui.painter(), in_row(rect, icon.right() + inner, name.size()).min, name);
            note(ui, rect, &TestId::from(format!("format-{}", kind_id(kind))), Role::Label, &label);
        }
    });
}

/// How many recent files are listed.
fn recent_limit(filter: &str) -> usize {
    if filter.trim().is_empty() { HOME_RECENT_LIMIT } else { FILTERED_RECENT_LIMIT }
}

/// The recent files, with a field to find one of those that the list does not show.
fn render_recents(ui: &mut Ui, look: Look, state: &EmptyState<'_>, out: &mut Vec<EmptyStateEvent>) {
    let css = Css::new(&[&VD_RECENT]);
    let width = css.width_in(ui.available_width());
    ui.add_space(css.margin_top());
    // Typed text stays while the home screen is shown
    let kept = id_of(ui, &TestId::from("recent-filter")).with("text");
    let mut filter: String = ui.data(|data| data.get_temp(kept)).unwrap_or_default();
    ui.allocate_ui(vec2(width, 0.0), |ui| {
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let heading = Css::new(&[&VD_RECENT_H5]);
            // In the middle, like all text of a screen of its own
            ui.vertical_centered(|ui| render_centred(ui, look, &heading, &t("ui.empty.recent", &[]), "recent-list"));
            ui.add_space(heading.margin_bottom());
            // The field is worth its place only when some files are not in the list
            if state.recents.len() > HOME_RECENT_LIMIT {
                render_recent_filter(ui, look, &mut filter);
            }
            let matches = filter_recent_files(state.recents, &filter);
            let rows = describe_recents(&matches, state.now, recent_limit(&filter), state.to_local, &translate);
            for (recent, when) in &rows {
                ui.push_id(&recent.source_id, |ui| render_recent(ui, look, recent, when, out));
            }
            // Said in words, not by an empty list
            if matches.is_empty() {
                render_no_match(ui, look);
            }
            let clear = t("ui.empty.clear-recent", &[]);
            if render_file_row(ui, look, "clear-recents", None, &clear, "").clicked() {
                out.push(EmptyStateEvent::ClearRecents);
            }
        });
    });
    ui.data_mut(|data| data.insert_temp(kept, filter));
}

fn render_recent_filter(ui: &mut Ui, look: Look, filter: &mut String) {
    let css = Css::new(&[&VD_RECENT_FILTER]);
    let below = css.margin_bottom();
    let typed = render_filter_field(ui, look, &TestId::from("recent-filter"), css, &t("ui.empty.filter", &[]), filter);
    // The text lives in the list itself, no one else needs it
    typed.into_iter().for_each(|typed| *filter = typed);
    ui.add_space(below);
}

fn render_no_match(ui: &mut Ui, look: Look) {
    let css = Css::new(&[&VD_STATE_TEXT]);
    render_text(ui, &css, look, &t("ui.empty.filter-none", &[]), &TestId::from("recent-filter-none"));
}

fn render_recent(ui: &mut Ui, look: Look, recent: &RecentFile, when: &str, out: &mut Vec<EmptyStateEvent>) {
    // A kind that is not known is drawn as a text document
    let icon = kind_icon(recent.kind.unwrap_or(DocumentKind::Word));
    if render_file_row(ui, look, "recent-item", Some(icon), &recent.name, when).clicked() {
        out.push(EmptyStateEvent::OpenRecent(recent.source_id.clone()));
    }
}

/// A row over the whole width: icon, name, and a small text at the right end.
pub(super) fn render_file_row(
    ui: &mut Ui,
    look: Look,
    test_id: &'static str,
    icon: Option<IconName>,
    name: &str,
    tail: &str,
) -> Response {
    let resting = Css::new(&[&VD_RECENT_BUTTON]);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), resting.height()), Sense::hover());
    let response = control(ui, rect, &TestId::from(test_id), Role::Button, name, true);
    describe(ui, response.id, |node| node.set_description(tail));
    let css = resting.when(response.hovered(), &VD_RECENT_BUTTON_HOVER);
    paint_box(ui.painter(), rect, &css, look);
    // The parts inside the padding
    let row = rect - css.inset();
    let size = Css::new(&[&VD_ICON, &VD_RECENT_ICON]);
    if let Some(icon) = icon {
        render_row_icon(ui, look, in_row(row, row.left(), size.size()), &size, icon);
    }
    // The name gets what icon and tail leave
    let left = row.left() + icon.map_or(0.0, |_| size.width() + css.gap());
    let small = Css::new(&[&VD_RECENT_BUTTON, &VD_RECENT_SMALL]);
    let tail = layout_line(ui, &small, look, tail);
    let room = (row.right() - tail.size().x - css.gap() - left).max(0.0);
    let galley = layout_text(ui, &css, look, name, room, Some(1));
    // The name at the left, the date at the right end
    paint_text(ui.painter(), in_row(row, left, galley.size()).min, galley);
    paint_text(ui.painter(), in_row(row, row.right() - tail.size().x, tail.size()).min, tail);
    paint_focus_ring(ui, &response, &css, look);
    response
}

fn render_row_icon(ui: &Ui, look: Look, rect: Rect, css: &Css, icon: IconName) {
    paint(ui.painter(), rect, css.width(), css.ink(look), icon);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorStateEvent {
    /// Open the same file again
    Retry,
    /// Show the file picker
    Choose,
}

/// What to do about this failure, in words.
fn error_text(error: &ErrorDescription) -> String {
    let params = describe_error_params(&error.params);
    let params: Vec<(&str, Param<'_>)> = params
        .iter()
        // Sizes are written out already
        .map(|(name, value)| match value {
            ErrorParam::Text(text) => (*name, Param::Text(text)),
            ErrorParam::Number(number) => (*name, Param::Int(i64::try_from(*number).unwrap_or(i64::MAX))),
        })
        .collect();
    // The message of the kind of failure
    t(&error.key, &params)
}

/// A file that could not be opened. `can_retry` is false once the file is not known any more.
pub fn render_error_state(
    ui: &mut Ui,
    look: Look,
    error: &ErrorDescription,
    can_retry: bool,
) -> Option<ErrorStateEvent> {
    let title = t("ui.error.title", &[]);
    render_state(ui, ("error-state", Role::Alert, &title), |ui| {
        // One headline for every failure; the line below says what to do
        render_state_icon(ui, look, IconName::Alert, true);
        render_centred(ui, look, &Css::new(&[&VD_STATE_TITLE]), &title, "state-title");
        render_centred(ui, look, &Css::new(&[&VD_STATE_DETAIL]), &error_text(error), "error-detail");
        let button = |test_id: &'static str, key: &str, primary| Button {
            test_id: TestId::from(test_id),
            label: t(key, &[]),
            primary,
            enabled: true,
        };
        // The other file is the primary choice: this one has just failed
        let retry = can_retry.then(|| (button("error-retry", "ui.error.retry", false), ErrorStateEvent::Retry));
        let choose = (button("error-choose", "ui.error.choose", true), ErrorStateEvent::Choose);
        render_state_actions(ui, look, retry.into_iter().chain([choose]).collect())
    })
}

/// The buttons under the text; the answer is the event of the one that was clicked.
fn render_state_actions<E>(ui: &mut Ui, look: Look, buttons: Vec<(Button, E)>) -> Option<E> {
    let css = Css::new(&[&VD_STATE_ACTIONS]);
    ui.add_space(css.margin_top());
    // Side by side under the text
    render_middle_row(ui, "actions", Css::new(&[&VD_BTN]).height(), css.gap(), |ui| {
        // Every button is drawn, whichever was clicked
        let clicked: Vec<_> =
            buttons.into_iter().map(|(button, event)| (render_button(ui, look, &button).clicked(), event)).collect();
        clicked.into_iter().find(|(clicked, _)| *clicked).map(|(_, event)| event)
    })
}

/// The engine ended too often and is not started again. True when "Restart" was clicked.
pub fn render_engine_stopped(ui: &mut Ui, look: Look) -> bool {
    let title = t("ui.engine.stopped", &[]);
    // Read out as soon as it appears
    render_state(ui, ("engine-stopped", Role::Alert, &title), |ui| {
        render_state_icon(ui, look, IconName::Alert, true);
        render_centred(ui, look, &Css::new(&[&VD_STATE_TITLE]), &title, "state-title");
        // There is nothing else to do
        let restart = Button {
            test_id: TestId::from("engine-restart"),
            label: t("ui.engine.restart", &[]),
            primary: true,
            enabled: true,
        };
        render_state_actions(ui, look, vec![(restart, ())]).is_some()
    })
}

/// A page with grey bars instead of text while a file opens.
pub fn render_skeleton(ui: &mut Ui, look: Look) {
    render_state(ui, ("opening-skeleton", Role::Group, &t("ui.opening", &[])), |ui| {
        let css = Css::new(&[&VD_SKELETON]);
        // A sheet of paper in the middle
        let width = css.width_in(ui.available_width());
        let (page, _) = ui.allocate_exact_size(vec2(width, width * SKELETON_SHAPE), Sense::hover());
        paint_box(ui.painter(), page, &css, look);
        let inside = page - css.inset();
        // A heading, then lines of two lengths
        let (line, heading, short) =
            (Css::new(&[&VD_SKEL_I]), Css::new(&[&VD_SKEL_I, &VD_SKEL_I_H]), Css::new(&[&VD_SKEL_I, &VD_SKEL_I_S]));
        let mut top = inside.top();
        for bar in [&heading, &line, &line, &short, &line, &short] {
            let size = vec2(bar.width_in(inside.width()), bar.height());
            paint_box(ui.painter(), Rect::from_min_size(pos2(inside.left(), top), size), bar, look);
            top += size.y + bar.margin_bottom();
        }
    });
}
