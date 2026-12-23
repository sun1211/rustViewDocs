//! The confirmation dialog (design "ConfirmModal") and the two questions that use it. Port of `$SRC`
//! `components/dialogs.tsx`: `Modal`, `ConfirmModal`, `LinkConfirmModal`, `LargeFileModal`. Escape is the shell's.

use eframe::egui::{
    Context, Frame, Id, Layout, Margin, Modal, Plugin, Pos2, Rect, Sense, StrokeKind, Ui, Vec2, accesskit,
};
use vd_kernel::i18n::{Param, t};
use vd_viewer_model::format::format_bytes;

use super::paint::{self, border, corners, fill, font_of, ink, px};
use super::{Button, Look, TestId, button};
use crate::icons::{self, IconName};
use crate::style::{
    Decl, Rule, VD_MODAL, VD_MODAL_ACTIONS, VD_MODAL_BADGE, VD_MODAL_BADGE_ICON, VD_MODAL_BADGE_IS_DANGER,
    VD_MODAL_BADGE_IS_WARNING, VD_MODAL_DETAIL, VD_MODAL_DETAIL_ICON, VD_MODAL_DETAIL_MODAL_URL, VD_MODAL_DETAIL_SMALL,
    VD_MODAL_FILE, VD_MODAL_H3, VD_MODAL_HEAD, VD_MODAL_HINT, VD_MODAL_P, VD_SCRIM,
};
use crate::theme;

/// What a dialog is about, which sets the badge colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmTone {
    Info,
    Warning,
    Danger,
}

/// Which button takes the focus when the dialog opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmFocus {
    Confirm,
    Cancel,
}

/// What the question is about, shown in a quiet box so it is checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detail {
    Url(String),
    File {
        name: String,
        size: String,
    },
    /// The box is there but says nothing (a large file without a name).
    Empty,
}

/// A confirmation: what will happen, what it concerns, two clearly named buttons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    pub title: String,
    pub icon: IconName,
    pub tone: ConfirmTone,
    pub message: String,
    pub detail: Option<Detail>,
    pub hint: Option<String>,
    pub confirm_label: String,
    pub cancel_label: String,
    pub focus: ConfirmFocus,
    pub test_id: &'static str,
    pub cancel_id: &'static str,
    pub confirm_id: &'static str,
}

/// "Open this link?": the URL in full; Cancel has the focus because opening is the risky choice.
pub fn link_confirm(url: &str) -> Confirm {
    // Only http, https and mailto links get here (the link policy)
    Confirm {
        title: t("viewer.link-confirm", &[]),
        icon: IconName::Info,
        tone: ConfirmTone::Info,
        message: t("ui.link.text", &[]),
        detail: Some(Detail::Url(url.to_owned())),
        hint: Some(t("ui.link.where", &[])),
        confirm_label: t("ui.link.open", &[]),
        cancel_label: t("ui.cancel", &[]),
        // Opening is the risky answer
        focus: ConfirmFocus::Cancel,
        test_id: "link-modal",
        cancel_id: "link-cancel",
        confirm_id: "link-open",
    }
}

/// Asks before opening a file above the soft size limit; opening is only slow, so it keeps the focus.
pub fn large_file(bytes: u64, file_name: Option<&str>) -> Confirm {
    // The size is shown in a readable unit
    let size = format_bytes(bytes);
    // An empty name is no name
    let named = file_name.filter(|name| !name.is_empty());
    Confirm {
        title: t("ui.large.title", &[]),
        icon: IconName::Alert,
        tone: ConfirmTone::Warning,
        message: t("ui.large.text", &[("size", Param::Text(&size))]),
        detail: Some(named.map_or(Detail::Empty, |name| Detail::File { name: name.to_owned(), size: size.clone() })),
        hint: Some(t("ui.large.hint", &[])),
        confirm_label: t("ui.large.open", &[]),
        cancel_label: t("ui.cancel", &[]),
        // Opening is only slow
        focus: ConfirmFocus::Confirm,
        test_id: "large-file-modal",
        cancel_id: "large-cancel",
        confirm_id: "large-open",
    }
}

/// What the open dialog remembers: who had the focus, and whether the safe button has taken it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModalState {
    opened: bool,
    focused: bool,
    previous: Option<Id>,
}

impl ModalState {
    /// Gives the focus back to the control that had it, and forgets the dialog.
    pub fn close(&mut self, ctx: &Context) {
        // A control that is gone by then simply does not take it
        if let Some(previous) = self.previous {
            ctx.add_plugin(FocusReturn::default());
            ctx.with_plugin(|back: &mut FocusReturn| back.pending = Some((previous, PASSES_UNDER_MODAL)));
            ctx.request_repaint();
        }
        *self = Self::default();
    }
}

/// Passes to wait before the focus can leave a closed modal: `egui` keeps its layer modal for one more pass and drops
/// the focus of anything below it.
const PASSES_UNDER_MODAL: u8 = 2;

/// Hands the focus back once the modal layer is gone. An `egui` plugin, because no widget runs after the dialog closed.
#[derive(Default)]
struct FocusReturn {
    pending: Option<(Id, u8)>,
}

impl Plugin for FocusReturn {
    fn debug_name(&self) -> &'static str {
        "vd-focus-return"
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        let Some((id, passes)) = self.pending else { return };
        // Counted down once per pass; the last one asks for the focus
        // A repaint each time, so that the passes happen without input
        let left = passes.saturating_sub(1);
        if left == 0 {
            ui.memory_mut(|memory| memory.request_focus(id));
            self.pending = None;
        } else {
            self.pending = Some((id, left));
        }
        ui.ctx().request_repaint();
    }
}

/// The margin below a part, from its rule.
fn below(rule: &Rule) -> f32 {
    // `margin-bottom` or the third side of `margin`
    let found = rule.decls.iter().find_map(|decl| match decl {
        Decl::MarginBottom(length) => Some(px(Some(*length))),
        Decl::Margin([_, _, bottom, _]) => Some(px(Some(*bottom))),
        _ => None,
    });
    found.unwrap_or(0.0)
}

/// Shows the dialog over a scrim. Returns the answer, `true` for the primary button, when one is pressed.
pub fn confirm_dialog(ctx: &Context, look: Look, state: &mut ModalState, confirm: &Confirm) -> Option<bool> {
    // Remember who had the focus before it moves into the dialog
    if !state.opened {
        state.opened = true;
        state.previous = ctx.memory(|memory| memory.focused());
    }
    // The box: border-box width, never wider than the window
    let edge = border(look, &VD_MODAL).width;
    let [pad_top, ..] = VD_MODAL.padding().unwrap_or_default();
    let width = px(VD_MODAL.width()).min(ctx.content_rect().width());
    let corner = corners(paint::radius(&VD_MODAL), width);
    let shadow = VD_MODAL.shadow().and_then(<[_]>::first);
    // `egui` draws the box, its shadow included
    let frame = Frame {
        inner_margin: Margin::same(pad_top as i8),
        fill: fill(look, &VD_MODAL),
        stroke: border(look, &VD_MODAL),
        corner_radius: corner,
        shadow: shadow.map_or(eframe::egui::Shadow::NONE, |layer| eframe::egui::Shadow {
            offset: [layer.x as i8, layer.y as i8],
            blur: layer.blur as u8,
            spread: 0,
            color: layer.color.color32(),
        }),
        ..Frame::NONE
    };
    // The scrim covers the window and takes the clicks
    let scrim_id = TestId::from(format!("{}-scrim", confirm.test_id));
    // The box is as tall as its content
    let content = width - 2.0 * (pad_top + edge);
    let modal = Modal::new(Id::unique(confirm.test_id)).frame(frame).backdrop_color(fill(look, &VD_SCRIM));
    let shown = modal.show(ctx, |ui| {
        // The dialog node first, so that its parts follow it
        // The parts follow from top to bottom with their own margins
        let whole = Rect::from_min_size(ui.cursor().min, Vec2::new(content, 0.0));
        let dialog = paint::mark(
            ui,
            whole,
            ui.scope_id().with("dialog"),
            &TestId::from(confirm.test_id),
            accesskit::Role::Dialog,
            &confirm.title,
        );
        ctx.accesskit_node_builder(dialog.id, |node| node.set_modal());
        paint::mark(
            ui,
            ctx.content_rect(),
            ui.scope_id().with("scrim"),
            &scrim_id,
            accesskit::Role::GenericContainer,
            "",
        );
        ui.set_width(content);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        head(ui, look, confirm, content);
        paragraph(ui, look, &confirm.message, &VD_MODAL_P, "confirm-message", content);
        detail(ui, look, confirm, content);
        hint(ui, look, confirm, content);
        actions(ui, look, state, confirm)
    });
    // One answer closes the dialog and returns the focus
    let answer = shown.inner;
    if answer.is_some() {
        state.close(ctx);
    }
    answer
}

/// The round badge and the title.
fn head(ui: &mut Ui, look: Look, confirm: &Confirm, width: f32) {
    // Badge and title share one row
    let side = px(VD_MODAL_BADGE.width());
    let between = paint::gap(&VD_MODAL_HEAD);
    let color = ink(look, &VD_MODAL);
    let title = paint::text(ui, &confirm.title, font_of(&VD_MODAL_H3), color, width - side - between, usize::MAX);
    let height = side.max(title.size().y);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    // The tone colours the badge
    let toned = match confirm.tone {
        ConfirmTone::Info => &VD_MODAL_BADGE,
        ConfirmTone::Warning => &VD_MODAL_BADGE_IS_WARNING,
        ConfirmTone::Danger => &VD_MODAL_BADGE_IS_DANGER,
    };
    let square = Rect::from_min_size(Pos2::new(rect.min.x, rect.center().y - side / 2.0), Vec2::splat(side));
    ui.painter().rect_filled(square, corners(paint::radius(&VD_MODAL_BADGE), side), fill(look, toned));
    icons::paint(ui.painter(), square, px(VD_MODAL_BADGE_ICON.width()), ink(look, toned), confirm.icon);
    paint::mark(ui, square, ui.scope_id().with("badge"), &TestId::from("modal-badge"), accesskit::Role::Image, "");
    // The title is centred beside the badge
    let at = Pos2::new(square.max.x + between, rect.center().y - title.size().y / 2.0);
    ui.painter().galley(at, title, color);
    ui.add_space(below(&VD_MODAL_HEAD));
}

/// A block of muted text with its bottom margin.
fn paragraph(ui: &mut Ui, look: Look, value: &str, rule: &Rule, test_id: &'static str, width: f32) {
    // Body text, or the smaller type of the hint
    let color = ink(look, &VD_MODAL_P);
    let size = rule.decls.iter().find_map(|decl| match decl {
        Decl::FontSize(size) => Some(*size),
        _ => None,
    });
    let line = rule.decls.iter().find_map(|decl| match decl {
        Decl::LineHeight(line) => Some(*line),
        _ => None,
    });
    let body = theme::UI_BODY;
    let style = paint::Type {
        size: size.unwrap_or(body.size),
        line: line.unwrap_or(body.line),
        weight: body.weight,
        mono: false,
    };
    // It wraps inside the dialog
    let galley = paint::text(ui, value, style, color, width, usize::MAX);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, galley.size().y), Sense::hover());
    ui.painter().galley(rect.min, galley, color);
    paint::mark(ui, rect, ui.scope_id().with(test_id), &TestId::from(test_id), accesskit::Role::Label, value);
    // The margin is part of the block
    ui.add_space(below(rule));
}

/// The small consequence line under the box.
fn hint(ui: &mut Ui, look: Look, confirm: &Confirm, width: f32) {
    if let Some(value) = &confirm.hint {
        paragraph(ui, look, value, &VD_MODAL_HINT, "confirm-hint", width);
    }
}

/// The quiet box with what the question is about.
fn detail(ui: &mut Ui, look: Look, confirm: &Confirm, width: f32) {
    let Some(detail) = &confirm.detail else { return };
    // The room inside the box
    let [top, right, bottom, left] = VD_MODAL_DETAIL.padding().unwrap_or_default();
    let edge = border(look, &VD_MODAL_DETAIL).width;
    // The width left for the content
    let inner = width - left - right - 2.0 * edge;
    let color = ink(look, &VD_MODAL_DETAIL);
    let body = theme::UI_BODY;
    let plain = paint::Type { size: body.size, line: body.line, weight: body.weight, mono: false };
    // The URL wraps anywhere; a file name is one line cut with an ellipsis
    let (url, file) = match detail {
        Detail::Url(url) => {
            (Some(paint::text(ui, url, font_of(&VD_MODAL_DETAIL_MODAL_URL), color, inner, usize::MAX)), None)
        }
        Detail::File { name, size } => {
            let glyph = px(VD_MODAL_DETAIL_ICON.width());
            let between = paint::gap(&VD_MODAL_DETAIL);
            let small = paint::Type { size: theme::UI_SMALL.size, line: theme::UI_SMALL.line, ..plain };
            let size_text = paint::line(ui, size, small, ink(look, &VD_MODAL_DETAIL_SMALL));
            let room = (inner - glyph - size_text.size().x - 2.0 * between).max(0.0);
            let weight = VD_MODAL_FILE.decls.iter().find_map(|decl| match decl {
                Decl::FontWeight(weight) => Some(*weight),
                _ => None,
            });
            let strong = paint::Type { weight: weight.unwrap_or(plain.weight), ..plain };
            (None, Some((paint::text(ui, name, strong, color, room, 1), size_text, name)))
        }
        Detail::Empty => (None, None),
    };
    let content = url.as_ref().map_or_else(|| file.as_ref().map_or(0.0, |(name, ..)| name.size().y), |u| u.size().y);
    let height = content + top + bottom + 2.0 * edge;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let corner = corners(paint::radius(&VD_MODAL_DETAIL), height);
    let line = border(look, &VD_MODAL_DETAIL);
    ui.painter().rect(rect, corner, fill(look, &VD_MODAL_DETAIL), line, StrokeKind::Inside);
    paint::mark(ui, rect, ui.scope_id().with("detail"), &TestId::from("confirm-detail"), accesskit::Role::Group, "");
    // The URL, shown in full
    let start = rect.min + Vec2::new(edge + left, edge + top);
    if let (Some(galley), Detail::Url(value)) = (url, detail) {
        let place = Rect::from_min_size(start, galley.size());
        ui.painter().galley(start, galley, color);
        paint::mark(ui, place, ui.scope_id().with("url"), &TestId::from("link-url"), accesskit::Role::Label, value);
    }
    // Icon, name and size of a file
    if let Some((name, size, full)) = file {
        let glyph = px(VD_MODAL_DETAIL_ICON.width());
        let square = Rect::from_min_size(Pos2::new(start.x, rect.center().y - glyph / 2.0), Vec2::splat(glyph));
        icons::paint(ui.painter(), square, glyph, ink(look, &VD_MODAL_DETAIL_ICON), IconName::File);
        let at = Pos2::new(square.max.x + paint::gap(&VD_MODAL_DETAIL), rect.center().y - name.size().y / 2.0);
        let place = Rect::from_min_size(at, name.size());
        ui.painter().galley(at, name, color);
        paint::mark(
            ui,
            place,
            ui.scope_id().with("name"),
            &TestId::from("large-file-name"),
            accesskit::Role::Label,
            full,
        );
        // The size stays whole at the right edge
        let at = Pos2::new(rect.max.x - edge - right - size.size().x, rect.center().y - size.size().y / 2.0);
        ui.painter().galley(at, size, ink(look, &VD_MODAL_DETAIL_SMALL));
    }
    // The box has its own margin below
    ui.add_space(below(&VD_MODAL_DETAIL));
}

/// Cancel, then the primary button, at the right; the chosen one gets the focus when the dialog opens.
fn actions(ui: &mut Ui, look: Look, state: &mut ModalState, confirm: &Confirm) -> Option<bool> {
    let top = VD_MODAL_ACTIONS.decls.iter().find_map(|decl| match decl {
        Decl::MarginTop(length) => Some(px(Some(*length))),
        _ => None,
    });
    ui.add_space(top.unwrap_or(0.0));
    // A row of its own under the margin
    let height = px(crate::style::VD_BTN.height());
    let size = Vec2::new(ui.available_width(), height);
    let mut answer = None;
    // Right to left, so the primary button is placed first
    ui.allocate_ui_with_layout(size, Layout::right_to_left(eframe::egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = paint::gap(&VD_MODAL_ACTIONS);
        let primary = Button { label: &confirm.confirm_label, primary: true, disabled: false };
        let yes = button(ui, look, confirm.confirm_id, primary);
        let secondary = Button { label: &confirm.cancel_label, primary: false, disabled: false };
        let no = button(ui, look, confirm.cancel_id, secondary);
        let safe = match confirm.focus {
            ConfirmFocus::Confirm => &yes,
            ConfirmFocus::Cancel => &no,
        };
        // Asked again until it holds: the first frame of a dialog only measures it
        if !state.focused {
            safe.request_focus();
            // The memory, not `has_focus`, which stays false while the window is in the background
            state.focused = ui.memory(|memory| memory.has_focus(safe.id));
            if !state.focused {
                ui.ctx().request_repaint();
            }
        }
        // Enter or Space on the focused button is a click too
        if yes.clicked() {
            answer = Some(true);
        }
        if no.clicked() {
            answer = Some(false);
        }
    });
    answer
}
