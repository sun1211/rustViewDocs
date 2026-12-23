//! A trigger plus a floating panel that closes on an outside press or Escape. Port of `$SRC` `components/popover.tsx`;
//! `egui` keeps the open panel, and it keeps only one at a time.

use eframe::egui::{Frame, Popup, PopupCloseBehavior, RectAlign, Response, Ui};

use crate::style::{Decl, Len, VD_POP};

/// Shows `content` under `trigger` while it is open: a click on the trigger opens and closes it. `content` closes it
/// with `ui.close()`. Right-aligned unless `align_left`. Returns the value of `content` while open.
pub fn popover<R>(trigger: &Response, align_left: bool, content: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    // The `top: calc(100% + 4px)` of `.vd-pop`
    let below = VD_POP.decls.iter().find_map(|decl| match decl {
        Decl::Top(Len::Offset { px, .. }) => Some(*px),
        _ => None,
    });
    let align = if align_left { RectAlign::BOTTOM_START } else { RectAlign::BOTTOM_END };
    // The panel draws its own box, so the popup adds none
    Popup::from_toggle_button_response(trigger)
        .align(align)
        .gap(below.unwrap_or(0.0))
        .frame(Frame::NONE)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(content)
        .map(|shown| shown.inner)
}
