//! The notification stack (port of `$SRC` `components/notifications.tsx` and the `Toast` of `bars.tsx`). Levels,
//! durations, folding and the cap are rules of `viewer-model`; this file draws the cards and counts them down.

use std::sync::Arc;

use eframe::egui::accesskit::{Live, Role};
use eframe::egui::{Align2, Area, Context, Galley, Id, Order, Pos2, Rect, Response, Sense, Ui, Vec2, pos2, vec2};
use vd_kernel::i18n::{Param, t};
use vd_viewer_model::notifications::{NotificationItem, NotificationLevel, Politeness, get_notification_politeness};

use super::css::{Css, px};
use super::draw::{
    control, describe, id_of, in_row, layout_line, layout_text, note, paint_box, paint_focus_ring, paint_text,
};
use super::{Look, TestId};
use crate::icons::{IconName, paint};
use crate::style::app::VD_TOASTZONE;
use crate::style::{
    VD_TOAST, VD_TOAST_ACTION, VD_TOAST_ACTION_HOVER, VD_TOAST_CLOSE, VD_TOAST_CLOSE_HOVER, VD_TOAST_COUNT,
    VD_TOAST_ICON, VD_TOAST_ICON_ICON, VD_TOAST_IS_ERROR, VD_TOAST_IS_SUCCESS, VD_TOAST_IS_WARNING, VD_TOAST_MESSAGE,
    VD_TOAST_TITLE, VD_TOAST_TITLE_THEN_TOAST_MESSAGE,
};
use crate::theme::MS_PER_S;

/// What happened to a card, by its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationEvent {
    /// Closed by the user, or its time is over
    Dismiss(String),
    Action(String),
}

/// The countdown of a card. It stands still while the card is pointed at or has the focus.
#[derive(Clone, Copy)]
struct Countdown {
    left_ms: f64,
    /// Time of the last frame, in seconds
    seen: f64,
    paused: bool,
    stamp: u32,
}

/// The cards in the bottom right corner of `within`, above the status bar. Nothing is drawn when there are none.
pub fn render_notifications(
    ctx: &Context,
    look: Look,
    within: Rect,
    items: &[NotificationItem],
    out: &mut Vec<NotificationEvent>,
) {
    // An empty stack would leave an empty region in the accessibility tree
    if !items.is_empty() {
        render_stack(ctx, look, within, items, out);
    }
}

fn render_stack(ctx: &Context, look: Look, within: Rect, items: &[NotificationItem], out: &mut Vec<NotificationEvent>) {
    let zone = Css::new(&[&VD_TOASTZONE]);
    let (right, bottom) = (px(VD_TOASTZONE.right()), px(VD_TOASTZONE.bottom()));
    // A narrow window leaves the same margin on both sides
    let width = zone.width().min(within.width() - right * 2.0);
    let corner = pos2(within.right() - right, within.bottom() - bottom);
    let area =
        Area::new(Id::unique("toast-zone")).order(Order::Foreground).pivot(Align2::RIGHT_BOTTOM).fixed_pos(corner);
    // The cards take the pointer; the space around them does not
    let area = area.sense(Sense::hover()).accessible_name(t("ui.notify.region", &[]));
    area.show(ctx, |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing = vec2(0.0, zone.gap());
        // A landmark, so a screen reader can jump to it
        let node = ui.unique_id();
        describe(ui, node, |node| {
            node.set_role(Role::Region);
            node.set_author_id("toast-zone");
        });
        for item in items {
            out.extend(ui.push_id(&item.id, |ui| render_card(ui, look, item)).inner);
        }
    });
}

/// One card, and what happened to it in this frame.
fn render_card(ui: &mut Ui, look: Look, item: &NotificationItem) -> Option<NotificationEvent> {
    let parts = layout_card(ui, look, item);
    let (rect, _) = ui.allocate_exact_size(parts.size, Sense::hover());
    announce_card(ui, rect, item);
    paint_box(ui.painter(), rect, &parts.css, look);
    let row = rect - parts.css.inset();
    render_level(ui, look, row, item.level, &parts.css);
    let body = row.left() + Css::new(&[&VD_TOAST_ICON]).width() + parts.css.gap();
    render_body(ui, item, pos2(body, row.top()), &parts);
    // From the right: close, action, count
    let close = Css::new(&[&VD_TOAST_CLOSE]);
    let closing = Rect::from_min_size(pos2(row.right() - close.width(), row.top()), close.size());
    let closing = render_close(ui, look, closing);
    // What is not there takes no room
    let right = row.right() - close.width() - parts.css.gap();
    let action = item.action_label.as_ref().map(|label| {
        let width = action_width(ui, look, label);
        render_action(ui, look, in_row(row, right - width, vec2(width, action_height())), label)
    });
    let right = action.as_ref().map_or(right, |action| action.rect.left() - parts.css.gap());
    if let Some(text) = count_text(item) {
        render_count(ui, look, row, right, &text, item.count);
    }
    let focused = closing.has_focus() || action.as_ref().is_some_and(Response::has_focus);
    let acted = action.as_ref().is_some_and(Response::clicked);
    // Pointed at or focused: a card never goes away under the hand of the user
    let paused = ui.rect_contains_pointer(rect) || focused;
    let expired = count_down(ui, item, paused);
    // The action wins over a time that ends in the same frame
    let dismissed = (closing.clicked() || expired).then(|| NotificationEvent::Dismiss(item.id.clone()));
    acted.then(|| NotificationEvent::Action(item.id.clone())).or(dismissed)
}

/// Problems are read out at once, good news waits for its turn.
fn announce_card(ui: &Ui, rect: Rect, item: &NotificationItem) {
    // The rule of `viewer-model` decides which is which
    let (role, live) = match get_notification_politeness(item.level) {
        Politeness::Assertive => (Role::Alert, Live::Assertive),
        Politeness::Polite => (Role::Status, Live::Polite),
    };
    // Title and message are read as one text
    let text = item.title.iter().chain([&item.message]).cloned().collect::<Vec<_>>().join(". ");
    let card = note(ui, rect, &TestId::from("toast"), role, &text);
    describe(ui, card.id, |node| node.set_live(live));
}

/// Counts the time of a card down; true when it is over.
fn count_down(ui: &Ui, item: &NotificationItem, paused: bool) -> bool {
    let id = id_of(ui, &TestId::from("countdown"));
    let now = ui.input(|input| input.time);
    let full = Countdown { left_ms: item.duration_ms as f64, seen: now, paused, stamp: item.stamp };
    // A repeat of the message gives the card its whole time again
    let before = ui.data(|data| data.get_temp::<Countdown>(id)).filter(|before| before.stamp == item.stamp);
    let mut clock = before.unwrap_or(full);
    // The time since the last frame counts if the card was not held then
    if !clock.paused {
        clock.left_ms -= (now - clock.seen) * MS_PER_S;
    }
    clock = Countdown { seen: now, paused, ..clock };
    ui.data_mut(|data| data.insert_temp(id, clock));
    let over = clock.left_ms <= 0.0 && !paused;
    // Without input no other frame would come when the time is over
    if !paused && !over {
        ui.ctx().request_repaint_after_secs((clock.left_ms / MS_PER_S) as f32);
    }
    over
}

/// Texts and size of a card, measured before it is drawn.
struct Card {
    css: Css,
    size: Vec2,
    title: Option<Arc<Galley>>,
    message: Arc<Galley>,
}

fn action_height() -> f32 {
    Css::new(&[&VD_TOAST_ACTION]).height()
}

fn action_width(ui: &Ui, look: Look, label: &str) -> f32 {
    let css = Css::new(&[&VD_TOAST_ACTION]);
    layout_line(ui, &css, look, label).size().x + css.inset().sum().x
}

/// "×3" when the card stands for several equal notifications.
fn count_text(item: &NotificationItem) -> Option<String> {
    (item.count > 1).then(|| format!("×{}", item.count))
}

fn count_width(ui: &Ui, look: Look, text: &str) -> f32 {
    let css = Css::new(&[&VD_TOAST_COUNT]);
    layout_line(ui, &css, look, text).size().x + css.inset().sum().x
}

/// The body takes the width that icon, count, action and close leave.
fn layout_card(ui: &Ui, look: Look, item: &NotificationItem) -> Card {
    let css = toast_css(item.level);
    let icon = Css::new(&[&VD_TOAST_ICON]);
    let side = |width: f32| width + css.gap();
    let action = item.action_label.as_ref().map_or(0.0, |label| side(action_width(ui, look, label)));
    // Each part takes its width and one gap
    let count = count_text(item).map_or(0.0, |text| side(count_width(ui, look, &text)));
    let fixed = side(icon.width()) + count + action + side(Css::new(&[&VD_TOAST_CLOSE]).width());
    let width = (ui.available_width() - css.inset().sum().x - fixed).max(0.0);
    // The message is muted under a title
    let has_title = item.title.is_some();
    let title = Css::new(&[&VD_TOAST_TITLE]);
    let message = Css::new(&[&VD_TOAST, &VD_TOAST_MESSAGE]).when(has_title, &VD_TOAST_TITLE_THEN_TOAST_MESSAGE);
    let title = item.title.as_ref().map(|text| layout_text(ui, &title, look, text, width, None));
    let message = layout_text(ui, &message, look, &item.message, width, None);
    let body = title.as_ref().map_or(0.0, |title| title.size().y) + message.size().y;
    // As high as its highest part
    let action = item.action_label.as_ref().map_or(0.0, |_| action_height());
    let height = body.max(icon.height()).max(action) + css.inset().sum().y;
    Card { css, size: vec2(ui.available_width(), height), title, message }
}

/// The rules of a card of this level; information is the plain card.
fn toast_css(level: NotificationLevel) -> Css {
    // At most one of the three applies
    Css::new(&[&VD_TOAST])
        .when(level == NotificationLevel::Success, &VD_TOAST_IS_SUCCESS)
        .when(level == NotificationLevel::Warning, &VD_TOAST_IS_WARNING)
        .when(level == NotificationLevel::Error, &VD_TOAST_IS_ERROR)
}

/// A check for success, "i" for news, a triangle for problems.
fn level_icon(level: NotificationLevel) -> IconName {
    // Three shapes, so the levels differ without colour
    match level {
        NotificationLevel::Success => IconName::Check,
        NotificationLevel::Info => IconName::Info,
        NotificationLevel::Warning | NotificationLevel::Error => IconName::Alert,
    }
}

/// The icon of the level on its colour, so the level is never told by colour alone.
fn render_level(ui: &Ui, look: Look, row: Rect, level: NotificationLevel, card: &Css) {
    let css = Css::new(&[&VD_TOAST_ICON]);
    let (fill, ink) = card.tone(look);
    // At the top left, also beside a long message
    let rect = Rect::from_min_size(row.min, css.size());
    ui.painter().rect_filled(rect, css.radius(rect.height()), fill);
    paint(ui.painter(), rect, Css::new(&[&VD_TOAST_ICON_ICON]).width(), ink, level_icon(level));
}

fn render_body(ui: &Ui, item: &NotificationItem, min: Pos2, card: &Card) {
    let mut at = min;
    // The message moves up when there is no title
    if let (Some(galley), Some(text)) = (&card.title, &item.title) {
        render_line(ui, at, galley, "toast-title", text);
    }
    at.y += card.title.as_ref().map_or(0.0, |title| title.size().y);
    render_line(ui, at, &card.message, "toast-message", &item.message);
}

/// A text of the card with its node.
fn render_line(ui: &Ui, at: Pos2, galley: &Arc<Galley>, test_id: &'static str, text: &str) {
    note(ui, Rect::from_min_size(at, galley.size()), &TestId::from(test_id), Role::Label, text);
    paint_text(ui.painter(), at, galley.clone());
}

fn render_count(ui: &Ui, look: Look, row: Rect, right: f32, text: &str, count: u32) {
    let css = Css::new(&[&VD_TOAST_COUNT]);
    let galley = layout_line(ui, &css, look, text);
    let size = galley.size() + css.inset().sum();
    // Its right edge is given: the action or the close button follows
    let rect = in_row(row, right - size.x, size);
    paint_box(ui.painter(), rect, &css, look);
    paint_text(ui.painter(), (rect - css.inset()).min, galley);
    let node = note(ui, rect, &TestId::from("toast-count"), Role::Label, text);
    // "×3" alone says little when it is read out
    let spoken = t("ui.notify.repeated", &[("count", Param::Int(i64::from(count)))]);
    describe(ui, node.id, |node| node.set_description(spoken));
}

fn render_action(ui: &Ui, look: Look, rect: Rect, label: &str) -> Response {
    let response = control(ui, rect, &TestId::from("toast-action"), Role::Button, label, true);
    let css = Css::new(&[&VD_TOAST_ACTION]).when(response.hovered(), &VD_TOAST_ACTION_HOVER);
    paint_box(ui.painter(), rect, &css, look);
    // The label stands in the middle
    let galley = layout_line(ui, &css, look, label);
    paint_text(ui.painter(), rect.center() - galley.size() / 2.0, galley);
    // Outside the button, so it is seen on every level
    paint_focus_ring(ui, &response, &css, look);
    response
}

fn render_close(ui: &Ui, look: Look, rect: Rect) -> Response {
    let label = t("ui.notify.dismiss", &[]);
    // Only an icon is seen, so the name says what it does
    let response = control(ui, rect, &TestId::from("toast-close"), Role::Button, &label, true);
    let css = Css::new(&[&VD_TOAST_CLOSE]).when(response.hovered(), &VD_TOAST_CLOSE_HOVER);
    paint_box(ui.painter(), rect, &css, look);
    // `$SRC` passes 14, the size of body text
    paint(ui.painter(), rect, crate::theme::UI_BODY.size, css.ink(look), IconName::Close);
    paint_focus_ring(ui, &response, &css, look);
    response
}
