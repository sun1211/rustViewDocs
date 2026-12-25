//! Fields the user types into (port of `$SRC` `components/page-input.tsx` and of the search field, match-case box and
//! Go to popover of `bars.tsx`). A wrong value shakes for 150 ms with the danger border.

use std::f32::consts::TAU;

use eframe::egui::accesskit::Role;
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{
    Align, Align2, EventFilter, Frame, Id, Key, Modifiers, Rect, Response, Sense, TextEdit, Ui, Vec2, WidgetInfo, vec2,
};
use vd_kernel::i18n::{Param, t};

use super::button::button_width;
use super::css::{Css, font_id};
use super::draw::{
    control, describe, id_of, in_row, layout_line, note, paint_box, paint_focus_ring, paint_text, panel, render_text,
    row,
};
use super::{Button, IconButton, Look, TestId, render_button, render_icon_button};
use crate::icons::{IconName, paint};
use crate::repaint::{Reason, repaint};
use crate::style::app::VD_FILTERFIELD_FOCUS;
use crate::style::{
    VD_CHECK, VD_CHECK_INPUT, VD_PAGEINPUT, VD_PAGEINPUT_IS_INVALID, VD_PAGER, VD_PAGER_TOTAL, VD_POPOVER,
    VD_POPOVER_ROW, VD_POPOVER_ROW_INPUT, VD_POPOVER_TITLE, VD_SEARCH_FIELD, VD_SEARCH_FIELD_FOCUS,
};
use crate::theme::{ColorToken, MS_PER_S, SHAKE_MS, SHAKE_PX};

/// A key that does something in a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FieldKey {
    Enter,
    ShiftEnter,
    Escape,
}

/// What one field looks like.
pub(super) struct Field<'a> {
    /// Its place in memory, given by the owner: a row around the field has a scope of its own
    pub id: Id,
    pub test_id: &'a TestId,
    /// Accessible name
    pub name: &'a str,
    pub hint: &'a str,
    pub css: Css,
    pub align: Align,
    pub size: Vec2,
    pub kind: FieldKind,
}

/// What is typed into a field.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FieldKind {
    Text,
    /// Dots instead of the letters
    Password,
    /// Escape empties it; an empty one leaves the key to the window
    Filter,
    /// The box around it shows the focus
    Bare,
}

/// What happened in a field.
pub(super) struct Typed {
    pub response: Response,
    pub key: Option<FieldKey>,
}

/// Takes the key that belongs to a focused field, so neither `egui` nor the window acts on it too.
fn take_key(ui: &Ui, id: Id, keeps_escape: bool) -> Option<FieldKey> {
    // A key belongs to the field that has the focus, and to no other
    if !ui.memory(|memory| memory.has_focus(id)) {
        return None;
    }
    // Shift+Enter first: `egui` takes a plain Enter for it as well
    let keys = [
        (Modifiers::SHIFT, Key::Enter, FieldKey::ShiftEnter),
        (Modifiers::NONE, Key::Enter, FieldKey::Enter),
        (Modifiers::NONE, Key::Escape, FieldKey::Escape),
    ];
    let mut kept = keys.into_iter().filter(|(_, _, key)| keeps_escape || *key != FieldKey::Escape);
    ui.input_mut(|input| kept.find(|(with, key, _)| input.consume_key(*with, *key)).map(|(_, _, key)| key))
}

/// A one-line text field that edits `text`.
pub(super) fn render_field(ui: &mut Ui, look: Look, field: &Field<'_>, text: &mut String) -> Typed {
    // The place stays; only what is drawn in it shakes
    let (place, _) = ui.allocate_exact_size(field.size, Sense::hover());
    let id = field.id;
    let rect = place.translate(vec2(shake_offset(ui, look, id), 0.0));
    let key = take_key(ui, id, field.kind != FieldKind::Filter || !text.is_empty());
    let focused = ui.memory(|memory| memory.has_focus(id));
    let css = field.css.clone().when(is_invalid(ui, id), &VD_PAGEINPUT_IS_INVALID);
    paint_box(ui.painter(), rect, &css, look);
    // The box is ours; `egui` only edits the text in it. Escape stays with the field, so the owner can close
    let filter = EventFilter { tab: false, horizontal_arrows: true, vertical_arrows: true, escape: true };
    let edit = TextEdit::singleline(text)
        .id(id)
        .font(font_id(css.font()))
        .text_color(css.ink(look))
        .frame(Frame::NONE)
        .align(Align2([field.align, Align::Center]))
        .password(field.kind == FieldKind::Password)
        .event_filter(filter);
    let response = ui.place(rect - css.inset(), edit);
    // The hint is ours too, in the muted colour
    if text.is_empty() {
        render_hint(ui, look, rect - css.inset(), &css, field.hint);
    }
    // `egui` wrote role and text into the node; name and test id are added, and the place is that of the whole box
    describe(ui, id, |node| {
        let (min, max) = (rect.min, rect.max);
        node.set_bounds(eframe::egui::accesskit::Rect {
            x0: min.x.into(),
            y0: min.y.into(),
            x1: max.x.into(),
            y1: max.y.into(),
        });
        node.set_author_id(field.test_id.as_str());
        node.set_label(field.name);
        // Said while the field is empty, like the hint that is seen
        node.set_placeholder(field.hint);
    });
    if focused && field.kind != FieldKind::Bare {
        render_field_focus(ui, look, rect, &css);
    }
    Typed { response, key }
}

fn render_hint(ui: &Ui, look: Look, row: Rect, css: &Css, hint: &str) {
    let galley = layout_line(ui, css, look, hint);
    let color = ColorToken::TextMuted.color32(look.theme);
    let at = in_row(row, row.left(), galley.size()).min;
    // Cut at the edge of the field, like the text would be
    ui.painter().with_clip_rect(row).galley_with_override_text_color(at, galley, color);
}

/// The focus ring around the whole field, not around the text in it.
pub(super) fn render_field_focus(ui: &Ui, look: Look, rect: Rect, css: &Css) {
    use crate::theme::{FOCUS_RING_COLOR, FOCUS_RING_OFFSET, FOCUS_RING_WIDTH};
    let color = FOCUS_RING_COLOR.color32(look.theme);
    let stroke = eframe::egui::Stroke::new(FOCUS_RING_WIDTH, color);
    // `egui` gives the focus to the text, so the ring is drawn by hand
    let ring = rect.expand(FOCUS_RING_OFFSET);
    ui.painter().rect_stroke(ring, css.radius(ring.height()), stroke, eframe::egui::StrokeKind::Outside);
}

/// Gives a field that was not shown in the last frame the focus, with its text selected.
pub(super) fn focus_when_opened(ui: &Ui, id: Id, text: &str) {
    // The first pass of a layer only measures it, and nothing in it can have the focus yet
    if !ui.is_enabled() {
        return;
    }
    let shown = id.with("shown-in-pass");
    let now = ui.ctx().cumulative_pass_nr();
    let before = ui.data_mut(|data| {
        let before = data.get_temp::<u64>(shown);
        data.insert_temp(shown, now);
        before
    });
    // Shown in the pass before this one: it is open already
    if before.is_some_and(|pass| pass + 1 >= now) {
        return;
    }
    // The text is selected, so typing replaces it
    ui.memory_mut(|memory| memory.request_focus(id));
    let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    let all = CCursorRange::two(CCursor::default(), CCursor::new(text.chars().count()));
    state.cursor.set_char_range(Some(all));
    TextEdit::store_state(ui.ctx(), id, state);
}

/// Seconds since the last wrong value, while its shake lasts.
fn shaking_for(ui: &Ui, id: Id) -> Option<f64> {
    let since: f64 = ui.data(|data| data.get_temp(id.with("invalid-since")))?;
    let passed = ui.input(|input| input.time) - since;
    // None once the time is over
    let left = f64::from(SHAKE_MS) / MS_PER_S - passed;
    (left > 0.0).then_some(passed)
}

/// Starts the shake of a field whose value is wrong; answers `wrong`.
fn shake_when(ui: &Ui, id: Id, wrong: bool) -> bool {
    // A second wrong value starts the shake again
    if wrong {
        let now = ui.input(|input| input.time);
        ui.data_mut(|data| data.insert_temp(id.with("invalid-since"), now));
        repaint(ui.ctx(), Reason::Changed);
    }
    wrong
}

/// What a field goes on with: a wrong value starts over.
fn keep_unless<T>(wrong: bool, typed: T, start: T) -> T {
    if wrong { start } else { typed }
}

/// Escape has no meaning of its own in the page field: it leaves the field, as `egui` does everywhere.
fn leave_on_escape(typed: &Typed) {
    if typed.key == Some(FieldKey::Escape) {
        typed.response.surrender_focus();
    }
}

/// Whether the field shows the danger border; also makes sure that a frame comes in which it is gone.
fn is_invalid(ui: &Ui, id: Id) -> bool {
    let Some(passed) = shaking_for(ui, id) else { return false };
    ui.ctx().request_repaint_after_secs((f64::from(SHAKE_MS) / MS_PER_S - passed) as f32);
    true
}

/// How far a shaking field is from its place: left at a quarter of the time, right at three quarters.
fn shake_offset(ui: &Ui, look: Look, id: Id) -> f32 {
    // With reduced motion the border alone tells it
    let Some(passed) = shaking_for(ui, id).filter(|_| !look.reduced_motion) else { return 0.0 };
    repaint(ui.ctx(), Reason::Moving);
    let turn = (passed * MS_PER_S / f64::from(SHAKE_MS)) as f32;
    -SHAKE_PX * (turn * TAU).sin()
}

/// What a pager counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagerNoun {
    Page,
    Slide,
}

impl PagerNoun {
    /// The message of a part of the pager.
    fn message(self, part: &str) -> String {
        // A page and a slide have messages of their own
        match self {
            PagerNoun::Page => t(&format!("ui.page.{part}"), &[]),
            PagerNoun::Slide => t(&format!("ui.slide.{part}"), &[]),
        }
    }
}

/// Previous, the number as a field, "/ total", next.
#[derive(Clone, Copy)]
pub struct Pager<'a> {
    pub noun: PagerNoun,
    /// The number shown, from 1
    pub value: u32,
    pub total: u32,
    /// Whether a typed text names a page
    pub accepts: &'a dyn Fn(&str) -> bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PagerEvent {
    Previous,
    Next,
    /// A text that `accepts` took
    Submit(String),
}

/// The text of the page field while it is edited, and the page it was started on.
#[derive(Clone, Default)]
struct Draft {
    text: String,
    value: u32,
}

/// The pager of the top bar.
pub fn render_page_input(ui: &mut Ui, look: Look, pager: &Pager<'_>, out: &mut Vec<PagerEvent>) {
    let key = |part: &str| pager.noun.message(part);
    let css = Css::new(&[&VD_PAGER]);
    row(ui, Css::new(&[&crate::style::VD_ICONBTN]).height(), css.gap(), |ui| {
        // Going past either end is left to the caller
        let previous = IconButton::new("pager-previous", IconName::Left, key("previous")).shortcut("PgUp");
        if render_icon_button(ui, look, &previous).clicked() {
            out.push(PagerEvent::Previous);
        }
        // The number and the total between the two buttons
        out.extend(render_page_field(ui, look, pager, &key("input-label")));
        render_total(ui, look, pager.total);
        let next = IconButton::new("pager-next", IconName::Right, key("next")).shortcut("PgDn");
        if render_icon_button(ui, look, &next).clicked() {
            out.push(PagerEvent::Next);
        }
    });
}

/// The number. It follows the document until the user types; Enter submits, and leaving puts the number back.
fn render_page_field(ui: &mut Ui, look: Look, pager: &Pager<'_>, name: &str) -> Option<PagerEvent> {
    let test_id = TestId::from("pager-input");
    let id = id_of(ui, &test_id);
    let draft_id = id.with("draft");
    let fresh = Draft { text: pager.value.to_string(), value: pager.value };
    // A draft counts while the field has the focus and the document stays on its page
    let kept = ui.data(|data| data.get_temp::<Draft>(draft_id)).filter(|draft| draft.value == pager.value);
    let focused = ui.memory(|memory| memory.has_focus(id));
    let mut draft = kept.filter(|_| focused).unwrap_or_else(|| fresh.clone());
    let css = Css::new(&[&VD_PAGEINPUT]);
    let size = css.size();
    let field = Field { id, test_id: &test_id, name, hint: "", size, css, align: Align::Center, kind: FieldKind::Text };
    let typed = render_field(ui, look, &field, &mut draft.text);
    // Only Enter submits; what is not a page is never told
    let submitted = typed.key == Some(FieldKey::Enter);
    let accepted = submitted && (pager.accepts)(&draft.text);
    let event = accepted.then(|| PagerEvent::Submit(draft.text.clone()));
    // A wrong number shakes, and the field shows the present page again
    let wrong = shake_when(ui, id, submitted && !accepted);
    let draft = keep_unless(wrong, draft, fresh);
    leave_on_escape(&typed);
    ui.data_mut(|data| data.insert_temp(draft_id, draft));
    event
}

fn render_total(ui: &mut Ui, look: Look, total: u32) {
    let css = Css::new(&[&VD_PAGER_TOTAL]);
    let text = t("ui.pager.total", &[("total", Param::Int(i64::from(total)))]);
    let galley = layout_line(ui, &css, look, &text);
    // The margins belong to the text, not to the gap of the row
    let [_, right, _, left] = css.margin();
    let size = galley.size();
    let (rect, _) = ui.allocate_exact_size(size + vec2(left + right, 0.0), Sense::hover());
    paint_text(ui.painter(), in_row(rect, rect.left() + left, size).min, galley);
    // Its own node, so the total can be read
    note(ui, rect, &TestId::from("pager-total"), Role::Label, &text);
}

/// The field of the find bar. The query belongs to the caller.
#[derive(Debug, Clone, Copy)]
pub struct SearchField<'a> {
    pub query: &'a str,
    pub width: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldEvent {
    Query(String),
    Next,
    Previous,
    Close,
}

impl From<FieldKey> for FieldEvent {
    fn from(key: FieldKey) -> Self {
        // The keys of `$SRC` `SearchField`
        match key {
            FieldKey::Enter => FieldEvent::Next,
            FieldKey::ShiftEnter => FieldEvent::Previous,
            FieldKey::Escape => FieldEvent::Close,
        }
    }
}

/// Enter goes to the next hit, Shift+Enter to the one before, Escape closes. The field has the focus when it opens.
pub fn render_search_field(ui: &mut Ui, look: Look, search: &SearchField<'_>, out: &mut Vec<FieldEvent>) {
    let test_id = TestId::from("search-input");
    let id = id_of(ui, &test_id);
    focus_when_opened(ui, id, search.query);
    let label = t("ui.search.placeholder", &[]);
    let focused = ui.memory(|memory| memory.has_focus(id));
    let css = Css::new(&[&VD_SEARCH_FIELD]);
    let size = vec2(search.width, css.height());
    // The border shows the focus as well
    let css = css.when(focused, &VD_SEARCH_FIELD_FOCUS);
    let field = Field {
        id,
        test_id: &test_id,
        name: &label,
        hint: &label,
        css,
        align: Align::LEFT,
        size,
        kind: FieldKind::Text,
    };
    let mut text = search.query.to_owned();
    // The field gives the text back only when it has changed
    let typed = render_field(ui, look, &field, &mut text);
    // Typing and a key can come in one frame; the query is told first
    if typed.response.changed() {
        out.push(FieldEvent::Query(text));
    }
    out.extend(typed.key.map(FieldEvent::from));
}

/// A field that narrows a list while the user types; `Some` is the new text. Escape empties it first.
pub(super) fn render_filter_field(
    ui: &mut Ui,
    look: Look,
    test_id: &TestId,
    css: Css,
    hint: &str,
    value: &str,
) -> Option<String> {
    let id = id_of(ui, test_id);
    let focused = ui.memory(|memory| memory.has_focus(id));
    let size = vec2(css.width_in(ui.available_width()), css.height());
    // The border shows the focus as well
    let css = css.when(focused, &VD_FILTERFIELD_FOCUS);
    let field = Field { id, test_id, name: hint, hint, css, align: Align::LEFT, size, kind: FieldKind::Filter };
    let mut text = value.to_owned();
    let typed = render_field(ui, look, &field, &mut text);
    // An empty field has let Escape through, so the window can close something
    let emptied = (typed.key == Some(FieldKey::Escape)).then(String::new);
    emptied.or_else(|| typed.response.changed().then_some(text))
}

/// A tick box with its label; `Some` is the new state after a click.
pub fn render_checkbox(ui: &mut Ui, look: Look, test_id: &TestId, label: &str, checked: bool) -> Option<bool> {
    let css = Css::new(&[&VD_CHECK]);
    let tick = Css::new(&[&VD_CHECK_INPUT]);
    let text = layout_line(ui, &css, look, label);
    // Box and label are one target
    let size = vec2(tick.width() + css.gap() + text.size().x, text.size().y.max(tick.height()));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let response = control(ui, rect, test_id, Role::CheckBox, label, true);
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, checked, label));
    // The box at the left, the label at the right
    let mark = in_row(rect, rect.left(), tick.size());
    render_tick(ui, look, mark, checked);
    let size = text.size();
    paint_text(ui.painter(), in_row(rect, rect.right() - size.x, size).min, text);
    paint_focus_ring(ui, &response, &css, look);
    response.clicked().then_some(!checked)
}

/// Fill and edge of a tick box. The browser draws it in `$SRC`, so the design has no rule for its edge.
fn tick_colors(checked: bool) -> (ColorToken, ColorToken) {
    if checked { (ColorToken::Accent, ColorToken::Accent) } else { (ColorToken::Topbar, ColorToken::BorderStrong) }
}

/// The box of a tick box: filled with the accent colour when it is on.
fn render_tick(ui: &Ui, look: Look, rect: Rect, checked: bool) {
    use crate::theme::{ICON_STROKE, RADIUS_XS};
    let (fill, edge) = tick_colors(checked);
    // Drawn inside, so box and tick keep the size of the rule
    let stroke = eframe::egui::Stroke::new(ICON_STROKE, edge.color32(look.theme));
    let inside = eframe::egui::StrokeKind::Inside;
    ui.painter().rect(rect, RADIUS_XS / 2.0, fill.color32(look.theme), stroke, inside);
    // The tick itself, on the accent colour
    if checked {
        render_check(ui, look, rect);
    }
}

fn render_check(ui: &Ui, look: Look, rect: Rect) {
    paint(ui.painter(), rect, rect.width(), ColorToken::OnAccent.color32(look.theme), IconName::Check);
}

/// What Go to looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoToNoun {
    Page,
    Slide,
    Cell,
}

impl GoToNoun {
    /// The name in the message keys, which is also what the field is called.
    fn name(self) -> &'static str {
        // Part of the message keys, so never translated
        match self {
            GoToNoun::Page => "page",
            GoToNoun::Slide => "slide",
            GoToNoun::Cell => "cell",
        }
    }
}

/// The Go to popover.
#[derive(Clone, Copy)]
pub struct GoTo<'a> {
    pub noun: GoToNoun,
    /// The text it opens with
    pub initial: &'a str,
    /// Whether a typed text names a target
    pub accepts: &'a dyn Fn(&str) -> bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoToEvent {
    /// A valid target; the popover is done
    Submit(String),
    Close,
}

/// One field and "Go". A wrong target shakes and clears the field, and the popover stays.
pub fn render_go_to(ui: &mut Ui, look: Look, go_to: &GoTo<'_>) -> Option<GoToEvent> {
    let noun = go_to.noun.name();
    let css = Css::new(&[&VD_POPOVER]);
    let shown = panel(ui, &css, look, css.width(), |ui| {
        // A heading over the row
        let title = Css::new(&[&VD_POPOVER_TITLE]);
        render_text(ui, &title, look, &t(&format!("ui.goto.{noun}"), &[]), &TestId::from("goto-title"));
        ui.add_space(title.margin_bottom());
        render_go_to_row(ui, look, go_to, noun)
    });
    let title = t(&format!("ui.goto.{noun}"), &[]);
    // The popover is a dialog named after what it asks
    note(ui, shown.response.rect, &TestId::from("goto-popover"), Role::Dialog, &title);
    shown.inner
}

fn render_go_to_row(ui: &mut Ui, look: Look, go_to: &GoTo<'_>, noun: &str) -> Option<GoToEvent> {
    let test_id = TestId::from("goto-input");
    let id = id_of(ui, &test_id);
    let text_id = id.with("text");
    let was_open = ui.memory(|memory| memory.has_focus(id));
    focus_when_opened(ui, id, go_to.initial);
    // The typed text lives as long as the popover
    let opened = !was_open && ui.memory(|memory| memory.has_focus(id));
    let kept = ui.data(|data| data.get_temp::<String>(text_id)).filter(|_| !opened);
    let mut text = kept.unwrap_or_else(|| go_to.initial.to_owned());
    let css = Css::new(&[&VD_POPOVER_ROW_INPUT]);
    let go = t("ui.goto.go", &[]);
    let gap = Css::new(&[&VD_POPOVER_ROW]).gap();
    // The field takes what the button leaves
    let size = vec2(ui.available_width() - gap - button_width(ui, look, &go), css.height());
    let hint = t(&format!("ui.goto.{noun}-placeholder"), &[]);
    let field =
        Field { id, test_id: &test_id, name: noun, hint: &hint, css, align: Align::LEFT, size, kind: FieldKind::Text };
    let button = Button { test_id: TestId::from("goto-submit"), label: go, primary: true, enabled: true };
    let height = Css::new(&[&crate::style::VD_BTN]).height();
    let (key, clicked) = row(ui, height, gap, |ui| {
        let typed = render_field(ui, look, &field, &mut text);
        (typed.key, render_button(ui, look, &button).clicked())
    })
    .inner;
    // Enter and the button do the same
    let submitted = clicked || key == Some(FieldKey::Enter);
    let accepted = submitted && (go_to.accepts)(&text);
    let event = accepted.then(|| GoToEvent::Submit(text.clone()));
    // A wrong target shakes, and the field starts over
    let wrong = shake_when(ui, id, submitted && !accepted);
    let text = keep_unless(wrong, text, String::new());
    ui.data_mut(|data| data.insert_temp(text_id, text));
    event.or_else(|| (key == Some(FieldKey::Escape)).then_some(GoToEvent::Close))
}
