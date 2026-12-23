//! ZoomControl and FitDropdown (design "ZoomControl", "FitDropdown"). Port of `$SRC` `components/zoom-controls.tsx`.

use eframe::egui::{Popup, Pos2, Rect, Response, Sense, Ui, Vec2, accesskit};
use vd_kernel::i18n::t;
use vd_viewer_model::fit::FitMode;

use super::paint::{self, corners, fill, font_of, ink, px};
use super::{Choice, IconButton, Look, TestId, choice_menu, icon_button, popover};
use crate::icons::{self, IconName};
use crate::style::{VD_SELECT, VD_SELECT_HOVER, VD_SELECT_ICON, VD_SELECT_IS_EXPANDED, VD_ZOOM};

/// Zoom presets of the dropdown, in percent.
const ZOOM_PRESET_PERCENTS: [u16; 7] = [50, 75, 100, 125, 150, 200, 300];
/// A preset is checked when the zoom is nearer to it than this many thousandths.
const CHECKED_WITHIN_PERMILLE: u16 = 5;

/// What the control asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZoomEvent {
    In,
    Out,
    /// A fixed zoom as a fraction (actual size is 1).
    Zoom(f64),
    Fit(FitMode),
}

/// What the control shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoomControl<'a> {
    pub zoom: f64,
    pub fit: FitMode,
    /// The text of the dropdown button ("100%" or "Fit width").
    pub label: &'a str,
    /// Tablet widths add the fit options to the dropdown.
    pub merge_fit: bool,
}

/// One entry of the dropdown.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoomChoice {
    pub id: String,
    pub label: String,
    pub checked: bool,
    pub event: ZoomEvent,
}

/// Fit width, fit page and actual size as menu entries.
pub fn fit_choices(fit: FitMode) -> Vec<ZoomChoice> {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The entries of the zoom dropdown: the presets and, when merged, the fit options.
pub fn zoom_choices(zoom: f64, fit: FitMode, merge_fit: bool) -> Vec<ZoomChoice> {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The button that opens a dropdown: a label and a chevron.
fn select_trigger(ui: &mut Ui, look: Look, test_id: TestId, label: &str, name: &str) -> Response {
    // Interface only: the body comes with the implementation
    todo!()
}

/// The dropdown panel of a trigger; a choice closes it.
fn choice_popover(look: Look, trigger: &Response, choices: &[ZoomChoice]) -> Option<ZoomEvent> {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Zoom out, the percentage dropdown, zoom in.
pub fn zoom_control(ui: &mut Ui, look: Look, props: ZoomControl<'_>) -> Option<ZoomEvent> {
    // Interface only: the body comes with the implementation
    todo!()
}

/// Fit width, fit page or actual size (Word and PowerPoint only).
pub fn fit_dropdown(ui: &mut Ui, look: Look, fit: FitMode) -> Option<ZoomEvent> {
    // Interface only: the body comes with the implementation
    todo!()
}
