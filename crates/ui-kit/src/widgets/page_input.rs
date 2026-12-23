//! PageInput (design "PageInput"): previous, editable number, "/ total", next. Invalid input shakes and resets.
//! Port of `$SRC` `components/page-input.tsx`.

use eframe::egui::{
    Align, Frame, Id, Key, Modifiers, Rect, Response, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2,
    accesskit,
};
use vd_kernel::i18n::{Param, t};

use super::paint::{self, border, corners, fill, font_of, ink, px};
use super::{IconButton, Look, TestId, icon_button};
use crate::icons::IconName;
use crate::style::{VD_PAGEINPUT, VD_PAGEINPUT_IS_INVALID, VD_PAGER, VD_PAGER_TOTAL};
use crate::theme::{SHAKE_MS, SHAKE_PX};

/// What the box counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Noun {
    Page,
    Slide,
    Cell,
}

impl Noun {
    /// The `$SRC` word used in message keys.
    pub const fn word(self) -> &'static str {
        // The words are those of the message keys
        match self {
            Noun::Page => "page",
            Noun::Slide => "slide",
            Noun::Cell => "cell",
        }
    }
}

/// An arrow of the pager.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagerStep {
    Previous,
    Next,
}

/// What the box holds between frames.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageInputState {
    /// The typed text.
    text: String,
    /// The number the text was last taken from.
    shown: Option<u64>,
    /// When the last rejected number was entered, in `egui` time.
    rejected_at: Option<f64>,
}

impl PageInputState {
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// The length of the shake in seconds.
fn shake_seconds() -> f64 {
    std::time::Duration::from_millis(u64::from(SHAKE_MS)).as_secs_f64()
}

/// The horizontal offset of a rejected box: 0, to the left at a quarter, to the right at three quarters, 0.
pub fn shake_offset(elapsed: f64, reduced_motion: bool) -> f32 {
    // The place in the animation, in quarters of its length
    let quarters = (elapsed / shake_seconds()) as f32 * f32::from(4_u8);
    if reduced_motion || !(0.0..f32::from(4_u8)).contains(&quarters) {
        return 0.0;
    }
    // Straight lines between the keyframes of `vd-shake`
    if quarters < f32::from(1_u8) {
        -SHAKE_PX * quarters
    } else if quarters < f32::from(3_u8) {
        SHAKE_PX * (quarters - f32::from(2_u8))
    } else {
        SHAKE_PX * (f32::from(4_u8) - quarters)
    }
}

/// Whether the box is still in its invalid state, and its offset; asks for the frames of the animation.
pub(super) fn rejection(ui: &Ui, look: Look, rejected_at: &mut Option<f64>) -> (bool, f32) {
    let Some(at) = *rejected_at else { return (false, 0.0) };
    // The state ends after 150 ms of input time
    let elapsed = ui.input(|input| input.time) - at;
    if elapsed >= shake_seconds() {
        *rejected_at = None;
        return (false, 0.0);
    }
    // Without motion only the end of the invalid state needs a frame
    if look.reduced_motion {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(shake_seconds() - elapsed));
    } else {
        ui.ctx().request_repaint();
    }
    (true, shake_offset(elapsed, look.reduced_motion))
}

/// Takes the Enter of this frame, if any, so that nothing else acts on it.
pub(super) fn take_enter(ui: &Ui) -> bool {
    ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter))
}

/// A one-line text box of a style entry, at `rect`. The text is edited in place.
pub(super) struct Field<'a> {
    pub look: Look,
    pub test_id: TestId,
    pub name: &'a str,
    pub placeholder: &'a str,
    pub style: paint::Type,
    pub align: Align,
    pub padding: f32,
    pub radius: f32,
    pub fill: eframe::egui::Color32,
    pub ink: eframe::egui::Color32,
    pub stroke: Stroke,
    pub invalid: bool,
}

impl Field<'_> {
    /// Draws the box and the editor inside it.
    pub(super) fn show(self, ui: &mut Ui, rect: Rect, id: Id, text: &mut String) -> Response {
        let corner = corners(self.radius, rect.height());
        ui.painter().rect(rect, corner, self.fill, self.stroke, StrokeKind::Inside);
        // The editor sits inside the border and the padding
        let inside = rect.shrink2(Vec2::new(self.padding + self.stroke.width, 0.0));
        // A child of its own, so the editor does not move the caller's cursor
        let mut child = ui.new_child(UiBuilder::new().max_rect(inside));
        // The caret takes the text colour
        child.visuals_mut().text_cursor.stroke.color = self.ink;
        let font = eframe::egui::FontId::proportional(self.style.size);
        let hint = eframe::egui::RichText::new(self.placeholder).color(child.visuals().weak_text_color());
        let edit = TextEdit::singleline(text)
            .id(id)
            .font(font)
            .text_color(self.ink)
            .hint_text(hint)
            .frame(Frame::NONE)
            .align(eframe::egui::Align2([self.align, Align::Center]))
            // Enter is read by the widget, so the box keeps the focus
            .return_key(None)
            .desired_width(inside.width())
            .min_size(inside.size());
        let response = child.put(inside, edit);
        if response.has_focus() {
            paint::ring(ui, self.look, rect, self.radius);
        }
        // The node of the editor carries name and test id
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_label(self.name);
            node.set_author_id(self.test_id.as_str());
            if self.invalid {
                node.set_invalid(accesskit::Invalid::True);
            }
        });
        response
    }
}

/// The page or slide box of the top bar. `submit` gets the typed text on Enter and says whether it was a valid number.
/// Returns the arrow pressed.
pub fn page_input(
    ui: &mut Ui,
    look: Look,
    state: &mut PageInputState,
    (value, total): (u64, u64),
    noun: Noun,
    submit: &mut dyn FnMut(&str) -> bool,
) -> Option<PagerStep> {
    // Follow the document: scrolling changes the current page, and the box shows it
    if state.shown != Some(value) {
        state.shown = Some(value);
        state.text = value.to_string();
    }
    // Previous, box, total, next
    let mut step = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = paint::gap(&VD_PAGER);
        let previous = t(&format!("ui.{}.previous", noun.word()), &[]);
        let left = IconButton { shortcut: Some("PgUp"), ..IconButton::new(IconName::Left, &previous) };
        if icon_button(ui, look, "pager-previous", left).clicked() {
            step = Some(PagerStep::Previous);
        }
        page_box(ui, look, state, value, noun, submit);
        // The total follows the box
        total_label(ui, look, total);
        let next = t(&format!("ui.{}.next", noun.word()), &[]);
        let right = IconButton { shortcut: Some("PgDn"), ..IconButton::new(IconName::Right, &next) };
        if icon_button(ui, look, "pager-next", right).clicked() {
            step = Some(PagerStep::Next);
        }
    });
    step
}

/// The number box.
fn page_box(
    ui: &mut Ui,
    look: Look,
    state: &mut PageInputState,
    value: u64,
    noun: Noun,
    submit: &mut dyn FnMut(&str) -> bool,
) {
    // The box keeps its place while it shakes
    let size = Vec2::new(px(VD_PAGEINPUT.width()), px(VD_PAGEINPUT.height()));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let (invalid, offset) = rejection(ui, look, &mut state.rejected_at);
    let mut stroke = border(look, &VD_PAGEINPUT);
    if invalid {
        stroke.color = paint::color(look, VD_PAGEINPUT_IS_INVALID.border_color());
    }
    // One field, centred text
    let name = t(&format!("ui.{}.input-label", noun.word()), &[]);
    let field = Field {
        look,
        test_id: TestId::from("pager-input"),
        name: &name,
        placeholder: "",
        style: font_of(&VD_PAGEINPUT),
        align: Align::Center,
        padding: 0.0,
        radius: paint::radius(&VD_PAGEINPUT),
        fill: fill(look, &VD_PAGEINPUT),
        ink: ink(look, &VD_PAGEINPUT),
        stroke,
        invalid,
    };
    let response =
        field.show(ui, rect.translate(Vec2::new(offset, 0.0)), ui.scope_id().with("pager-input"), &mut state.text);
    // Enter validates in the caller; a bad value shakes and the box returns to the current number
    if response.has_focus() && take_enter(ui) {
        if !submit(&state.text) {
            state.rejected_at = Some(ui.input(|input| input.time));
            state.text = value.to_string();
            ui.ctx().request_repaint();
        }
    // Leaving the box drops what was typed
    } else if response.lost_focus() {
        state.text = value.to_string();
    }
}

/// "/ 24"
fn total_label(ui: &mut Ui, look: Look, total: u64) {
    // The count is only text
    let color = ink(look, &VD_PAGER_TOTAL);
    let value = t("ui.pager.total", &[("total", Param::Int(i64::try_from(total).unwrap_or(i64::MAX)))]);
    let label = paint::line(ui, &value, font_of(&VD_PAGER_TOTAL), color);
    // With its side margins
    let margin = paint::px(VD_PAGER_TOTAL.margin().map(|[_, right, ..]| right));
    let size = Vec2::new(label.size().x + 2.0 * margin, label.size().y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().galley(rect.min + Vec2::new(margin, 0.0), label, color);
    paint::describe(&response, &TestId::from("pager-total"), accesskit::Role::Label, &value, |_| {});
}
