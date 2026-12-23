//! The notification stack and its cards (design "Toast", "NotificationStack"). Port of `$SRC`
//! `components/notifications.tsx` and `bars.tsx` `Toast`. The countdown of a card belongs to the notifications
//! feature (`vd-feature-notifications`); the stack tells it when the pointer or the focus holds a card.

use std::collections::BTreeSet;

use eframe::egui::{Align2, Area, Context, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, accesskit};
use vd_kernel::i18n::{Param, t};
use vd_viewer_model::notifications::{NotificationItem, NotificationLevel, Politeness, get_notification_politeness};

use super::paint::{self, border, corners, fill, font_of, ink, px};
use super::{Look, TestId, tooltip};
use crate::icons::{self, IconName};
use crate::style::{
    Decl, Len, Rule, VD_TOAST, VD_TOAST_ACTION, VD_TOAST_ACTION_HOVER, VD_TOAST_CLOSE, VD_TOAST_CLOSE_HOVER,
    VD_TOAST_CLOSE_ICON, VD_TOAST_COUNT, VD_TOAST_ICON, VD_TOAST_ICON_ICON, VD_TOAST_IS_ERROR, VD_TOAST_IS_SUCCESS,
    VD_TOAST_IS_WARNING, VD_TOAST_MESSAGE, VD_TOAST_TITLE, VD_TOAST_TITLE_THEN_TOAST_MESSAGE, VD_TOASTZONE,
};

/// What one card shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Toast<'a> {
    pub level: NotificationLevel,
    pub title: Option<&'a str>,
    pub message: &'a str,
    /// Identical notifications the card stands for; shown from 2.
    pub count: u32,
    /// The text of the one action button.
    pub action: Option<&'a str>,
    pub dismissable: bool,
}

/// A button of a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastClick {
    Action,
    Dismiss,
}

/// What the stack asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationEvent {
    Dismiss(String),
    Action(String),
    /// The pointer or the focus came to the card (`held`) or left it: its countdown waits or goes on.
    Held {
        id: String,
        held: bool,
    },
}

/// The cards held at the last frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StackState {
    held: BTreeSet<String>,
}

/// The rule of a level, when the level changes the colours.
fn level_rule(level: NotificationLevel) -> Option<&'static Rule> {
    // Information keeps the tone of the base rule
    match level {
        NotificationLevel::Success => Some(&VD_TOAST_IS_SUCCESS),
        NotificationLevel::Info => None,
        NotificationLevel::Warning => Some(&VD_TOAST_IS_WARNING),
        NotificationLevel::Error => Some(&VD_TOAST_IS_ERROR),
    }
}

/// The `--tone` and `--tone-ink` of a level: the level's own, else those of `.vd-toast`.
fn tones(look: Look, level: NotificationLevel) -> (eframe::egui::Color32, eframe::egui::Color32) {
    // The level's rule is asked first
    let rules = [level_rule(level), Some(&VD_TOAST)];
    let decls = || rules.iter().flatten().flat_map(|rule| rule.decls);
    let tone = decls().find_map(|decl| match decl {
        Decl::Tone(paint) => Some(*paint),
        _ => None,
    });
    // The ink on the tone follows the same order
    let tone_ink = decls().find_map(|decl| match decl {
        Decl::ToneInk(paint) => Some(*paint),
        _ => None,
    });
    (paint::color(look, tone), paint::color(look, tone_ink))
}

/// The icon of a level.
const fn level_icon(level: NotificationLevel) -> IconName {
    // Warnings and errors share the triangle
    match level {
        NotificationLevel::Success => IconName::Check,
        NotificationLevel::Info => IconName::Info,
        NotificationLevel::Warning | NotificationLevel::Error => IconName::Alert,
    }
}

/// The word of a level, as its `$SRC` class.
const fn level_word(level: NotificationLevel) -> &'static str {
    // The card node is named by its level
    match level {
        NotificationLevel::Success => "success",
        NotificationLevel::Info => "info",
        NotificationLevel::Warning => "warning",
        NotificationLevel::Error => "error",
    }
}

/// Draws one card, `width` wide. Returns the button clicked, the card's rectangle and whether it has the focus.
pub fn toast(ui: &mut Ui, look: Look, id: Id, width: f32, card: Toast<'_>) -> (Option<ToastClick>, Rect, bool) {
    let [pad_top, pad_right, pad_bottom, pad_left] = VD_TOAST.padding().unwrap_or_default();
    let edge = border(look, &VD_TOAST).width;
    let between = paint::gap(&VD_TOAST);
    let badge = px(VD_TOAST_ICON.width());
    // 1. The parts at the right have their own widths
    let count = (card.count >= 2)
        .then(|| paint::line(ui, &format!("×{}", card.count), font_of(&VD_TOAST_COUNT), ink(look, &VD_TOAST_COUNT)));
    let action =
        card.action.map(|label| paint::line(ui, label, font_of(&VD_TOAST_ACTION), ink(look, &VD_TOAST_ACTION)));
    let padded = |rule: &Rule| rule.padding().map_or(0.0, |[_, right, _, left]| left + right);
    let count_width = count.as_ref().map(|c| c.size().x + padded(&VD_TOAST_COUNT));
    let action_width = action.as_ref().map(|a| a.size().x + padded(&VD_TOAST_ACTION) + 2.0 * edge);
    let close_width = card.dismissable.then(|| px(VD_TOAST_CLOSE.width()));
    let trailing: f32 = [count_width, action_width, close_width].iter().flatten().map(|w| w + between).sum();
    // 2. The body takes the rest and wraps in it
    let inner = width - 2.0 * edge - pad_left - pad_right;
    let body_width = (inner - badge - between - trailing).max(0.0);
    // The title is one paragraph, the message another
    let title = card.title.map(|title| {
        let color = ink(look, &VD_TOAST);
        paint::text(ui, title, font_of(&VD_TOAST_TITLE), color, body_width, usize::MAX)
    });
    let message_rule = if card.title.is_some() { &VD_TOAST_TITLE_THEN_TOAST_MESSAGE } else { &VD_TOAST_MESSAGE };
    let message_color = ink(look, message_rule);
    let message = paint::text(ui, card.message, font_of(&VD_TOAST), message_color, body_width, usize::MAX);
    let title_height = title.as_ref().map_or(0.0, |t| t.size().y);
    let body_height = title_height + message.size().y;
    // The row is as tall as its tallest part
    let parts = [Some(badge), Some(body_height), action.as_ref().map(|_| px(VD_TOAST_ACTION.height())), close_width];
    let row = parts.into_iter().flatten().fold(0.0, f32::max);
    let height = row + pad_top + pad_bottom + 2.0 * edge;
    // 3. The box, then its parts from left to right
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    paint::card(ui.painter(), look, rect, &VD_TOAST);
    paint::mark(ui, rect, id.with("card"), &TestId::from("toast-card"), accesskit::Role::Group, level_word(card.level));
    let start = rect.min + Vec2::new(edge + pad_left, edge + pad_top);
    let (tone, tone_ink) = tones(look, card.level);
    // The level badge
    let square = Rect::from_min_size(start, Vec2::splat(badge));
    ui.painter().rect_filled(square, corners(paint::radius(&VD_TOAST_ICON), badge), tone);
    icons::paint(ui.painter(), square, px(VD_TOAST_ICON_ICON.width()), tone_ink, level_icon(card.level));
    // Title above message
    let mut body_at = Pos2::new(square.max.x + between, start.y);
    if let (Some(title), Some(text)) = (title, card.title) {
        let place = Rect::from_min_size(body_at, title.size());
        ui.painter().galley(body_at, title, ink(look, &VD_TOAST));
        paint::mark(ui, place, id.with("title"), &TestId::from("toast-title"), accesskit::Role::Label, text);
        body_at.y += title_height;
    }
    let place = Rect::from_min_size(body_at, message.size());
    ui.painter().galley(body_at, message, message_color);
    paint::mark(ui, place, id.with("message"), &TestId::from("toast-message"), accesskit::Role::Label, card.message);
    // The trailing parts hang from the right edge
    let mut right = rect.max.x - edge - pad_right;
    let middle = start.y + row / 2.0;
    let mut click = None;
    let mut focus = false;
    // Right to left: close, action, count
    if let Some(side) = close_width {
        let place = Rect::from_min_size(Pos2::new(right - side, start.y), Vec2::splat(side));
        let response = close_button(ui, look, id.with("close"), place);
        focus |= response.has_focus();
        if response.clicked() {
            click = Some(ToastClick::Dismiss);
        }
        right = place.min.x - between;
    }
    if let (Some(label), Some(wide), Some(text)) = (action, action_width, card.action) {
        let tall = px(VD_TOAST_ACTION.height());
        let place = Rect::from_min_size(Pos2::new(right - wide, middle - tall / 2.0), Vec2::new(wide, tall));
        let response = action_button(ui, look, id.with("action"), place, label, text);
        focus |= response.has_focus();
        if response.clicked() {
            click = Some(ToastClick::Action);
        }
        right = place.min.x - between;
    }
    // The fold counter explains itself in a tooltip
    if let (Some(label), Some(wide)) = (count, count_width) {
        let tall = label.size().y;
        let place = Rect::from_min_size(Pos2::new(right - wide, middle - tall / 2.0), Vec2::new(wide, tall));
        ui.painter().rect_filled(place, corners(paint::radius(&VD_TOAST_COUNT), tall), fill(look, &VD_TOAST_COUNT));
        let at = Pos2::new(place.center().x - label.size().x / 2.0, place.min.y);
        ui.painter().galley(at, label, ink(look, &VD_TOAST_COUNT));
        let value = format!("×{}", card.count);
        let repeated = t("ui.notify.repeated", &[("count", Param::Int(i64::from(card.count)))]);
        let response = ui.interact(place, id.with("count"), Sense::hover());
        paint::describe(&response, &TestId::from("toast-count"), accesskit::Role::Label, &value, |node| {
            node.set_description(repeated.as_str());
        });
        tooltip(ui, look, &response, &repeated, None);
    }
    (click, rect, focus)
}

/// The cross at the top right.
fn close_button(ui: &mut Ui, look: Look, id: Id, rect: Rect) -> eframe::egui::Response {
    let sense = if ui.is_enabled() { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, id, sense);
    // Hover tints the cross
    let rule = if response.hovered() { &VD_TOAST_CLOSE_HOVER } else { &VD_TOAST_CLOSE };
    let corner = paint::radius(&VD_TOAST_CLOSE);
    ui.painter().rect_filled(rect, corners(corner, rect.height()), fill(look, rule));
    icons::paint(ui.painter(), rect, px(VD_TOAST_CLOSE_ICON.width()), ink(look, rule), IconName::Close);
    paint::focus_ring(ui, look, &response, corner);
    // An icon alone needs a spoken name
    let name = t("ui.notify.dismiss", &[]);
    paint::describe(&response, &TestId::from("toast-close"), accesskit::Role::Button, &name, |_| {});
    response
}

/// The pill button of the one action.
fn action_button(
    ui: &mut Ui,
    look: Look,
    id: Id,
    rect: Rect,
    label: std::sync::Arc<eframe::egui::Galley>,
    name: &str,
) -> eframe::egui::Response {
    let sense = if ui.is_enabled() { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, id, sense);
    // The pill is its own target inside the card
    let body = if response.hovered() { fill(look, &VD_TOAST_ACTION_HOVER) } else { fill(look, &VD_TOAST_ACTION) };
    let corner = paint::radius(&VD_TOAST_ACTION);
    let line: Stroke = border(look, &VD_TOAST_ACTION);
    ui.painter().rect(rect, corners(corner, rect.height()), body, line, StrokeKind::Inside);
    // The label is centred in the pill
    let at = Align2::CENTER_CENTER.align_size_within_rect(label.size(), rect);
    ui.painter().galley(at.min, label, ink(look, &VD_TOAST_ACTION));
    paint::focus_ring(ui, look, &response, corner);
    paint::describe(&response, &TestId::from("toast-action"), accesskit::Role::Button, name, |_| {});
    response
}

/// The width of the stack in a window: 380 px, but never more than the window less its margins.
fn zone_width(window: f32) -> f32 {
    // `min(380px, calc(100% - 32px))`
    let less = VD_TOASTZONE.decls.iter().find_map(|decl| match decl {
        Decl::MaxWidth(Len::Offset { px, .. }) => Some(*px),
        _ => None,
    });
    px(VD_TOASTZONE.width()).min(window + less.unwrap_or(0.0)).max(0.0)
}

/// The stack in the bottom-right corner above the status bar; nothing is drawn while there is nothing to say.
pub fn notification_stack(
    ctx: &Context,
    look: Look,
    state: &mut StackState,
    items: &[NotificationItem],
) -> Vec<NotificationEvent> {
    // A card that left takes its hold with it
    state.held.retain(|id| items.iter().any(|item| &item.id == id));
    let mut events = Vec::new();
    if items.is_empty() {
        return events;
    }
    // The corner comes from the rule
    let at = |wanted: fn(&Decl) -> Option<Len>| px(VD_TOASTZONE.decls.iter().find_map(wanted));
    let right = at(|decl| match decl {
        Decl::Right(length) => Some(*length),
        _ => None,
    });
    let bottom = at(|decl| match decl {
        Decl::Bottom(length) => Some(*length),
        _ => None,
    });
    // A narrow window narrows the cards
    let width = zone_width(ctx.content_rect().width());
    // Above the dialogs, as `z-toast` is above `z-modal`
    let area = Area::new(Id::unique("toast-zone"))
        .order(Order::Tooltip)
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-right, -bottom))
        // It appears at once, as in the sheet
        .fade_in(false);
    area.show(ctx, |ui| {
        // Oldest on top, newest nearest the corner
        ui.spacing_mut().item_spacing.y = paint::gap(&VD_TOASTZONE);
        let region = t("ui.notify.region", &[]);
        let top = ui.cursor().min;
        let zone = Rect::from_min_size(top, Vec2::new(width, 0.0));
        paint::mark(
            ui,
            zone,
            ui.scope_id().with("zone"),
            &TestId::from("toast-zone"),
            accesskit::Role::Region,
            &region,
        );
        for item in items {
            card_of(ui, look, state, item, width, &mut events);
        }
    });
    events
}

/// One card of the stack with its live region and its hold.
fn card_of(
    ui: &mut Ui,
    look: Look,
    state: &mut StackState,
    item: &NotificationItem,
    width: f32,
    events: &mut Vec<NotificationEvent>,
) {
    // The id follows the card, not its place
    let id = Id::unique("toast").with(&item.id);
    let props = Toast {
        level: item.level,
        title: item.title.as_deref(),
        message: &item.message,
        count: item.count,
        action: item.action_label.as_deref(),
        dismissable: true,
    };
    let (click, rect, focused) = toast(ui, look, id, width, props);
    // Problems are announced at once; good news and information wait their turn
    let role = match get_notification_politeness(item.level) {
        Politeness::Assertive => accesskit::Role::Alert,
        Politeness::Polite => accesskit::Role::Status,
    };
    let name = item.title.as_deref().map_or_else(|| item.message.clone(), |title| format!("{title} {}", item.message));
    paint::mark(ui, rect, id.with("live"), &TestId::from("toast"), role, &name);
    // The whole card holds its countdown, its buttons included
    let held = focused || ui.rect_contains_pointer(rect);
    if held != state.held.contains(&item.id) {
        if held {
            state.held.insert(item.id.clone());
        } else {
            state.held.remove(&item.id);
        }
        events.push(NotificationEvent::Held { id: item.id.clone(), held });
    }
    // The buttons become events
    match click {
        Some(ToastClick::Action) => events.push(NotificationEvent::Action(item.id.clone())),
        Some(ToastClick::Dismiss) => events.push(NotificationEvent::Dismiss(item.id.clone())),
        None => {}
    }
}
