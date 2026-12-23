//! A trigger plus a floating panel that closes on an outside press or Escape. Port of `$SRC` `components/popover.tsx`;
//! `egui` keeps the open panel, and it keeps only one at a time.

use eframe::egui::{Frame, Popup, PopupCloseBehavior, RectAlign, Response, Ui};

use crate::style::{Decl, Len, VD_POP};

/// Shows `content` under `trigger` while it is open: a click on the trigger opens and closes it. `content` closes it
/// with `ui.close()`. Right-aligned unless `align_left`. Returns the value of `content` while open.
pub fn popover<R>(trigger: &Response, align_left: bool, content: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    // Interface only: the body comes with the implementation
    todo!()
}
