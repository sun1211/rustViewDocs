//! Zoom control and fit menu (port of `$SRC` `components/zoom-controls.tsx`).

use eframe::egui::Ui;
use vd_kernel::i18n::t;
use vd_viewer_model::fit::FitMode;

use super::css::Css;
use super::draw::row;
use super::menu::{Choice, close_popover, render_choice_menu, render_popover, render_select};
use super::{IconButton, Look, TestId, render_icon_button};
use crate::icons::IconName;
use crate::style::VD_ICONBTN;

/// The zoom presets of the menu, in percent.
pub const ZOOM_PRESETS: [u32; 7] = [50, 75, 100, 125, 150, 200, 300];
/// Percent of zoom 1.
const WHOLE: u32 = 100;

/// The zoom of a percentage.
fn zoom_of(percent: u32) -> f64 {
    f64::from(percent) / f64::from(WHOLE)
}

/// What the user did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZoomEvent {
    In,
    Out,
    /// A zoom, 1 for the actual size
    Zoom(f64),
    Fit(FitMode),
}

/// The zoom as it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Zoom {
    pub zoom: f64,
    pub fit: FitMode,
    /// "100%" or "Fit width"
    pub label: String,
    /// Tablet widths have the fit choices in this menu.
    pub merge_fit: bool,
}

/// The presets, then on tablet widths the fit choices.
pub fn zoom_choices(zoom: &Zoom) -> Vec<Choice<ZoomEvent>> {
    // A preset is chosen only while the zoom is fixed and equal to it
    let fixed = zoom.fit == FitMode::None;
    let is_now = |percent: u32| fixed && (zoom.zoom * f64::from(WHOLE)).round() == f64::from(percent);
    let presets = ZOOM_PRESETS.into_iter().map(|percent| {
        let value = zoom_of(percent);
        let (id, label) = (format!("zoom-{value}"), format!("{percent}%"));
        Choice { id, label, checked: is_now(percent), value: ZoomEvent::Zoom(value) }
    });
    // A tablet has no room for a menu of their own
    let fit = if zoom.merge_fit { fit_choices(zoom.fit) } else { Vec::new() };
    presets.chain(fit).collect()
}

/// Fit width, fit page and actual size. The last is an action and not a mode, so it is never the chosen one.
pub fn fit_choices(fit: FitMode) -> Vec<Choice<ZoomEvent>> {
    // A mode is chosen while it holds
    let mode = |id: &str, key: &str, mode: FitMode| Choice {
        id: id.to_owned(),
        label: t(key, &[]),
        checked: fit == mode,
        value: ZoomEvent::Fit(mode),
    };
    // The same as the preset of 100%
    let actual = zoom_of(WHOLE);
    vec![
        // In the order of `$SRC`
        mode("fit-width", "ui.fit.width", FitMode::Width),
        mode("fit-page", "ui.fit.page", FitMode::Page),
        Choice {
            id: "actual".to_owned(),
            label: t("ui.zoom.actual", &[]),
            checked: false,
            value: ZoomEvent::Zoom(actual),
        },
    ]
}

/// Zoom out, the menu of values, zoom in.
pub fn render_zoom(ui: &mut Ui, look: Look, zoom: &Zoom, out: &mut Vec<ZoomEvent>) {
    // As high as its buttons, or it would sink in a centred row
    let height = Css::new(&[&VD_ICONBTN]).height();
    row(ui, height, 0.0, |ui| {
        // The three stand close together, as one control
        let less = IconButton::new("zoom-out", IconName::Minus, t("ui.zoom.out", &[])).shortcut("Ctrl –");
        if render_icon_button(ui, look, &less).clicked() {
            out.push(ZoomEvent::Out);
        }
        // The menu may report a preset or a fit
        let level = TestId::from("zoom-level");
        render_choices(ui, look, &level, &zoom.label, &t("ui.zoom.level", &[]), &zoom_choices(zoom), out);
        let more = IconButton::new("zoom-in", IconName::Plus, t("ui.zoom.in", &[])).shortcut("Ctrl +");
        if render_icon_button(ui, look, &more).clicked() {
            out.push(ZoomEvent::In);
        }
    });
}

/// Fit width, fit page and actual size on their own, for wide layouts.
pub fn render_fit_dropdown(ui: &mut Ui, look: Look, fit: FitMode, out: &mut Vec<ZoomEvent>) {
    let label = t("ui.fit.label", &[]);
    render_choices(ui, look, &TestId::from("fit-dropdown"), &label, &label, &fit_choices(fit), out);
}

/// A trigger with its menu; choosing a value closes the menu.
fn render_choices(
    ui: &mut Ui,
    look: Look,
    test_id: &TestId,
    label: &str,
    name: &str,
    choices: &[Choice<ZoomEvent>],
    out: &mut Vec<ZoomEvent>,
) {
    // Trigger and menu have test ids of their own
    let trigger = render_select(ui, look, test_id, label, name);
    let menu = TestId::from(format!("{}-menu", test_id.as_str()));
    let chosen = render_popover(&trigger, test_id, true, |ui| render_choice_menu(ui, look, &menu, choices)).flatten();
    out.extend(chosen.inspect(|_| close_popover(ui.ctx(), test_id)));
}
