//! Text button and icon button (port of `$SRC` `components/button.tsx` and `icon-button.tsx`).

use eframe::egui::accesskit::{HasPopup, Role, Toggled};
use eframe::egui::{Frame, Painter, Popup, PopupKind, Rect, RectAlign, Response, Sense, Ui, Vec2, vec2};

use super::css::Css;
use super::draw::{control, describe, fade, in_row, layout_line, note, paint_box, paint_focus_ring, paint_text};
use super::{Look, TestId};
use crate::icons::{IconName, paint};
use crate::style::app::{ICON_INLINE, VD_BTN_DISABLED};
use crate::style::{
    VD_BTN, VD_BTN_HOVER, VD_BTN_IS_PRIMARY, VD_BTN_IS_PRIMARY_HOVER, VD_ICON, VD_ICONBTN, VD_ICONBTN_ACTIVE,
    VD_ICONBTN_DISABLED, VD_ICONBTN_HOVER, VD_ICONBTN_IS_ACTIVE, VD_TIP, VD_TIP_KBD,
};
use crate::theme::{MS_PER_S, OPAQUE, TOOLTIP_DELAY_MS};

/// A text button. A dialog has one primary button.
#[derive(Debug, Clone)]
pub struct Button {
    pub test_id: TestId,
    pub label: String,
    pub primary: bool,
    pub enabled: bool,
}

/// The rules of a button in its present state.
fn button_css(button: &Button, hovered: bool) -> Css {
    // The hover fill of a plain button does not apply to a primary one
    let hovered = hovered && button.enabled;
    Css::new(&[&VD_BTN])
        .when(hovered, &VD_BTN_HOVER)
        .when(button.primary, &VD_BTN_IS_PRIMARY)
        .when(button.primary && hovered, &VD_BTN_IS_PRIMARY_HOVER)
        .when(!button.enabled, &VD_BTN_DISABLED)
}

/// How wide a button is, for a row that is aligned to the right.
pub(super) fn button_width(ui: &Ui, look: Look, label: &str) -> f32 {
    let css = Css::new(&[&VD_BTN]);
    layout_line(ui, &css, look, label).size().x + css.inset().sum().x
}

/// A secondary or primary text button; `clicked()` of the answer tells a click, Enter or Space.
pub fn render_button(ui: &mut Ui, look: Look, button: &Button) -> Response {
    render_button_as(ui, look, button, None, Css::new(&[&VD_BTN]).height())
}

/// The same with an icon before the label, in a height of its own.
pub(super) fn render_button_as(
    ui: &mut Ui,
    look: Look,
    button: &Button,
    icon: Option<IconName>,
    height: f32,
) -> Response {
    let icon_room = icon.map_or(0.0, |_| ICON_INLINE + Css::new(&[&VD_BTN]).gap());
    let size = vec2(button_width(ui, look, &button.label) + icon_room, height);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    // The whole box is the target
    let response = control(ui, rect, &button.test_id, Role::Button, &button.label, button.enabled);
    // Drawn after the pointer is known, so the hover fill is of this frame
    let css = button_css(button, response.hovered());
    let mut painter = ui.painter().clone();
    painter.multiply_opacity(css.opacity());
    paint_box(&painter, rect, &css, look);
    // Icon and label stand in the middle, as one
    let galley = layout_line(ui, &css, look, &button.label);
    let left = rect.center().x - (galley.size().x + icon_room) / 2.0;
    if let Some(icon) = icon {
        render_button_icon(&painter, look, in_row(rect, left, Vec2::splat(ICON_INLINE)), &css, icon);
    }
    paint_text(&painter, in_row(rect, left + icon_room, galley.size()).min, galley);
    paint_focus_ring(ui, &response, &css, look);
    response
}

fn render_button_icon(painter: &Painter, look: Look, rect: Rect, css: &Css, icon: IconName) {
    paint(painter, rect, ICON_INLINE, css.ink(look), icon);
}

/// The only toolbar control. `label` is its accessible name and its tooltip.
#[derive(Debug, Clone)]
pub struct IconButton {
    pub test_id: TestId,
    pub icon: IconName,
    pub label: String,
    pub shortcut: Option<&'static str>,
    /// Some for a tool that is on or off, None for a plain action.
    pub active: Option<bool>,
    pub enabled: bool,
    /// Some for a button that opens a menu: whether the menu is open.
    pub expanded: Option<bool>,
}

impl IconButton {
    /// A plain action that can be used.
    pub fn new(test_id: impl Into<TestId>, icon: IconName, label: String) -> Self {
        Self { test_id: test_id.into(), icon, label, shortcut: None, active: None, enabled: true, expanded: None }
    }

    /// The same with its shortcut.
    pub fn shortcut(self, shortcut: &'static str) -> Self {
        Self { shortcut: Some(shortcut), ..self }
    }
}

/// The rules of an icon button in its present state.
fn icon_button_css(button: &IconButton, hovered: bool, pressed: bool) -> Css {
    // The order of the stylesheet: the tint of an active tool stays under the pointer
    Css::new(&[&VD_ICONBTN])
        .when(hovered && button.enabled, &VD_ICONBTN_HOVER)
        .when(pressed, &VD_ICONBTN_ACTIVE)
        .when(button.active == Some(true), &VD_ICONBTN_IS_ACTIVE)
        .when(!button.enabled, &VD_ICONBTN_DISABLED)
}

/// How much of the fill is seen: all of it in a lasting state, else as far as the hover has faded in.
fn fill_strength(held: bool, shown: f32) -> f32 {
    if held { OPAQUE } else { shown }
}

/// A square icon button with a tooltip.
pub fn render_icon_button(ui: &mut Ui, look: Look, button: &IconButton) -> Response {
    render_icon_button_on(ui, look, button, None)
}

/// Where an icon button stands when it is not in a bar: the box behind it, its fill under the pointer and its ink.
pub(super) struct IconButtonPlace {
    pub css: Css,
    pub hover: Css,
    pub icon: f32,
}

/// An icon button in a place with colours of its own.
pub(super) fn render_icon_button_on(
    ui: &mut Ui,
    look: Look,
    button: &IconButton,
    place: Option<&IconButtonPlace>,
) -> Response {
    let (rect, _) = ui.allocate_exact_size(Css::new(&[&VD_ICONBTN]).size(), Sense::hover());
    let response = control(ui, rect, &button.test_id, Role::Button, &button.label, button.enabled);
    describe_icon_button(ui, &response, button);
    let pressed = response.is_pointer_button_down_on();
    let css = icon_button_css(button, response.hovered(), pressed);
    // A disabled button is dimmed as a whole
    let mut painter = ui.painter().clone();
    painter.multiply_opacity(css.opacity());
    // The hover fill fades; the fills of a state are there at once
    let shown = fade(ui, look, response.id.with("hover"), response.hovered());
    let strength = fill_strength(pressed || button.active == Some(true), shown);
    let resting = icon_button_css(button, true, pressed);
    let hover = place.map_or(resting.fill(look), |place| place.hover.fill(look));
    // The box of its own lies below the hover fill
    if let Some(place) = place {
        render_place(&painter, look, rect, place);
    }
    let radius = place.map_or(css.radius(rect.height()), |place| place.css.radius(rect.height()));
    painter.rect_filled(rect, radius, hover.gamma_multiply(strength));
    // Icon and ring lie on the fill
    let size = place.map_or(Css::new(&[&VD_ICON]).width(), |place| place.icon);
    let ink = place.map_or(css.ink(look), |place| place.css.ink(look));
    paint(&painter, rect, size, ink, button.icon);
    paint_focus_ring(ui, &response, &css, look);
    if tooltip_is_due(ui, &response) {
        render_tooltip(look, &response, &button.label, button.shortcut);
    }
    response
}

fn render_place(painter: &Painter, look: Look, rect: Rect, place: &IconButtonPlace) {
    paint_box(painter, rect, &place.css, look);
}

/// Shortcut, toggle state and menu of an icon button for assistive technology.
fn describe_icon_button(ui: &Ui, response: &Response, button: &IconButton) {
    describe(ui, response.id, |node| {
        // A property a button does not have stays unset, so it is not read out
        if let Some(shortcut) = button.shortcut {
            node.set_keyboard_shortcut(shortcut);
        }
        // Only toggles have a pressed state
        if let Some(active) = button.active {
            node.set_toggled(Toggled::from(active));
        }
        if let Some(expanded) = button.expanded {
            node.set_has_popup(HasPopup::Menu);
            node.set_expanded(expanded);
        }
    });
}

/// Whether the pointer or the keyboard focus has rested on a control for the tooltip delay.
pub(super) fn tooltip_is_due(ui: &Ui, response: &Response) -> bool {
    let id = response.id.with("tooltip-since");
    let now = ui.input(|input| input.time);
    // Leaving starts the wait again; so does a press, which means the control was found
    let rests = response.hovered() || response.has_focus();
    if !rests || response.is_pointer_button_down_on() {
        ui.data_mut(|data| data.remove::<f64>(id));
        return false;
    }
    let since = ui.data_mut(|data| *data.get_temp_mut_or(id, now));
    let left = f64::from(TOOLTIP_DELAY_MS) / MS_PER_S - (now - since);
    // Nothing else would draw a frame when the wait is over
    if left > 0.0 {
        ui.ctx().request_repaint_after_secs(left as f32);
    }
    left <= 0.0
}

/// The name, and the shortcut after it, under a control.
pub(super) fn render_tooltip(look: Look, anchor: &Response, label: &str, shortcut: Option<&str>) {
    let tip = Css::new(&[&VD_TIP]);
    // `kbd` inherits the font of the tooltip and is a little lighter
    let kbd = Css::new(&[&VD_TIP, &VD_TIP_KBD]);
    let id = anchor.id.with("tooltip");
    Popup::from_response(anchor)
        .id(id)
        .kind(PopupKind::Tooltip)
        .open(true)
        .align(RectAlign::BOTTOM)
        .gap(super::css::px(VD_TIP.top()))
        .sense(Sense::hover())
        .frame(Frame::NONE)
        .show(|ui| {
            ui.multiply_opacity(fade(ui, look, id, true));
            let name = layout_line(ui, &tip, look, label);
            let keys = layout_line(ui, &tip, look, shortcut.unwrap_or_default());
            // Without a shortcut there is no gap for it either
            let gap = shortcut.map_or(0.0, |_| kbd.margin_left());
            // One line: the name, the gap, the keys
            let inset = tip.inset();
            let content = vec2(name.size().x + gap + keys.size().x, name.size().y);
            let (rect, _) = ui.allocate_exact_size(content + inset.sum(), Sense::hover());
            paint_box(ui.painter(), rect, &tip, look);
            let row = rect - inset;
            paint_text(ui.painter(), row.min, name);
            let mut painter = ui.painter().clone();
            painter.multiply_opacity(kbd.opacity());
            paint_text(&painter, in_row(row, row.right() - keys.size().x, keys.size()).min, keys);
            // Read out as one text
            let text = [Some(label), shortcut].into_iter().flatten().collect::<Vec<_>>().join(" ");
            note(ui, rect, &TestId::from("tooltip"), Role::Tooltip, &text);
        });
}
