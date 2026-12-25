//! The frame every dialog shares (port of `Modal` in `$SRC` `components/dialogs.tsx`): the scrim, the box, badge and
//! title, the row of buttons, and the keyboard focus, which goes into the dialog and back again.

use eframe::egui::accesskit::{self, Role};
use eframe::egui::{Align2, Context, Frame, Id, Modal, Sense, Ui, Vec2, vec2};

use super::button::button_width;
use super::confirm::ConfirmTone;
use super::css::Css;
use super::draw::{describe, note, paint_box, panel, render_text, row};
use super::{Button, Look, TestId, render_button};
use crate::icons::{IconName, paint};
use crate::repaint::{Reason, repaint};
use crate::style::app::PALETTE_WINDOW_MARGIN;
use crate::style::{
    VD_BTN, VD_MODAL_ACTIONS, VD_MODAL_BADGE, VD_MODAL_BADGE_ICON, VD_MODAL_BADGE_IS_DANGER, VD_MODAL_BADGE_IS_WARNING,
    VD_MODAL_H3, VD_MODAL_HEAD, VD_SCRIM,
};

/// A dialog without its content.
pub(super) struct ModalFrame<'a> {
    pub test_id: &'a TestId,
    /// Accessible name
    pub name: &'a str,
    pub css: Css,
    /// Distance from the top of the window; without one it stands in the middle
    pub top: Option<f32>,
}

/// The place of a dialog in memory, the same in every part of it.
fn modal_id(test_id: &TestId) -> Id {
    Id::unique("modal").with(test_id.as_str())
}

/// Where the widget is kept that had the focus before a dialog, with the last frame that showed one.
fn focus_to_return() -> Id {
    Id::unique("focus-after-dialog")
}

/// Gives the focus back after a dialog, however it was closed. The window calls it in every frame, after everything is
/// drawn.
pub fn give_focus_back(ctx: &Context) {
    let now = ctx.cumulative_pass_nr();
    let Some((shown, before)) = ctx.data(|data| data.get_temp::<(u64, Option<Id>)>(focus_to_return())) else { return };
    // Still open: the window may sleep. Whatever closes the dialog wakes it
    if shown >= now {
        return;
    }
    // Just closed: `egui` takes the focus from all behind a dialog for one frame longer
    if shown + 1 == now {
        repaint(ctx, Reason::Changed);
        return;
    }
    ctx.data_mut(|data| data.remove::<(u64, Option<Id>)>(focus_to_return()));
    // Something else may have taken it by now
    if let (Some(before), None) = (before, ctx.memory(|memory| memory.focused())) {
        ctx.memory_mut(|memory| memory.request_focus(before));
    }
}

/// Keeps the widget that had the focus when the dialog opened. Answers whether it opens in this frame.
fn keep_focus_before(ctx: &Context, dialog: Id) -> bool {
    let opened = dialog.with("opened");
    let now = ctx.cumulative_pass_nr();
    // Not shown in the pass before this one: it opens now
    let is_new = ctx.data(|data| data.get_temp::<u64>(opened)).is_none_or(|pass| pass + 1 < now);
    let kept = ctx.data(|data| data.get_temp::<(u64, Option<Id>)>(focus_to_return()));
    // A dialog that follows another one keeps what the first one kept
    let before = kept.map_or_else(|| ctx.memory(|memory| memory.focused()), |(_, before)| before);
    ctx.data_mut(|data| {
        data.insert_temp(opened, now);
        data.insert_temp(focus_to_return(), (now, before));
    });
    is_new
}

/// Draws a dialog over the whole window. `content` learns whether this is its first frame.
pub(super) fn render_modal<R>(
    ctx: &Context,
    look: Look,
    frame: &ModalFrame<'_>,
    content: impl FnOnce(&mut Ui, bool) -> R,
) -> R {
    let id = modal_id(frame.test_id);
    let scrim = Css::new(&[&VD_SCRIM]).fill(look);
    // In the middle, or hanging from the top
    let area = Modal::default_area(id);
    let area = frame.top.map_or(area, |top| Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, top)));
    // The scrim takes every click outside; the box is ours
    let modal = Modal::new(id).area(area).backdrop_color(scrim).frame(Frame::NONE);
    // Looked up first: opening the dialog takes the focus from what lies behind it
    let opened = keep_focus_before(ctx, id);
    let width = frame.css.width_in(ctx.content_rect().width() - PALETTE_WINDOW_MARGIN * 2.0);
    let shown = modal.show(ctx, |ui| {
        let panel = panel(ui, &frame.css, look, width, |ui| content(ui, opened));
        // The node of the whole dialog, so nothing behind it is read
        let node = ui.unique_id();
        // `egui` gives no place to a node that is not a widget; a screen magnifier needs it. In points, as `egui`
        // writes the place of every widget: it scales the whole tree itself
        let place = panel.response.rect;
        describe(ui, node, |node| {
            node.set_role(Role::Dialog);
            node.set_modal();
            node.set_bounds(accesskit::Rect {
                x0: place.left().into(),
                y0: place.top().into(),
                x1: place.right().into(),
                y1: place.bottom().into(),
            });
            node.set_label(frame.name);
            node.set_author_id(frame.test_id.as_str());
        });
        panel.inner
    });
    shown.inner
}

/// The badge, which tells what the dialog is about, and the title.
pub(super) fn render_head(ui: &mut Ui, look: Look, title: &str, icon: IconName, tone: ConfirmTone) {
    let head = Css::new(&[&VD_MODAL_HEAD]);
    let badge = Css::new(&[&VD_MODAL_BADGE])
        .when(tone == ConfirmTone::Warning, &VD_MODAL_BADGE_IS_WARNING)
        .when(tone == ConfirmTone::Danger, &VD_MODAL_BADGE_IS_DANGER);
    // Badge and title share one row
    row(ui, badge.height(), head.gap(), |ui| {
        let (rect, _) = ui.allocate_exact_size(badge.size(), Sense::hover());
        paint_box(ui.painter(), rect, &badge, look);
        paint(ui.painter(), rect, Css::new(&[&VD_MODAL_BADGE_ICON]).width(), badge.ink(look), icon);
        // The tone is told in words too, never by colour alone
        note(ui, rect, &TestId::from("modal-badge"), Role::Image, tone.name());
        render_text(ui, &Css::new(&[&VD_MODAL_H3]), look, title, &TestId::from("modal-title"));
    });
    ui.add_space(head.margin_bottom());
}

/// The buttons at the right edge. `focus` is the one that gets the keyboard focus in this frame; the answer is the one
/// that was clicked.
pub(super) fn render_actions(ui: &mut Ui, look: Look, buttons: &[Button], focus: Option<usize>) -> Option<usize> {
    let css = Css::new(&[&VD_MODAL_ACTIONS]);
    ui.add_space(css.margin_top());
    // Measured first, because they stand at the right edge
    let width: f32 = buttons.iter().map(|button| button_width(ui, look, &button.label) + css.gap()).sum();
    row(ui, Css::new(&[&VD_BTN]).height(), css.gap(), |ui| {
        let space = ui.available_width() - width;
        ui.allocate_exact_size(Vec2::new(space.max(0.0), 0.0), Sense::hover());
        // Every button is drawn, whichever was clicked
        let shown: Vec<_> = buttons.iter().map(|button| render_button(ui, look, button)).collect();
        // Later frames leave the focus where the user moved it
        focus.and_then(|index| shown.get(index)).into_iter().for_each(eframe::egui::Response::request_focus);
        shown.iter().position(eframe::egui::Response::clicked)
    })
    .inner
}
