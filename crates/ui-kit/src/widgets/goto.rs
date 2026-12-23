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
        // Interface only: the body comes with the implementation
        todo!()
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
    // Interface only: the body comes with the implementation
    todo!()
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
    // Interface only: the body comes with the implementation
    todo!()
}
