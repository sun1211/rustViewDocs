//! The 4 px loading bar with the brand gradient (design "LoadingBar"). Port of `$SRC` `bars.tsx` `LoadingBar`.

use eframe::egui::{Color32, Mesh, Response, Sense, Shape, Ui, Vec2, accesskit, pos2};
use vd_kernel::i18n::t;

use super::paint::{self, px};
use super::{Look, TestId};
use crate::style::{Decl, Len, VD_PROGRESS, VD_PROGRESS_I};
use crate::theme::BRAND_GRADIENT;

/// Columns of the gradient mesh.
const COLUMNS: u16 = 32;

/// The share of the bar that is filled, in percent: the rounded value up to 100, or the fixed share of an unknown one.
pub fn progress_percent(value: Option<f32>) -> f32 {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The colour of the gradient at `share` of the way along it.
fn gradient_at(look: Look, share: f32) -> Color32 {
    // Interface only: the body comes with the implementation
    todo!()
}

/// A straight mix of two colours.
fn lerp(a: Color32, b: Color32, mix: f32) -> Color32 {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Draws the bar across the available width.
pub fn loading_bar(ui: &mut Ui, look: Look, value: Option<f32>) -> Response {
    // Interface only: the body comes with the implementation
    todo!()
}
