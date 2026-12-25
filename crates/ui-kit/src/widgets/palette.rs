//! The command palette (port of `$SRC` `components/command-palette.tsx`): one field over commands, open documents,
//! recent files and the text of the open documents. What is listed and in which order is the search feature's; matches
//! are marked in plain text, so nothing of a document is ever read as markup.

use std::sync::Arc;

use eframe::egui::accesskit::{Live, Role};
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{Align, Context, Galley, Id, Key, Margin, Modifiers, Rect, ScrollArea, Sense, Ui, Vec2, pos2, vec2};
use vd_contracts::{SearchSignal, Snippet, TextRange};
use vd_kernel::i18n::{Param, t};
use vd_viewer_model::palette::{
    PaletteAction, PaletteGroup, PaletteMode, PaletteRow, PaletteSection, move_active, text_parts,
};

use super::button::{render_tooltip, tooltip_is_due};
use super::css::Css;
use super::draw::{
    control, describe, id_of, in_row, layout_line, note, paint_box, paint_text, render_text, text_format,
};
use super::field::{Field, FieldKey, FieldKind, focus_when_opened, render_field};
use super::layout::{keep_size, known_size, row_in, split};
use super::modal::{ModalFrame, render_modal};
use super::pill::render_text_button;
use super::{Look, TestId};
use crate::icons::{IconName, paint};
use crate::paged_list::show_bars_in_gutter;
use crate::style::VD_ICON;
use crate::style::app::{
    BARE_FIELD_PADDING, PALETTE_HEIGHT, PALETTE_SNIPPET_ROWS, PALETTE_TOP, VD_PALETTE, VD_PALETTE_BADGE,
    VD_PALETTE_DETAIL, VD_PALETTE_EMPTY, VD_PALETTE_FIELD, VD_PALETTE_FIELD_ICON, VD_PALETTE_FOOT, VD_PALETTE_INPUT,
    VD_PALETTE_KBD, VD_PALETTE_LABEL, VD_PALETTE_LIST, VD_PALETTE_MARK, VD_PALETTE_MORE, VD_PALETTE_MORE_HOVER,
    VD_PALETTE_ROW, VD_PALETTE_ROW_ICON, VD_PALETTE_ROW_IS_ACTIVE, VD_PALETTE_SIGNALS, VD_PALETTE_SNIPPET,
    VD_PALETTE_STATUS, VD_PALETTE_TITLE,
};
use crate::thumbnails::gutter_of;

/// The palette as it is. Query and highlighted row belong to the caller, who searches and lists.
#[derive(Debug, Clone, Copy)]
pub struct Palette<'a> {
    pub mode: PaletteMode,
    pub query: &'a str,
    pub sections: &'a [PaletteSection],
    /// The highlighted row, counted through all sections
    pub active: usize,
    /// Something may still be found
    pub searching: bool,
    /// There are more hits than are shown
    pub can_show_more: bool,
    /// Progress, failure and limits of the search
    pub status: &'a [String],
}

#[derive(Debug, Clone, PartialEq)]
pub enum PaletteEvent {
    /// Another text; the first row is to be highlighted
    Query(String),
    /// Highlight this row
    Highlight(usize),
    /// Do this
    Run(PaletteAction),
    ShowMore,
    Close,
}

fn all_rows(sections: &[PaletteSection]) -> impl Iterator<Item = &PaletteRow> {
    sections.iter().flat_map(|section| &section.rows)
}

/// The highlighted row stays in the list when that gets shorter.
fn active_row(palette: &Palette<'_>) -> usize {
    palette.active.min(all_rows(palette.sections).count().saturating_sub(1))
}

/// The height of the button "Show more results", while there is one.
fn more_room(shown: bool) -> f32 {
    if shown { more_height() } else { 0.0 }
}

/// The height of the field above `content`, in the `room` for both. As in the browser, both give up the same part of their
/// height when there is too much, and the field stays as high as the text field in it.
fn field_height(room: f32, content: f32) -> f32 {
    let whole = Css::new(&[&VD_PALETTE_FIELD]).height();
    let wanted = whole + content;
    (whole * room.min(wanted) / wanted).max(Css::new(&[&VD_PALETTE_INPUT]).height())
}

fn foot_height() -> f32 {
    let css = Css::new(&[&VD_PALETTE_FOOT]);
    css.font().line + css.inset().sum().y + css.edges_height()
}

/// The panel near the top of the window, over a scrim.
pub fn render_palette(ctx: &Context, look: Look, palette: &Palette<'_>, out: &mut Vec<PaletteEvent>) {
    let window = ctx.content_rect().height();
    let test_id = TestId::from("palette");
    let name = t("ui.palette.label", &[]);
    let css = Css::new(&[&VD_PALETTE]);
    // It never reaches the lower edge of the window
    let height = css.max_height().min(window * PALETTE_HEIGHT);
    let frame = ModalFrame { test_id: &test_id, name: &name, css, top: Some(window * PALETTE_TOP) };
    render_modal(ctx, look, &frame, |ui, _| {
        // What the field and the list share: the rest keeps its height
        let room = height - frame.css.inset().sum().y - more_room(palette.can_show_more) - foot_height();
        let kept = ui.scope_id().with("palette-content");
        let before = known_size(ui, kept).y;
        let field = field_height(room, before);
        render_query(ui, look, palette, field, out);
        let content = render_list(ui, look, palette, [(room - field).max(0.0), before], out);
        // Known once it is drawn, as the browser measures it before
        keep_size(ui, kept, vec2(0.0, content));
        // Only while there is more
        if palette.can_show_more {
            render_show_more(ui, look, out);
        }
        render_foot(ui, look, palette);
    });
}

/// The arrows, Enter, Escape and the shortcut that opened the palette.
fn take_keys(ui: &Ui, id: Id, palette: &Palette<'_>) -> Vec<PaletteEvent> {
    if !ui.memory(|memory| memory.has_focus(id)) {
        return Vec::new();
    }
    let count = i64::try_from(all_rows(palette.sections).count()).unwrap_or(i64::MAX);
    let now = i64::try_from(active_row(palette)).unwrap_or_default();
    // Taken before the field sees them: it would move its caret
    let pressed = |with, key| ui.input_mut(|input| input.consume_key(with, key));
    // Round at both ends
    let step = |down: bool| usize::try_from(move_active(now, if down { 1 } else { -1 }, count)).unwrap_or_default();
    let moves = [(Key::ArrowDown, true), (Key::ArrowUp, false)];
    let moved = moves.into_iter().find(|(key, _)| pressed(Modifiers::NONE, *key));
    let closed = pressed(Modifiers::COMMAND, Key::K).then_some(PaletteEvent::Close);
    moved.map(|(_, down)| PaletteEvent::Highlight(step(down))).into_iter().chain(closed).collect()
}

fn placeholder(mode: PaletteMode) -> String {
    // What can be found depends on how it was opened
    match mode {
        PaletteMode::Content => t("ui.palette.placeholder-content", &[]),
        PaletteMode::All => t("ui.palette.placeholder-all", &[]),
    }
}

/// The field. It has the focus for as long as the palette is open.
fn render_query(ui: &mut Ui, look: Look, palette: &Palette<'_>, height: f32, out: &mut Vec<PaletteEvent>) {
    let css = Css::new(&[&VD_PALETTE_FIELD]);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    paint_box(ui.painter(), rect, &css, look);
    let row = rect - css.inset();
    let icon = Css::new(&[&VD_ICON, &VD_PALETTE_FIELD_ICON]);
    paint(ui.painter(), in_row(row, row.left(), icon.size()), icon.width(), icon.ink(look), IconName::Search);
    let test_id = TestId::from("palette-input");
    let id = id_of(ui, &test_id);
    out.extend(take_keys(ui, id, palette));
    // The panel around it shows that it has the focus
    let input = Css::new(&[&VD_PALETTE_INPUT]);
    let left = row.left() + icon.width() + css.gap() + BARE_FIELD_PADDING;
    let size = vec2((row.right() - left).max(0.0), input.height());
    let (name, hint) = (t("ui.palette.label", &[]), placeholder(palette.mode));
    // No box and no ring of its own
    let field = Field {
        id,
        test_id: &test_id,
        name: &name,
        hint: &hint,
        css: input,
        align: Align::LEFT,
        size,
        kind: FieldKind::Bare,
    };
    let mut text = palette.query.to_owned();
    let mut child = ui.new_child(row_in(row.with_min_x(left)));
    let typed = render_field(&mut child, look, &field, &mut text);
    // After the field: in the first pass, which only measures, a field that is drawn gives the focus up again
    focus_when_opened(ui, id, palette.query);
    // Every letter searches anew
    if typed.response.changed() {
        out.push(PaletteEvent::Query(text));
    }
    let chosen = all_rows(palette.sections).nth(active_row(palette));
    out.extend(typed.key.and_then(|key| key_event(key, chosen)));
}

/// Enter does what the highlighted row says, Escape closes.
fn key_event(key: FieldKey, chosen: Option<&PaletteRow>) -> Option<PaletteEvent> {
    // Shift makes no difference here
    match key {
        FieldKey::Enter | FieldKey::ShiftEnter => chosen.map(|row| PaletteEvent::Run(row.action.clone())),
        FieldKey::Escape => Some(PaletteEvent::Close),
    }
}

/// What an empty list says: what can be found here, or that nothing was. Nothing while the search still runs.
fn empty_text(palette: &Palette<'_>) -> Option<(&'static str, String)> {
    if all_rows(palette.sections).next().is_some() {
        return None;
    }
    let content = palette.mode == PaletteMode::Content;
    // Nothing typed yet
    if palette.query.trim().is_empty() {
        let key = if content { "ui.palette.empty-content" } else { "ui.palette.empty" };
        return Some(("palette-empty", t(key, &[])));
    }
    // Nothing matches, once that is known
    let key = if content { "ui.palette.none-content" } else { "ui.palette.none" };
    (!palette.searching).then(|| ("palette-none", t(key, &[])))
}

/// The rows in their groups, in a list of `height`. Answers how high they are; `before` is that of the last frame. The
/// highlighted one is kept in view when it changes.
fn render_list(
    ui: &mut Ui,
    look: Look,
    palette: &Palette<'_>,
    [height, before]: [f32; 2],
    out: &mut Vec<PaletteEvent>,
) -> f32 {
    // Half of the space above, half below
    let around = Css::new(&[&VD_PALETTE_LIST]).inset().sum().y / 2.0;
    let area = ScrollArea::vertical().id_salt("palette-list").auto_shrink([false, true]).content_margin(Margin::ZERO);
    // The rows move aside for the scroll bar when there is one
    let gutter = gutter_of(before, height);
    let list = ui.scope(|ui| {
        show_bars_in_gutter(ui);
        area.max_height(height).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - gutter);
            render_groups(ui, look, palette, around, out);
            ui.min_rect().height()
        })
    });
    note(ui, list.inner.inner_rect, &TestId::from("palette-list"), Role::ListBox, &t("ui.palette.label", &[]));
    list.inner.inner
}

/// The groups with `around` above and below, or the words of an empty list.
fn render_groups(ui: &mut Ui, look: Look, palette: &Palette<'_>, around: f32, out: &mut Vec<PaletteEvent>) {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    ui.add_space(around);
    let mut first = 0;
    for section in palette.sections {
        // Rows are counted through all groups, so the arrows walk them as one list
        ui.push_id(group_id(section.group), |ui| render_section(ui, look, palette, section, first, out));
        first += section.rows.len();
    }
    // Words instead of an empty box
    if let Some((test_id, text)) = empty_text(palette) {
        render_empty(ui, look, test_id, &text);
    }
    ui.add_space(around);
}

/// The group's name in test ids.
fn group_id(group: PaletteGroup) -> &'static str {
    // The words of `$SRC`
    match group {
        PaletteGroup::Commands => "commands",
        PaletteGroup::Documents => "documents",
        PaletteGroup::Recent => "recent",
        PaletteGroup::Content => "content",
    }
}

fn render_empty(ui: &mut Ui, look: Look, test_id: &'static str, text: &str) {
    let css = Css::new(&[&VD_PALETTE_EMPTY]);
    eframe::egui::Frame::NONE.inner_margin(css.inset()).show(ui, |ui| {
        // In the middle of the list
        ui.vertical_centered(|ui| render_text(ui, &css, look, text, &TestId::from(test_id)));
    });
}

fn render_section(
    ui: &mut Ui,
    look: Look,
    palette: &Palette<'_>,
    section: &PaletteSection,
    first: usize,
    out: &mut Vec<PaletteEvent>,
) {
    let css = Css::new(&[&VD_PALETTE_LABEL]);
    let galley = layout_line(ui, &css, look, &section.label);
    let size = vec2(ui.available_width(), galley.size().y + css.inset().sum().y);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    paint_text(ui.painter(), (rect - css.inset()).min, galley);
    // The heading of the group
    let id = TestId::from(format!("palette-group-{}", group_id(section.group)));
    note(ui, rect, &id, Role::Heading, &section.label);
    // The rows of this group
    for (index, row) in section.rows.iter().enumerate() {
        let place = Place { index: first + index, active: first + index == active_row(palette) };
        ui.push_id(&row.id, |ui| render_palette_row(ui, look, row, &place, out));
    }
}

/// The number of a row in the whole list, and whether it is the highlighted one.
struct Place {
    index: usize,
    active: bool,
}

/// One line of text in which the matches are marked, cut with "…" after `rows` rows.
fn marked_text(ui: &Ui, look: Look, css: &Css, pieces: &[(String, bool)], width: f32, rows: usize) -> Arc<Galley> {
    let plain = text_format(css, look);
    let marked = Css::new(&[&VD_PALETTE_MARK]);
    let mut mark = plain.clone();
    mark.color = marked.ink(look);
    mark.background = marked.fill(look);
    let mut job = LayoutJob::default();
    // Every piece is text; nothing in it is read as markup
    for (text, is_mark) in pieces {
        job.append(text, 0.0, if *is_mark { mark.clone() } else { plain.clone() });
    }
    // A title is cut anywhere, an excerpt between words
    job.wrap = TextWrapping { max_width: width, max_rows: rows, break_anywhere: rows == 1, ..Default::default() };
    ui.painter().layout_job(job)
}

fn pieces(text: &str, marks: &[TextRange]) -> Vec<(String, bool)> {
    text_parts(text, marks).into_iter().map(|part| (part.text, part.marked)).collect()
}

/// The excerpt of a hit, with "…" where it was cut.
fn snippet_pieces(snippet: &Snippet) -> Vec<(String, bool)> {
    let cut = |cut: bool| cut.then(|| ("…".to_owned(), false));
    // It may start and end in the middle of a sentence
    let inside = pieces(&snippet.text, &snippet.marks);
    cut(snippet.cut_before).into_iter().chain(inside).chain(cut(snippet.cut_after)).collect()
}

fn signal_name(signal: SearchSignal) -> String {
    // How sure the search is, in words
    match signal {
        SearchSignal::Exact => t("ui.palette.signal-exact", &[]),
        SearchSignal::Lexical => t("ui.palette.signal-lexical", &[]),
        SearchSignal::Approximate => t("ui.palette.signal-approximate", &[]),
    }
}

/// Icon at the left; name, place and excerpt; badges and shortcut at the right.
fn render_palette_row(ui: &mut Ui, look: Look, row: &PaletteRow, place: &Place, out: &mut Vec<PaletteEvent>) {
    let css = Css::new(&[&VD_PALETTE_ROW]).when(place.active, &VD_PALETTE_ROW_IS_ACTIVE);
    let icon = Css::new(&[&VD_ICON, &VD_PALETTE_ROW_ICON]).when(place.active, &VD_PALETTE_ROW_IS_ACTIVE);
    let title = Css::new(&[&VD_PALETTE_TITLE]).when(place.active, &VD_PALETTE_ROW_IS_ACTIVE);
    let small = Css::new(&[&VD_PALETTE_SNIPPET]);
    let inset = css.inset();
    // The caps at the right are measured first: the text gets what they leave
    let caps = caps(row);
    let caps_width: f32 = caps.iter().map(|cap| cap_size(ui, look, cap).x + cap.gap).sum();
    // The text starts after the icon
    let left = f32::from(inset.left) + icon.width() + css.gap();
    let room = (ui.available_width() - left - f32::from(inset.right) - caps_width).max(0.0);
    let snippet = row
        .snippet
        .as_ref()
        .map(|snippet| marked_text(ui, look, &small, &snippet_pieces(snippet), room, PALETTE_SNIPPET_ROWS));
    let below = snippet.as_ref().map_or(0.0, |snippet| snippet.size().y + small.margin_top());
    let height = title.font().line + below + inset.sum().y;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let response = row_control(ui, rect, row, place);
    paint_box(ui.painter(), rect, &css, look);
    let top = rect.top() + f32::from(inset.top);
    // The icon stands beside the first line
    let glyph = Rect::from_min_size(pos2(rect.left() + f32::from(inset.left), top + icon.margin_top()), icon.size());
    paint(ui.painter(), glyph, icon.width(), icon.ink(look), icon_named(row.icon));
    let line = Rect::from_min_size(pos2(rect.left() + left, top), vec2(room, title.font().line));
    render_title(ui, look, row, &title, line);
    if let Some(snippet) = snippet {
        render_snippet(ui, pos2(line.left(), line.bottom() + small.margin_top()), snippet);
    }
    let caps_left = rect.right() - f32::from(inset.right) - caps_width;
    render_caps(ui, look, &caps, line.with_min_x(caps_left).with_max_x(rect.right()));
    keep_in_view(ui, rect, place);
    // What the badges mean
    if !row.signals.is_empty() && tooltip_is_due(ui, &response) {
        render_tooltip(look, &response, &signals_text(row), None);
    }
    // The pointer highlights a row by moving over it, not by resting where the list has moved to
    let moved = response.hovered() && ui.input(|input| input.pointer.is_moving());
    if response.clicked() {
        out.push(PaletteEvent::Run(row.action.clone()));
    } else if moved && !place.active {
        out.push(PaletteEvent::Highlight(place.index));
    }
}

/// "Found by: Exact, Words"
fn signals_text(row: &PaletteRow) -> String {
    let names: Vec<String> = row.signals.iter().copied().map(signal_name).collect();
    t("ui.palette.signal-title", &[("signals", Param::Text(&names.join(", ")))])
}

/// The row as an option. The keyboard focus stays in the field, so it is no stop of the Tab key.
fn row_control(ui: &Ui, rect: Rect, row: &PaletteRow, place: &Place) -> eframe::egui::Response {
    let response = control(ui, rect, &TestId::from("palette-row"), Role::ListBoxOption, &row.title, true);
    describe(ui, response.id, |node| {
        node.set_selected(place.active);
        // The place, the excerpt and what found it, after the name
        let excerpt = row.snippet.iter().map(|snippet| snippet.text.clone());
        let how = (!row.signals.is_empty()).then(|| signals_text(row));
        node.set_description(row.detail.iter().cloned().chain(excerpt).chain(how).collect::<Vec<_>>().join(", "));
    });
    // The caller draws it
    response
}

/// Scrolls to the highlighted row once, when it has become the highlighted one.
fn keep_in_view(ui: &Ui, rect: Rect, place: &Place) {
    if !place.active {
        return;
    }
    let kept = Id::unique("palette-in-view");
    let before = ui.data(|data| data.get_temp::<usize>(kept));
    // Else the wheel could not scroll away from it
    if before != Some(place.index) {
        ui.scroll_to_rect_animation(rect, None, eframe::egui::style::ScrollAnimation::none());
        // Remembered, so the list moves once
        ui.data_mut(|data| data.insert_temp(kept, place.index));
    }
}

fn icon_named(name: &str) -> IconName {
    IconName::ALL.into_iter().find(|icon| icon.name() == name).unwrap_or(IconName::File)
}

/// The name, cut when it is long, and after it the place.
fn render_title(ui: &mut Ui, look: Look, row: &PaletteRow, css: &Css, line: Rect) {
    let detail = Css::new(&[&VD_PALETTE_DETAIL]);
    let place = layout_line(ui, &detail, look, row.detail.as_deref().unwrap_or_default());
    // The place is never cut
    let room = (line.width() - place.size().x - css.gap()).max(0.0);
    let name = marked_text(ui, look, css, &pieces(&row.title, &row.title_marks), room, 1);
    // Right after the name, not at the end
    let left = line.left() + name.size().x + css.gap();
    paint_text(ui.painter(), in_row(line, line.left(), name.size()).min, name);
    paint_text(ui.painter(), in_row(line, left, place.size()).min, place);
}

fn render_snippet(ui: &Ui, at: eframe::egui::Pos2, snippet: Arc<Galley>) {
    paint_text(ui.painter(), at, snippet);
}

/// A small framed text at the right end of a row, with the space before it.
struct Cap {
    text: String,
    css: Css,
    gap: f32,
}

/// What found the hit, then the shortcut of a command.
fn caps(row: &PaletteRow) -> Vec<Cap> {
    let far = Css::new(&[&VD_PALETTE_ROW]).gap();
    let near = Css::new(&[&VD_PALETTE_SIGNALS]).gap();
    // The badges stand close together, away from the text
    let badges = row.signals.iter().enumerate().map(|(index, signal)| Cap {
        text: signal_name(*signal),
        css: Css::new(&[&VD_PALETTE_BADGE]),
        gap: if index == 0 { far } else { near },
    });
    let keys = row.shortcut.map(|keys| Cap { text: keys.to_owned(), css: Css::new(&[&VD_PALETTE_KBD]), gap: far });
    // A row has badges or a shortcut
    badges.chain(keys).collect()
}

fn cap_size(ui: &Ui, look: Look, cap: &Cap) -> Vec2 {
    layout_line(ui, &cap.css, look, &cap.text).size() + cap.css.inset().sum()
}

fn render_caps(ui: &Ui, look: Look, caps: &[Cap], line: Rect) {
    let mut left = line.left();
    for cap in caps {
        left += cap.gap;
        // Centred on the first line
        let rect = in_row(line, left, cap_size(ui, look, cap));
        paint_box(ui.painter(), rect, &cap.css, look);
        paint_text(ui.painter(), (rect - cap.css.inset()).min, layout_line(ui, &cap.css, look, &cap.text));
        // The next one stands right of it
        left = rect.right();
    }
}

/// The button "Show more results" with the space around it.
fn more_height() -> f32 {
    let css = Css::new(&[&VD_PALETTE_MORE]);
    let [top, _, bottom, _] = css.margin();
    css.height() + top + bottom
}

fn render_show_more(ui: &mut Ui, look: Look, out: &mut Vec<PaletteEvent>) {
    let css = Css::new(&[&VD_PALETTE_MORE]);
    let [top, _, _, left] = css.margin();
    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), more_height()), Sense::hover());
    let row = Rect::from_min_size(outer.min + vec2(left, top), vec2(outer.width() - left * 2.0, css.height()));
    let mut child = ui.new_child(row_in(row));
    // A tint only under the pointer
    let hover = Css::new(&[&VD_PALETTE_MORE_HOVER]);
    // The palette stays open: more rows come into its list
    if render_text_button(&mut child, look, "palette-more", &t("ui.palette.more", &[]), &[css, hover]).clicked() {
        out.push(PaletteEvent::ShowMore);
    }
}

/// How the search goes at the left, what the keys do at the right.
fn render_foot(ui: &mut Ui, look: Look, palette: &Palette<'_>) {
    let css = Css::new(&[&VD_PALETTE_FOOT]);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), foot_height()), Sense::hover());
    paint_box(ui.painter(), rect, &css, look);
    // One row inside the padding, below the line on top
    let inside = rect.with_min_y(rect.top() + css.edges_height());
    let mut child = ui.new_child(row_in(inside - css.inset()));
    child.spacing_mut().item_spacing = vec2(css.gap(), 0.0);
    // Alone the hint stands at the left
    if palette.status.is_empty() {
        render_hint(&mut child, look, &css);
    } else {
        render_status(&mut child, look, &css, &palette.status.join(" · "));
    }
}

fn render_hint(ui: &mut Ui, look: Look, css: &Css) {
    render_foot_text(ui, look, css, "palette-hint", &t("ui.palette.hint", &[]));
}

/// The status, which gives way to the hint.
fn render_status(ui: &mut Ui, look: Look, css: &Css, text: &str) {
    // Darker than the hint
    let status = Css::new(&[&VD_PALETTE_FOOT, &VD_PALETTE_STATUS]);
    // A long one is cut where the hint begins
    split(
        ui,
        "hint",
        |ui| render_foot_text(ui, look, &status, "palette-status", text),
        |ui| render_hint(ui, look, css),
    );
}

fn render_foot_text(ui: &mut Ui, look: Look, css: &Css, test_id: &'static str, text: &str) {
    let galley = layout_line(ui, css, look, text);
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    // A long note is cut where the hint begins
    let painter = ui.painter().with_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
    paint_text(&painter, rect.min, galley);
    let response = note(ui, rect, &TestId::from(test_id), Role::Status, text);
    describe(ui, response.id, |node| node.set_live(Live::Polite));
}
