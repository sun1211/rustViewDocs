//! Confirmations (port of `ConfirmModal`, `LinkConfirmModal` and `LargeFileModal` of `$SRC` `components/dialogs.tsx`):
//! what will happen, what it concerns, and two buttons with clear names.

use eframe::egui::accesskit::Role;
use eframe::egui::{Context, Frame, Id, Modal, Response, Sense, Ui, Vec2, vec2};
use vd_kernel::i18n::{Param, t};
use vd_viewer_model::format::format_bytes;

use super::button::button_width;
use super::css::Css;
use super::draw::{describe, in_row, layout_line, layout_text, note, paint_box, paint_text, panel, render_text, row};
use super::{Button, Look, TestId, render_button};
use crate::icons::{IconName, paint};
use crate::style::app::VD_MODAL_HINT;
use crate::style::{
    VD_BTN, VD_MODAL, VD_MODAL_ACTIONS, VD_MODAL_BADGE, VD_MODAL_BADGE_ICON, VD_MODAL_BADGE_IS_DANGER,
    VD_MODAL_BADGE_IS_WARNING, VD_MODAL_DETAIL, VD_MODAL_DETAIL_ICON, VD_MODAL_DETAIL_MODAL_URL, VD_MODAL_H3,
    VD_MODAL_HEAD, VD_MODAL_P, VD_SCRIM,
};

/// What a dialog is about; it colours the badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmTone {
    Info,
    Warning,
    Danger,
}

impl ConfirmTone {
    fn name(self) -> &'static str {
        // Not translated: E2E scripts read these words
        match self {
            ConfirmTone::Info => "info",
            ConfirmTone::Warning => "warning",
            ConfirmTone::Danger => "danger",
        }
    }
}

/// The button that has the focus when the dialog opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmFocus {
    /// Confirming is harmless
    Confirm,
    /// The safe choice, so a reflex Enter confirms nothing
    Cancel,
}

/// What a question concerns, in a box of its own so it is checked and not skimmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmDetail {
    /// The whole address, so the user can judge it
    Url(String),
    File {
        name: String,
        size: String,
    },
}

/// A question with two answers.
#[derive(Debug, Clone)]
pub struct Confirm {
    pub test_id: TestId,
    pub title: String,
    pub icon: IconName,
    pub tone: ConfirmTone,
    /// One sentence that says what confirming does
    pub message: String,
    pub detail: Option<ConfirmDetail>,
    /// What cancelling means, or where it leads
    pub hint: Option<String>,
    pub cancel: (TestId, String),
    pub confirm: (TestId, String),
    pub focus: ConfirmFocus,
}

impl Confirm {
    /// "Open this link?". Only `http`, `https` and `mailto` links get this far.
    pub fn link(url: String) -> Self {
        Self {
            test_id: TestId::from("link-modal"),
            title: t("viewer.link-confirm", &[]),
            icon: IconName::Info,
            tone: ConfirmTone::Info,
            message: t("ui.link.text", &[]),
            detail: Some(ConfirmDetail::Url(url)),
            hint: Some(t("ui.link.where", &[])),
            // Both buttons are named after what they do
            cancel: (TestId::from("link-cancel"), t("ui.cancel", &[])),
            confirm: (TestId::from("link-open"), t("ui.link.open", &[])),
            // Leaving the document is the risky choice
            focus: ConfirmFocus::Cancel,
        }
    }

    /// Asks before a file above the soft size limit is opened.
    pub fn large_file(bytes: u64, name: &str) -> Self {
        let size = format_bytes(bytes);
        // Without a name there is nothing to check
        let detail = (!name.is_empty()).then(|| ConfirmDetail::File { name: name.to_owned(), size: size.clone() });
        Self {
            test_id: TestId::from("large-file-modal"),
            title: t("ui.large.title", &[]),
            icon: IconName::Alert,
            tone: ConfirmTone::Warning,
            message: t("ui.large.text", &[("size", Param::Text(&size))]),
            detail,
            hint: Some(t("ui.large.hint", &[])),
            cancel: (TestId::from("large-cancel"), t("ui.cancel", &[])),
            confirm: (TestId::from("large-open"), t("ui.large.open", &[])),
            // Opening is only slow
            focus: ConfirmFocus::Confirm,
        }
    }
}

/// The place of a dialog in memory, the same in every part of it.
fn modal_id(confirm: &Confirm) -> Id {
    Id::unique("modal").with(confirm.test_id.as_str())
}

/// Where the widget is kept that gets the focus after a dialog.
fn waiting_for_focus() -> Id {
    Id::unique("focus-after-dialog")
}

/// After an answer the keys go back to where they went before the dialog.
fn remember_focus(ctx: &Context, answer: Option<bool>, before: Option<Id>) {
    if let (Some(_), Some(before)) = (answer, before) {
        // Nothing to do while the question is open
        let now = ctx.cumulative_pass_nr();
        ctx.data_mut(|data| data.insert_temp(waiting_for_focus(), (now, before)));
        // The button that was pressed is gone with the dialog
        let pressed = ctx.memory(|memory| memory.focused());
        ctx.memory_mut(|memory| pressed.into_iter().for_each(|button| memory.surrender_focus(button)));
        ctx.request_repaint();
    }
}

/// Gives the focus back after a dialog. The window calls it in every frame, after everything is drawn: in the frame
/// after a dialog `egui` still takes the focus from all that lay behind it.
pub fn give_focus_back(ctx: &Context) {
    let waiting = ctx.data(|data| data.get_temp::<(u64, Id)>(waiting_for_focus()));
    // Not yet in the frame of the answer itself
    let Some((_, before)) = waiting.filter(|(answered, _)| *answered < ctx.cumulative_pass_nr()) else { return };
    ctx.data_mut(|data| data.remove::<(u64, Id)>(waiting_for_focus()));
    // The next dialog may be open by now, and has the focus
    if ctx.memory(|memory| memory.focused()).is_none() {
        ctx.memory_mut(|memory| memory.request_focus(before));
    }
}

/// The dialog over the whole window; `Some` once the user has answered.
pub fn render_confirm(ctx: &Context, look: Look, confirm: &Confirm) -> Option<bool> {
    let scrim = Css::new(&[&VD_SCRIM]).fill(look);
    // The scrim takes every click outside; the box is ours
    let modal = Modal::new(modal_id(confirm)).backdrop_color(scrim).frame(Frame::NONE);
    // Looked up first: opening the dialog takes the focus from what lies behind it
    let before = focus_before(ctx, confirm);
    let shown = modal.show(ctx, |ui| {
        let css = Css::new(&[&VD_MODAL]);
        let answer = panel(ui, &css, look, css.width(), |ui| render_question(ui, look, confirm)).inner;
        remember_focus(ctx, answer, before);
        // The node of the whole dialog, so nothing behind it is read
        let node = ui.unique_id();
        describe(ui, node, |node| {
            node.set_role(Role::Dialog);
            node.set_modal();
            node.set_label(confirm.title.as_str());
            node.set_author_id(confirm.test_id.as_str());
        });
        answer
    });
    shown.inner
}

/// The widget that had the focus when the dialog opened. In that frame the chosen button takes it.
fn focus_before(ctx: &Context, confirm: &Confirm) -> Option<Id> {
    let shown = modal_id(confirm).with("opened");
    let now = ctx.cumulative_pass_nr();
    let last = ctx.data(|data| data.get_temp::<(u64, Option<Id>)>(shown));
    // Shown in the pass before this one: still the same dialog
    let open = last.filter(|(pass, _)| pass + 1 >= now);
    let before = open.map_or_else(|| ctx.memory(|memory| memory.focused()), |(_, before)| before);
    // Kept for the next frame, and for the buttons of this one
    ctx.data_mut(|data| {
        data.insert_temp(shown, (now, before));
        data.insert_temp(shown.with("first"), open.is_none());
    });
    before
}

/// Whether this is the first frame of the dialog.
fn is_first_frame(ui: &Ui, dialog: Id) -> bool {
    ui.data(|data| data.get_temp(dialog.with("opened").with("first"))).unwrap_or_default()
}

/// Gives one of the buttons the focus when the dialog opens.
fn focus_first(first: bool, focus: ConfirmFocus, cancel: &Response, confirm: &Response) {
    // Only once, when it opens
    if !first {
        return;
    }
    // Later frames leave the focus where the user moved it
    match focus {
        ConfirmFocus::Cancel => cancel.request_focus(),
        ConfirmFocus::Confirm => confirm.request_focus(),
    }
}

/// Badge and title, message, detail box, hint, buttons.
fn render_question(ui: &mut Ui, look: Look, confirm: &Confirm) -> Option<bool> {
    render_head(ui, look, confirm);
    let text = Css::new(&[&VD_MODAL_P]);
    render_text(ui, &text, look, &confirm.message, &TestId::from("confirm-message"));
    // The space CSS leaves under a paragraph
    let [_, _, below, _] = text.margin();
    ui.add_space(below);
    // Both are left out when there is nothing to say
    if let Some(detail) = &confirm.detail {
        render_detail(ui, look, detail);
    }
    if let Some(hint) = &confirm.hint {
        render_text(ui, &Css::new(&[&VD_MODAL_P, &VD_MODAL_HINT]), look, hint, &TestId::from("confirm-hint"));
    }
    render_actions(ui, look, confirm)
}

fn render_head(ui: &mut Ui, look: Look, confirm: &Confirm) {
    let head = Css::new(&[&VD_MODAL_HEAD]);
    let badge = Css::new(&[&VD_MODAL_BADGE])
        .when(confirm.tone == ConfirmTone::Warning, &VD_MODAL_BADGE_IS_WARNING)
        .when(confirm.tone == ConfirmTone::Danger, &VD_MODAL_BADGE_IS_DANGER);
    // Badge and title share one row
    row(ui, badge.height(), head.gap(), |ui| {
        let (rect, _) = ui.allocate_exact_size(badge.size(), Sense::hover());
        paint_box(ui.painter(), rect, &badge, look);
        paint(ui.painter(), rect, Css::new(&[&VD_MODAL_BADGE_ICON]).width(), badge.ink(look), confirm.icon);
        // The tone is told in words too, never by colour alone
        note(ui, rect, &TestId::from("modal-badge"), Role::Image, confirm.tone.name());
        render_text(ui, &Css::new(&[&VD_MODAL_H3]), look, &confirm.title, &TestId::from("modal-title"));
    });
    ui.add_space(head.margin_bottom());
}

fn render_detail(ui: &mut Ui, look: Look, detail: &ConfirmDetail) {
    let css = Css::new(&[&VD_MODAL_DETAIL]);
    // The box is as wide as the dialog
    let width = ui.available_width();
    let shown = panel(ui, &css, look, width, |ui| match detail {
        ConfirmDetail::Url(url) => render_url(ui, look, url),
        ConfirmDetail::File { name, size } => render_file(ui, look, name, size),
    });
    // The box itself can be found by its id; its texts are nodes of their own
    note(ui, shown.response.rect, &TestId::from("confirm-detail"), Role::Group, "");
    let [_, _, below, _] = css.margin();
    ui.add_space(below);
}

fn render_url(ui: &mut Ui, look: Look, url: &str) {
    render_text(ui, &Css::new(&[&VD_MODAL_DETAIL_MODAL_URL]), look, url, &TestId::from("link-url"));
}

/// Icon, name and size; a long name is cut, the size never is.
fn render_file(ui: &mut Ui, look: Look, name: &str, size: &str) {
    let css = Css::new(&[&VD_MODAL_DETAIL]);
    let icon = Css::new(&[&VD_MODAL_DETAIL_ICON]);
    let size_galley = layout_line(ui, &css, look, size);
    // The name gets what icon and size leave
    let taken = icon.width() + size_galley.size().x + css.gap() * 2.0;
    let galley = layout_text(ui, &css, look, name, (ui.available_width() - taken).max(0.0), Some(1));
    let height = galley.size().y.max(icon.height());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    // From the left: icon, name, size
    paint(ui.painter(), in_row(rect, rect.left(), icon.size()), icon.width(), icon.ink(look), IconName::File);
    let name_rect = in_row(rect, rect.left() + icon.width() + css.gap(), galley.size());
    paint_text(ui.painter(), name_rect.min, galley);
    note(ui, name_rect, &TestId::from("large-file-name"), Role::Label, name);
    let size_rect = in_row(rect, name_rect.right() + css.gap(), size_galley.size());
    paint_text(ui.painter(), size_rect.min, size_galley);
    note(ui, size_rect, &TestId::from("large-file-size"), Role::Label, size);
}

/// Cancel, then the primary button, at the right edge.
fn render_actions(ui: &mut Ui, look: Look, confirm: &Confirm) -> Option<bool> {
    let css = Css::new(&[&VD_MODAL_ACTIONS]);
    ui.add_space(css.margin_top());
    let button = |(test_id, label): &(TestId, String), primary: bool| Button {
        test_id: test_id.clone(),
        label: label.clone(),
        primary,
        enabled: true,
    };
    let (cancel, open) = (button(&confirm.cancel, false), button(&confirm.confirm, true));
    // Measured first, because the pair stands at the right edge
    let width = button_width(ui, look, &cancel.label) + css.gap() + button_width(ui, look, &open.label);
    let first = is_first_frame(ui, modal_id(confirm));
    row(ui, Css::new(&[&VD_BTN]).height(), css.gap(), |ui| {
        // Drawn in reading order, so Tab goes from Cancel to the primary button
        let space = ui.available_width() - width - css.gap();
        ui.allocate_exact_size(Vec2::new(space.max(0.0), 0.0), Sense::hover());
        let (cancel, open) = (render_button(ui, look, &cancel), render_button(ui, look, &open));
        focus_first(first, confirm.focus, &cancel, &open);
        // One click at most is of this frame
        let answers = [(cancel.clicked(), false), (open.clicked(), true)];
        answers.into_iter().find(|(clicked, _)| *clicked).map(|(_, answer)| answer)
    })
    .inner
}
