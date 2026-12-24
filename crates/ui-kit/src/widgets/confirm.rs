//! Confirmations (port of `ConfirmModal`, `LinkConfirmModal` and `LargeFileModal` of `$SRC` `components/dialogs.tsx`):
//! what will happen, what it concerns, and two buttons with clear names.

use eframe::egui::accesskit::Role;
use eframe::egui::{Context, Sense, Ui, vec2};
use vd_kernel::i18n::{Param, t};
use vd_viewer_model::format::format_bytes;

use super::css::Css;
use super::draw::{in_row, layout_line, layout_text, note, paint_text, panel, render_text};
use super::modal::{ModalFrame, render_actions, render_head, render_modal};
use super::{Button, Look, TestId};
use crate::icons::{IconName, paint};
use crate::style::app::{VD_MODAL_DETAIL_SMALL, VD_MODAL_FILE, VD_MODAL_HINT};
use crate::style::{VD_MODAL, VD_MODAL_DETAIL, VD_MODAL_DETAIL_ICON, VD_MODAL_DETAIL_MODAL_URL, VD_MODAL_P};

/// What a dialog is about; it colours the badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmTone {
    Info,
    Warning,
    Danger,
}

impl ConfirmTone {
    pub(super) fn name(self) -> &'static str {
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

/// The dialog over the whole window; `Some` once the user has answered.
pub fn render_confirm(ctx: &Context, look: Look, confirm: &Confirm) -> Option<bool> {
    let frame = ModalFrame { test_id: &confirm.test_id, name: &confirm.title, css: Css::new(&[&VD_MODAL]), top: None };
    render_modal(ctx, look, &frame, |ui, opened| render_question(ui, look, confirm, opened))
}

/// Badge and title, message, detail box, hint, buttons.
fn render_question(ui: &mut Ui, look: Look, confirm: &Confirm, opened: bool) -> Option<bool> {
    render_head(ui, look, &confirm.title, confirm.icon, confirm.tone);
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
    render_answers(ui, look, confirm, opened)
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

/// Icon, name, and the size at the right end; a long name is cut, the size never is.
fn render_file(ui: &mut Ui, look: Look, name: &str, size: &str) {
    let css = Css::new(&[&VD_MODAL_DETAIL]);
    let icon = Css::new(&[&VD_MODAL_DETAIL_ICON]);
    let size_galley = layout_line(ui, &Css::new(&[&VD_MODAL_DETAIL, &VD_MODAL_DETAIL_SMALL]), look, size);
    // The name gets what icon and size leave
    let taken = icon.width() + size_galley.size().x + css.gap() * 2.0;
    let name_css = Css::new(&[&VD_MODAL_DETAIL, &VD_MODAL_FILE]);
    let galley = layout_text(ui, &name_css, look, name, (ui.available_width() - taken).max(0.0), Some(1));
    let height = galley.size().y.max(icon.height());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    // From the left: icon, name, size
    paint(ui.painter(), in_row(rect, rect.left(), icon.size()), icon.width(), icon.ink(look), IconName::File);
    let name_rect = in_row(rect, rect.left() + icon.width() + css.gap(), galley.size());
    paint_text(ui.painter(), name_rect.min, galley);
    note(ui, name_rect, &TestId::from("large-file-name"), Role::Label, name);
    // The name takes all the room between, so the size stands at the edge
    let size_rect = in_row(rect, rect.right() - size_galley.size().x, size_galley.size());
    paint_text(ui.painter(), size_rect.min, size_galley);
    note(ui, size_rect, &TestId::from("large-file-size"), Role::Label, size);
}

/// Cancel, then the primary button.
fn render_answers(ui: &mut Ui, look: Look, confirm: &Confirm, opened: bool) -> Option<bool> {
    let button = |(test_id, label): &(TestId, String), primary: bool| Button {
        test_id: test_id.clone(),
        label: label.clone(),
        primary,
        enabled: true,
    };
    // In reading order: Tab goes from Cancel to the primary button
    let buttons = [button(&confirm.cancel, false), button(&confirm.confirm, true)];
    // The harmless answer has the focus
    let focus = usize::from(confirm.focus == ConfirmFocus::Confirm);
    render_actions(ui, look, &buttons, opened.then_some(focus)).map(|chosen| chosen > 0)
}
