//! IconButton and its tooltip (design "IconButton"): the only toolbar control. Port of `$SRC`
//! `components/icon-button.tsx` and of the `.vd-tip` rules.

use eframe::egui::{Align2, Area, Id, Order, Rect, Response, Sense, Ui, Vec2, accesskit};

use super::paint::{self, corners, fill, ink, px};
use super::{Look, TestId};
use crate::icons::{self, IconName};
use crate::style::{
    Decl, Len, VD_ICONBTN, VD_ICONBTN_ACTIVE, VD_ICONBTN_DISABLED, VD_ICONBTN_HOVER, VD_ICONBTN_IS_ACTIVE, VD_TIP,
    VD_TIP_KBD, VD_TIPWRAP_HOVER_TIP,
};
use crate::theme;

/// What an icon button shows. `label` is the accessible name and the tooltip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconButton<'a> {
    pub icon: IconName,
    pub label: &'a str,
    pub shortcut: Option<&'a str>,
    /// Toggle tools only: pressed or not.
    pub active: Option<bool>,
    pub disabled: bool,
    /// A button that opens a menu: whether the menu is open.
    pub menu_open: Option<bool>,
}

impl<'a> IconButton<'a> {
    /// A plain action.
    pub const fn new(icon: IconName, label: &'a str) -> Self {
        Self { icon, label, shortcut: None, active: None, disabled: false, menu_open: None }
    }
}

/// Draws an icon button with its tooltip.
pub fn icon_button(ui: &mut Ui, look: Look, test_id: impl Into<TestId>, props: IconButton<'_>) -> Response {
    // Disabled by the caller or by the surrounding area
    let enabled = ui.is_enabled() && !props.disabled;
    // A square of the control size
    let size = Vec2::new(px(VD_ICONBTN.width()), px(VD_ICONBTN.height()));
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut response) = ui.allocate_exact_size(size, sense);
    response.flags.set(eframe::egui::response::Flags::ENABLED, enabled);
    let active = props.active == Some(true);
    // Later rules of the sheet win: pressed over hover, the accent tint of an active tool over both
    let hovered = ui.rect_contains_pointer(rect);
    let state = if active {
        Some(&VD_ICONBTN_IS_ACTIVE)
    } else if response.is_pointer_button_down_on() && enabled {
        Some(&VD_ICONBTN_ACTIVE)
    } else if hovered {
        Some(&VD_ICONBTN_HOVER)
    } else {
        None
    };
    let body = state.map_or(fill(look, &VD_ICONBTN), |rule| fill(look, rule));
    // The glyph colour follows the same states
    let glyph = if active {
        ink(look, &VD_ICONBTN_IS_ACTIVE)
    } else if hovered {
        ink(look, &VD_ICONBTN_HOVER)
    } else {
        ink(look, &VD_ICONBTN)
    };
    // A disabled button is drawn faint
    let mut painter = ui.painter().clone();
    if !enabled {
        painter.set_opacity(paint::opacity(&VD_ICONBTN_DISABLED));
    }
    painter.rect_filled(rect, corners(paint::radius(&VD_ICONBTN), rect.height()), body);
    icons::paint(&painter, rect, theme::ICON, glyph, props.icon);
    paint::focus_ring(ui, look, &response, paint::radius(&VD_ICONBTN));
    paint::describe(&response, &test_id.into(), accesskit::Role::Button, props.label, |node| {
        // Toggles expose their state, menu buttons their popup
        if let Some(pressed) = props.active {
            node.set_toggled(if pressed { accesskit::Toggled::True } else { accesskit::Toggled::False });
        }
        if let Some(open) = props.menu_open {
            node.set_has_popup(accesskit::HasPopup::Menu);
            node.set_expanded(open);
        }
        if let Some(shortcut) = props.shortcut {
            node.set_keyboard_shortcut(shortcut);
        }
    });
    tooltip(ui, look, &response, props.label, props.shortcut);
    response
}

/// The delay and the fade of the tooltip, in seconds.
fn tip_timing() -> (f64, f64) {
    // The delay is on the hover rule
    let delay = VD_TIPWRAP_HOVER_TIP.decls.iter().find_map(|decl| match decl {
        Decl::TransitionDelayMs(ms) => Some(*ms),
        _ => None,
    });
    // The fade is the transition of the bubble
    let fade = VD_TIP.decls.iter().find_map(|decl| match decl {
        Decl::Transition { ms, .. } => Some(*ms),
        _ => None,
    });
    let seconds = |ms: Option<u32>| std::time::Duration::from_millis(u64::from(ms.unwrap_or(0))).as_secs_f64();
    (seconds(delay), seconds(fade))
}

/// Shows `name` (and the shortcut) under a widget once the pointer or the focus has stayed on it for 500 ms.
pub fn tooltip(ui: &Ui, look: Look, response: &Response, name: &str, shortcut: Option<&str>) {
    let since_id = response.id.with("tip-since");
    // A disabled button still explains itself, as the wrapper of `$SRC` does
    let on = response.contains_pointer() || response.has_focus();
    if !on {
        ui.ctx().data_mut(|data| data.remove::<f64>(since_id));
        return;
    }
    let now = ui.input(|input| input.time);
    // The first frame on the widget starts the clock
    let since = ui.ctx().data_mut(|data| *data.get_temp_mut_or(since_id, now));
    let (delay, fade) = tip_timing();
    let shown_for = now - since - delay;
    if shown_for < 0.0 {
        // Wake up exactly when the delay is over
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(-shown_for));
        return;
    }
    let done = look.reduced_motion || shown_for >= fade;
    if !done {
        ui.ctx().request_repaint();
    }
    let opacity = if done { f64::from(1_u8) } else { shown_for / fade } as f32;
    tip_bubble(ui, look, response.id.with("tip"), response.rect, (name, shortcut), opacity);
}

/// The dark bubble centred below the anchor.
fn tip_bubble(ui: &Ui, look: Look, id: Id, anchor: Rect, (name, shortcut): (&str, Option<&str>), opacity: f32) {
    let style = paint::Type {
        size: theme::UI_SMALL.size,
        line: theme::UI_SMALL.line,
        weight: theme::UI_SMALL.weight,
        mono: false,
    };
    let color = ink(look, &VD_TIP);
    // The distance below the anchor is the `top: calc(100% + 6px)` of the rule
    let below = VD_TIP.decls.iter().find_map(|decl| match decl {
        Decl::Top(Len::Offset { px, .. }) => Some(*px),
        _ => None,
    });
    let at = anchor.center_bottom() + Vec2::new(0.0, below.unwrap_or(0.0));
    let area = Area::new(id).order(Order::Tooltip).pivot(Align2::CENTER_TOP).fixed_pos(at).interactable(false);
    area.show(ui.ctx(), |ui| {
        ui.set_opacity(opacity);
        // Name first, then the key cap
        let label = paint::line(ui, name, style, color);
        let key = shortcut.map(|s| paint::line(ui, s, style, color));
        let [top, right, bottom, left] = VD_TIP.padding().unwrap_or_default();
        let key_gap = paint::px(VD_TIP_KBD.decls.iter().find_map(|decl| match decl {
            Decl::MarginLeft(length) => Some(*length),
            _ => None,
        }));
        // The bubble is as wide as its one line
        let key_width = key.as_ref().map_or(0.0, |k| key_gap + k.size().x);
        let size = Vec2::new(left + label.size().x + key_width + right, top + label.size().y + bottom);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        paint::card(ui.painter(), look, rect, &VD_TIP);
        // Text inside the padding
        let start = rect.min + Vec2::new(left, top);
        let width = label.size().x;
        ui.painter().galley(start, label, color);
        if let Some(key) = key {
            // The key cap is the same text, fainter
            let faded = color.gamma_multiply(paint::opacity(&VD_TIP_KBD));
            let at = start + Vec2::new(width + key_gap, 0.0);
            ui.painter().galley_with_override_text_color(at, key, faded);
        }
        let text = shortcut.map_or_else(|| name.to_owned(), |s| format!("{name} {s}"));
        paint::mark(ui, rect, id.with("node"), &TestId::from("tooltip"), accesskit::Role::Tooltip, &text);
    });
}
