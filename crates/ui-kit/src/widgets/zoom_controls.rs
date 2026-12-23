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
    // The labels come from the catalog
    let choice =
        |id: &str, key: &str, checked, event| ZoomChoice { id: id.to_owned(), label: t(key, &[]), checked, event };
    // Actual size is an action, not a mode, so it is never checked
    vec![
        choice("fit-width", "ui.fit.width", fit == FitMode::Width, ZoomEvent::Fit(FitMode::Width)),
        choice("fit-page", "ui.fit.page", fit == FitMode::Page, ZoomEvent::Fit(FitMode::Page)),
        choice("actual", "ui.zoom.actual", false, ZoomEvent::Zoom(f64::from(1_u8))),
    ]
}

/// The entries of the zoom dropdown: the presets and, when merged, the fit options.
pub fn zoom_choices(zoom: f64, fit: FitMode, merge_fit: bool) -> Vec<ZoomChoice> {
    let presets = ZOOM_PRESET_PERCENTS.map(|percent| {
        let value = f64::from(percent) / f64::from(100_u8);
        // A preset is checked only when the zoom is fixed and equal to it
        let within = f64::from(CHECKED_WITHIN_PERMILLE) / f64::from(1000_u16);
        let checked = fit == FitMode::None && (zoom - value).abs() < within;
        // `String(value)` of the fraction: "0.5", "1", "1.25"
        ZoomChoice { id: format!("zoom-{value}"), label: format!("{percent}%"), checked, event: ZoomEvent::Zoom(value) }
    });
    let mut choices = presets.to_vec();
    if merge_fit {
        choices.extend(fit_choices(fit));
    }
    choices
}

/// The button that opens a dropdown: a label and a chevron.
fn select_trigger(ui: &mut Ui, look: Look, test_id: TestId, label: &str, name: &str) -> Response {
    // Text, gap and chevron between the paddings
    let color = ink(look, &VD_SELECT);
    let text = paint::line(ui, label, font_of(&VD_SELECT), color);
    let [_, right, _, left] = VD_SELECT.padding().unwrap_or_default();
    let glyph = px(VD_SELECT_ICON.width());
    let width = left + text.size().x + paint::gap(&VD_SELECT) + glyph + right;
    let sense = if ui.is_enabled() { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, px(VD_SELECT.height())), sense);
    // Hover and an open menu both tint the button
    let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    let corner = paint::radius(&VD_SELECT);
    let body = if open {
        fill(look, &VD_SELECT_IS_EXPANDED)
    } else if response.hovered() {
        fill(look, &VD_SELECT_HOVER)
    } else {
        fill(look, &VD_SELECT)
    };
    ui.painter().rect_filled(rect, corners(corner, rect.height()), body);
    // The label, then the chevron
    let text_width = text.size().x;
    ui.painter().galley(Pos2::new(rect.min.x + left, rect.center().y - text.size().y / 2.0), text, color);
    let at = Pos2::new(rect.min.x + left + text_width + paint::gap(&VD_SELECT), rect.center().y - glyph / 2.0);
    let chevron = Rect::from_min_size(at, Vec2::splat(glyph));
    icons::paint(ui.painter(), chevron, glyph, ink(look, &VD_SELECT_ICON), IconName::Down);
    // Ring and node come last
    paint::focus_ring(ui, look, &response, corner);
    paint::describe(&response, &test_id, accesskit::Role::Button, name, |node| {
        node.set_has_popup(accesskit::HasPopup::Menu);
        node.set_expanded(open);
        node.set_value(label);
    });
    response
}

/// The dropdown panel of a trigger; a choice closes it.
fn choice_popover(look: Look, trigger: &Response, choices: &[ZoomChoice]) -> Option<ZoomEvent> {
    // The list opens at the left edge of its trigger
    popover(trigger, true, |ui| {
        let rows: Vec<Choice<'_>> =
            choices.iter().map(|c| Choice { id: &c.id, label: &c.label, checked: c.checked }).collect();
        // Choosing applies and closes
        let index = choice_menu(ui, look, &rows)?;
        ui.close();
        choices.get(index).map(|c| c.event)
    })
    .flatten()
}

/// Zoom out, the percentage dropdown, zoom in.
pub fn zoom_control(ui: &mut Ui, look: Look, props: ZoomControl<'_>) -> Option<ZoomEvent> {
    let mut event = None;
    // Buttons step through the same zoom steps as the keyboard
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = paint::gap(&VD_ZOOM);
        let out = t("ui.zoom.out", &[]);
        let minus = IconButton { shortcut: Some("Ctrl –"), ..IconButton::new(IconName::Minus, &out) };
        if icon_button(ui, look, "zoom-out", minus).clicked() {
            event = Some(ZoomEvent::Out);
        }
        // The dropdown applies a choice and closes
        let name = t("ui.zoom.level", &[]);
        let trigger = select_trigger(ui, look, TestId::from("zoom-level"), props.label, &name);
        let choices = zoom_choices(props.zoom, props.fit, props.merge_fit);
        event = choice_popover(look, &trigger, &choices).or(event);
        // Zoom in closes the group
        let zoom_in = t("ui.zoom.in", &[]);
        let plus = IconButton { shortcut: Some("Ctrl +"), ..IconButton::new(IconName::Plus, &zoom_in) };
        if icon_button(ui, look, "zoom-in", plus).clicked() {
            event = Some(ZoomEvent::In);
        }
    });
    event
}

/// Fit width, fit page or actual size (Word and PowerPoint only).
pub fn fit_dropdown(ui: &mut Ui, look: Look, fit: FitMode) -> Option<ZoomEvent> {
    let label = t("ui.fit.label", &[]);
    let trigger = select_trigger(ui, look, TestId::from("fit-dropdown"), &label, &label);
    choice_popover(look, &trigger, &fit_choices(fit))
}
