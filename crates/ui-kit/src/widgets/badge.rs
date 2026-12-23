//! ViewOnlyBadge (design "ViewOnlyBadge"): the file name always carries "View only". Port of `$SRC`
//! `components/view-only-badge.tsx`.

use eframe::egui::{Pos2, Rect, Response, Sense, Ui, Vec2, accesskit};
use vd_kernel::i18n::t;

use super::paint::{self, font_of, ink, px};
use super::{Look, TestId, tooltip};
use crate::icons::{self, IconName};
use crate::style::{VD_BADGE, VD_BADGE_ICON};

/// Draws the grey pill with the eye; its tooltip says why there is no edit or save.
pub fn view_only_badge(ui: &mut Ui, look: Look) -> Response {
    // Interface only: the body comes with the implementation
    todo!()
}
