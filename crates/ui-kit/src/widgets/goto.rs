//! GoToPopover (design "GoToPopover"): one field and a primary Go. Port of `$SRC` `components/bars.tsx`
//! `GoToPopover`.

use eframe::egui::{Align, Align2, Area, Context, Key, Modifiers, Order, Sense, Ui, Vec2, accesskit};
use vd_kernel::i18n::t;

use super::page_input::{Field, rejection, take_enter};
use super::paint::{self, border, fill, font_of, ink, px};
use super::search_field::focus_and_select;
use super::{Button, Look, Noun, TestId, button};
use crate::style::VD_POPOVER_TITLE;
use crate::style::{VD_GOTO_POPOVER, VD_PAGEINPUT_IS_INVALID, VD_POPOVER, VD_POPOVER_ROW, VD_POPOVER_ROW_INPUT};

/// What the popover holds between frames; a new one is a newly opened popover.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GoToState {
    /// The typed text, `None` until the first frame.
    text: Option<String>,
    focused: bool,
    rejected_at: Option<f64>,
}

impl GoToState {
    pub fn text(&self) -> &str {
        self.text.as_deref().unwrap_or_default()
    }
}

/// Shows the popover at the top centre of the window. `submit` gets the text and says whether it names a target.
/// Returns true when the popover is done (a valid target, or Escape).
pub fn go_to_popover(
    ctx: &Context,
    look: Look,
    state: &mut GoToState,
    noun: Noun,
    initial: &str,
    submit: &mut dyn FnMut(&str) -> bool,
) -> bool {
    // `top: 8px`, centred
    let top = px(VD_GOTO_POPOVER.decls.iter().find_map(|decl| match decl {
        crate::style::Decl::Top(length) => Some(*length),
        _ => None,
    }));
    // Above the page, below the dialogs
    let area = Area::new(eframe::egui::Id::unique("goto-popover"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, top))
        // It appears at once, as in the sheet
        .fade_in(false);
    area.show(ctx, |ui| goto_card(ui, look, state, noun, initial, submit)).inner
}

/// The box: title, then the field and Go.
fn goto_card(
    ui: &mut Ui,
    look: Look,
    state: &mut GoToState,
    noun: Noun,
    initial: &str,
    submit: &mut dyn FnMut(&str) -> bool,
) -> bool {
    // The box: padding, title, its margin, then the row
    let title = t(&format!("ui.goto.{}", noun.word()), &[]);
    let [pad_top, pad_right, pad_bottom, pad_left] = VD_POPOVER.padding().unwrap_or_default();
    let edge = border(look, &VD_POPOVER).width;
    let width = px(VD_POPOVER.width());
    let color = ink(look, &VD_POPOVER);
    let heading = paint::line(ui, &title, font_of(&VD_POPOVER_TITLE), color);
    let below = VD_POPOVER_TITLE.decls.iter().find_map(|decl| match decl {
        crate::style::Decl::MarginBottom(length) => Some(px(Some(*length))),
        _ => None,
    });
    let below = below.unwrap_or(0.0);
    let row = px(Some(crate::style::Len::Px(crate::style::VD_BTN.height().map_or(0.0, |h| px(Some(h))))));
    // The row is as tall as the button
    let height = 2.0 * edge + pad_top + heading.size().y + below + row + pad_bottom;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    paint::card(ui.painter(), look, rect, &VD_POPOVER);
    paint::mark(ui, rect, ui.scope_id().with("goto"), &TestId::from("goto-popover"), accesskit::Role::Dialog, &title);
    // The title first
    let start = rect.min + Vec2::new(edge + pad_left, edge + pad_top);
    let row_top = start.y + heading.size().y + below;
    ui.painter().galley(start, heading, color);
    // The button takes its own width at the right; the field gets the rest
    let go = t("ui.goto.go", &[]);
    let inner = width - 2.0 * edge - pad_left - pad_right;
    let go_label = paint::line(ui, &go, font_of(&crate::style::VD_BTN), color);
    let [_, button_right, _, button_left] = crate::style::VD_BTN.padding().unwrap_or_default();
    let go_width = go_label.size().x + button_left + button_right + 2.0 * edge;
    // The field fills what the button leaves
    let field_width = inner - go_width - paint::gap(&VD_POPOVER_ROW);
    let field_height = px(VD_POPOVER_ROW_INPUT.height());
    let (invalid, offset) = rejection(ui, look, &mut state.rejected_at);
    let mut stroke = border(look, &VD_POPOVER_ROW_INPUT);
    if invalid {
        stroke.color = paint::color(look, VD_PAGEINPUT_IS_INVALID.border_color());
    }
    let placeholder = t(&format!("ui.goto.{}-placeholder", noun.word()), &[]);
    let [_, _, _, padding] = VD_POPOVER_ROW_INPUT.padding().unwrap_or_default();
    let field = Field {
        look,
        test_id: TestId::from("goto-input"),
        name: noun.word(),
        placeholder: &placeholder,
        style: font_of(&VD_POPOVER_ROW_INPUT),
        align: if invalid { Align::Center } else { Align::Min },
        padding,
        radius: paint::radius(&VD_POPOVER_ROW_INPUT),
        fill: fill(look, &VD_POPOVER_ROW_INPUT),
        ink: ink(look, &VD_POPOVER_ROW_INPUT),
        stroke,
        invalid,
    };
    // The row is as tall as the button; the field stretches to it as a flex item with a set height does not
    let at = eframe::egui::Pos2::new(start.x + offset, row_top);
    let field_rect = eframe::egui::Rect::from_min_size(at, Vec2::new(field_width, field_height));
    // The first frame takes the current target
    let text = state.text.get_or_insert_with(|| initial.to_owned());
    let id = ui.scope_id().with("goto-input");
    let response = field.show(ui, field_rect, id, text);
    if !state.focused {
        state.focused = focus_and_select(ui, &response, text);
    }
    // Go sits at the right of the row
    let button_at = eframe::egui::Pos2::new(start.x + field_width + paint::gap(&VD_POPOVER_ROW), row_top);
    let button_rect = eframe::egui::Rect::from_min_size(button_at, Vec2::new(go_width, row));
    let mut child = ui.new_child(eframe::egui::UiBuilder::new().max_rect(button_rect));
    let props = Button { label: &go, primary: true, disabled: false };
    let go_clicked = button(&mut child, look, "goto-submit", props).clicked();
    // Enter in the field and Go do the same
    let entered = response.has_focus() && take_enter(ui);
    // Escape closes the popover wherever the focus is inside the window
    if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
        return true;
    }
    if !(entered || go_clicked) {
        return false;
    }
    let text = state.text.get_or_insert_default();
    if submit(text) {
        return true;
    }
    // A bad target shakes and empties the field
    text.clear();
    state.rejected_at = Some(ui.input(|input| input.time));
    ui.ctx().request_repaint();
    false
}
