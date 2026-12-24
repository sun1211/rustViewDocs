//! The bodies of the other dialogs (port of `$SRC` `components/dialogs.tsx`): password, warnings, properties, keyboard
//! shortcuts. Each one asks or tells; what follows is the caller's.

use eframe::egui::accesskit::Role;
use eframe::egui::{Align, Context, Id, Margin, Rect, ScrollArea, Sense, TextEdit, Ui, vec2};
use vd_contracts::{DocumentKind, Warning, WarningCode};
use vd_kernel::i18n::{Param, t};
use vd_viewer_model::format::format_bytes;

use super::confirm::ConfirmTone;
use super::css::Css;
use super::draw::{describe, id_of, in_row, layout_line, layout_text, note, paint_box, paint_text, render_text};
use super::field::{Field, FieldKey, FieldKind, focus_when_opened, render_field};
use super::modal::{ModalFrame, render_actions, render_head, render_modal};
use super::states::render_file_row;
use super::{Button, Look, TestId};
use crate::icons::{IconName, paint};
use crate::style::app::{
    MODAL_BULLET, MODAL_DL_COLUMN_GAP, MODAL_WINDOW_MARGIN, VD_MODAL_DL, VD_MODAL_DT, VD_MODAL_KBD, VD_MODAL_TD,
    VD_MODAL_UL, VD_MODAL_WIDE, VD_RECENT_IN_MODAL,
};
use crate::style::{VD_MODAL, VD_MODAL_ERR, VD_MODAL_ERR_ICON, VD_MODAL_INPUT, VD_MODAL_P, VD_RECENT, VD_RECENT_H5};

/// The most a dialog's body may take of the window; what does not fit scrolls.
fn body_height(ui: &Ui) -> f32 {
    let css = Css::new(&[&VD_MODAL]);
    // Title and buttons are as high as two buttons with their air, on top of the padding of the box
    let around = css.inset().sum().y + Css::new(&[&crate::style::VD_BTN]).height() * 2.0;
    (ui.ctx().content_rect().height() - MODAL_WINDOW_MARGIN * 2.0 - around).max(0.0)
}

/// A body that scrolls in a low window.
fn render_body(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let height = body_height(ui);
    // As high as its text, until the window has no more room
    let area = ScrollArea::vertical().id_salt("modal-body").auto_shrink([false, true]).content_margin(Margin::ZERO);
    area.max_height(height).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        content(ui);
    });
}

fn render_paragraph(ui: &mut Ui, look: Look, text: &str, test_id: &'static str) {
    let css = Css::new(&[&VD_MODAL_P]);
    render_text(ui, &css, look, text, &TestId::from(test_id));
    // The space CSS leaves under a paragraph
    let [_, _, below, _] = css.margin();
    ui.add_space(below);
}

/// A primary button that is the only answer.
fn done_button(test_id: &'static str, key: &str) -> Button {
    Button { test_id: TestId::from(test_id), label: t(key, &[]), primary: true, enabled: true }
}

/// What the user answered to the password question. The password is in no log and in no `Debug` output.
#[derive(Clone, PartialEq, Eq)]
pub enum PasswordEvent {
    Submit(String),
    Cancel,
}

impl std::fmt::Debug for PasswordEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Only which answer it was
        f.write_str(match self {
            PasswordEvent::Submit(_) => "Submit(..)",
            PasswordEvent::Cancel => "Cancel",
        })
    }
}

/// Asks for the password of a protected file. `retry` tells that the last one was wrong.
pub fn render_password_dialog(ctx: &Context, look: Look, retry: bool) -> Option<PasswordEvent> {
    let title = t("viewer.password-title", &[]);
    // Named after its title for a screen reader
    let test_id = TestId::from("password-modal");
    let frame = ModalFrame { test_id: &test_id, name: &title, css: Css::new(&[&VD_MODAL]), top: None };
    render_modal(ctx, look, &frame, |ui, _| {
        render_head(ui, look, &title, IconName::Lock, ConfirmTone::Info);
        render_paragraph(ui, look, &t("ui.password.text", &[]), "password-text");
        // The field and the answers
        render_password(ui, look, retry)
    })
}

/// Forgets what was typed, in the field and in its undo history.
fn forget_password(ui: &Ui, id: Id) {
    ui.data_mut(|data| data.remove::<String>(id.with("text")));
    TextEdit::store_state(ui.ctx(), id, eframe::egui::text_edit::TextEditState::default());
}

/// Escape or Cancel wins; an empty password is not sent.
fn password_event(cancelled: bool, submitted: bool, text: &str) -> Option<PasswordEvent> {
    // Cancelling wins when both come in one frame
    match (cancelled, submitted && !text.is_empty()) {
        (true, _) => Some(PasswordEvent::Cancel),
        (false, true) => Some(PasswordEvent::Submit(text.to_owned())),
        (false, false) => None,
    }
}

/// Field, the message after a wrong password, Cancel and Open.
fn render_password(ui: &mut Ui, look: Look, retry: bool) -> Option<PasswordEvent> {
    let test_id = TestId::from("password-input");
    // A wrong attempt opens the field anew, so it gets the focus again
    let id = id_of(ui, &test_id).with(retry);
    let mut text: String = ui.data(|data| data.get_temp(id.with("text"))).unwrap_or_default();
    let label = t("ui.password.label", &[]);
    let css = Css::new(&[&VD_MODAL_INPUT]);
    let size = vec2(css.width_in(ui.available_width()), css.height());
    let kind = FieldKind::Password;
    let field = Field { id, test_id: &test_id, name: &label, hint: &label, css, align: Align::LEFT, size, kind };
    let typed = render_field(ui, look, &field, &mut text);
    // After the field: a dialog is measured in its first pass, where a field that is drawn gives the focus up again
    focus_when_opened(ui, id, "");
    if retry {
        render_wrong_password(ui, look);
    }
    let cancel =
        Button { test_id: TestId::from("password-cancel"), label: t("ui.cancel", &[]), primary: false, enabled: true };
    // Nothing typed is no password
    let open = Button { enabled: !text.is_empty(), ..done_button("password-open", "ui.open") };
    let clicked = render_actions(ui, look, &[cancel, open], None);
    // Enter does what the primary button does, Escape what Cancel does
    let submitted = clicked == Some(1) || typed.key == Some(FieldKey::Enter);
    let cancelled = clicked == Some(0) || typed.key == Some(FieldKey::Escape);
    let event = password_event(cancelled, submitted, &text);
    // Kept only while the question stands
    ui.data_mut(|data| data.insert_temp(id.with("text"), text));
    event.inspect(|_| forget_password(ui, id))
}

/// Words and an icon, never the colour alone.
fn render_wrong_password(ui: &mut Ui, look: Look) {
    let css = Css::new(&[&VD_MODAL_ERR]);
    // Icon and text in the danger colour
    let icon = Css::new(&[&VD_MODAL_ERR_ICON]);
    ui.add_space(css.margin_top());
    let text = t("ui.password.wrong", &[]);
    let galley = layout_line(ui, &css, look, &text);
    let size = vec2(icon.width() + css.gap() + galley.size().x, galley.size().y.max(icon.height()));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    paint(ui.painter(), in_row(rect, rect.left(), icon.size()), icon.width(), css.ink(look), IconName::Alert);
    paint_text(ui.painter(), in_row(rect, rect.right() - galley.size().x, galley.size()).min, galley);
    // Read out as soon as it appears
    note(ui, rect, &TestId::from("password-wrong"), Role::Alert, &text);
}

/// The message of a warning.
fn warning_key(code: WarningCode) -> &'static str {
    // One key for each code, so the compiler asks for a new one
    match code {
        WarningCode::ImageSkipped => "warning.image-skipped",
        WarningCode::ObjectNotDrawn => "warning.object-not-drawn",
        WarningCode::ChartNotDrawn => "warning.chart-not-drawn",
        WarningCode::PartMissing => "warning.part-missing",
        WarningCode::SheetSkipped => "warning.sheet-skipped",
        WarningCode::PagesTruncated => "warning.pages-truncated",
        WarningCode::FontsSubstituted => "warning.fonts-substituted",
        WarningCode::EffectNotDrawn => "warning.effect-not-drawn",
        WarningCode::FeatureNotSupported => "warning.feature-not-supported",
        // What was changed to show the file
        WarningCode::Repaired => "warning.repaired",
        WarningCode::FontNotLoaded => "warning.font-not-loaded",
    }
}

/// One line for each warning, and one for replaced fonts unless the reader has told of them itself.
pub fn warning_lines(warnings: &[Warning], missing_fonts: usize) -> Vec<String> {
    let line = |code: WarningCode, count: i64| t(warning_key(code), &[("count", Param::Int(count))]);
    let told = warnings.iter().any(|warning| warning.code == WarningCode::FontsSubstituted);
    let fonts = (missing_fonts > 0 && !told).then(|| i64::try_from(missing_fonts).unwrap_or(i64::MAX));
    // In the order of the reader, the fonts last
    let lines = warnings.iter().map(|warning| line(warning.code, i64::from(warning.count)));
    lines.chain(fonts.map(|count| line(WarningCode::FontsSubstituted, count))).collect()
}

/// A wide dialog that only tells something and has one button; true once it was put away.
fn render_notice(
    ctx: &Context,
    look: Look,
    (test_id, title): (&'static str, &str),
    (icon, tone): (IconName, ConfirmTone),
    done: &Button,
    content: impl FnOnce(&mut Ui),
) -> bool {
    let test_id = TestId::from(test_id);
    // Wide, because it holds lists
    let frame = ModalFrame { test_id: &test_id, name: title, css: Css::new(&[&VD_MODAL, &VD_MODAL_WIDE]), top: None };
    render_modal(ctx, look, &frame, |ui, opened| {
        render_head(ui, look, title, icon, tone);
        render_body(ui, content);
        // The button has the focus, so Enter puts the dialog away
        render_actions(ui, look, std::slice::from_ref(done), opened.then_some(0)).is_some()
    })
}

/// What the reader left out or replaced, once for each document. True once it was read.
pub fn render_warnings_dialog(ctx: &Context, look: Look, warnings: &[Warning], missing_fonts: usize) -> bool {
    let title = t("ui.warnings.title", &[]);
    let lines = warning_lines(warnings, missing_fonts);
    let badge = (IconName::Alert, ConfirmTone::Warning);
    render_notice(ctx, look, ("warnings-modal", &title), badge, &done_button("warnings-ok", "ui.warnings.ok"), |ui| {
        // What this is about, then what was left out
        render_paragraph(ui, look, &t("ui.warnings.text", &[]), "warnings-text");
        let list = Css::new(&[&VD_MODAL_UL]);
        // One bullet for each
        for (index, line) in lines.iter().enumerate() {
            ui.push_id(index, |ui| render_bullet(ui, look, line, &list));
        }
        // CSS lets the margin of the list and the larger one of the buttons overlap: the buttons bring it
    })
}

fn render_bullet(ui: &mut Ui, look: Look, line: &str, css: &Css) {
    let left = f32::from(css.inset().left);
    // A long line goes on beside the bullet
    let galley = layout_text(ui, css, look, line, ui.available_width() - left, None);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), galley.size().y), Sense::hover());
    // The bullet stands at the first line, outside the text
    let bullet = layout_line(ui, css, look, "•");
    paint_text(ui.painter(), rect.min + vec2(MODAL_BULLET, 0.0), bullet);
    paint_text(ui.painter(), rect.min + vec2(left, 0.0), galley);
    note(ui, rect, &TestId::from("warning-line"), Role::ListItem, line);
}

/// What the app knows about an open document. Name, title and author are the user's: shown here, never logged.
#[derive(Debug, Clone, Copy)]
pub struct DocumentDetails<'a> {
    pub name: &'a str,
    pub kind: DocumentKind,
    /// "docx", "xls", "csv"
    pub source_format: &'a str,
    pub bytes: u64,
    /// Pages, slides or sheets
    pub count: u32,
    pub title: Option<&'a str>,
    pub author: Option<&'a str>,
    pub encrypted: bool,
    /// Id and name of the other open documents
    pub others: &'a [(String, String)],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetailsEvent {
    /// Put the dialog away
    Done,
    /// Close the document
    CloseFile,
    /// Show another open document, by its id
    Activate(String),
}

/// Name and value of each property that the document has.
fn detail_rows(details: &DocumentDetails<'_>) -> Vec<(String, String)> {
    let count = match details.kind {
        DocumentKind::Slides => "ui.info.slides",
        DocumentKind::Sheet => "ui.info.sheets",
        _ => "ui.info.pages",
    };
    // An empty title counts as none
    let known = |value: Option<&str>| value.filter(|value| !value.is_empty()).map(str::to_owned);
    // A document without a title has no row for it
    let rows = [
        ("ui.info.name", Some(details.name.to_owned())),
        ("ui.info.format", Some(details.source_format.to_uppercase())),
        ("ui.info.size", Some(format_bytes(details.bytes))),
        (count, Some(details.count.to_string())),
        ("ui.info.title-field", known(details.title)),
        ("ui.info.author", known(details.author)),
        ("ui.info.protected", details.encrypted.then(|| t("ui.info.yes", &[]))),
    ];
    // The rows that have a value
    rows.into_iter().filter_map(|(key, value)| Some((t(key, &[]), value?))).collect()
}

/// The properties of the document and the other open files.
pub fn render_details_dialog(ctx: &Context, look: Look, details: &DocumentDetails<'_>) -> Option<DetailsEvent> {
    let title = t("ui.info.title", &[]);
    let test_id = TestId::from("info-modal");
    let css = Css::new(&[&VD_MODAL, &VD_MODAL_WIDE]);
    let frame = ModalFrame { test_id: &test_id, name: &title, css, top: None };
    render_modal(ctx, look, &frame, |ui, opened| {
        render_head(ui, look, &title, IconName::Info, ConfirmTone::Info);
        // The body reports a file, the buttons the rest
        let mut other = None;
        render_body(ui, |ui| {
            render_detail_rows(ui, look, &detail_rows(details));
            other = render_others(ui, look, details.others);
        });
        let close = Button { primary: false, ..done_button("info-close-file", "ui.info.close-file") };
        // Closing the file is the answer to nothing, so the other button has the focus
        let clicked = render_actions(ui, look, &[close, done_button("info-done", "ui.close")], opened.then_some(1));
        // In the order of the buttons
        let events = [DetailsEvent::CloseFile, DetailsEvent::Done];
        other.or_else(|| clicked.and_then(|index| events.get(index).cloned()))
    })
}

/// Two columns: the names as wide as the widest of them, the values wrapped beside them.
fn render_detail_rows(ui: &mut Ui, look: Look, rows: &[(String, String)]) {
    let list = Css::new(&[&VD_MODAL_DL]);
    let muted = Css::new(&[&VD_MODAL_DT]);
    let plain = Css::default();
    let names: f32 = rows.iter().map(|(name, _)| layout_line(ui, &muted, look, name).size().x).fold(0.0, f32::max);
    // The values start in one column
    let left = names + MODAL_DL_COLUMN_GAP;
    // Only between two rows
    let gaps = std::iter::once(0.0).chain(std::iter::repeat(list.gap()));
    for (index, ((name, value), above)) in rows.iter().zip(gaps).enumerate() {
        ui.add_space(above);
        let galley = layout_text(ui, &plain, look, value, (ui.available_width() - left).max(0.0), None);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), galley.size().y), Sense::hover());
        // Both start at the same line
        paint_text(ui.painter(), rect.min, layout_line(ui, &muted, look, name));
        paint_text(ui.painter(), rect.min + vec2(left, 0.0), galley);
        // Read as one: the name, and the value after it
        ui.push_id(index, |ui| {
            let row = note(ui, rect, &TestId::from("info-row"), Role::Row, name);
            describe(ui, row.id, |node| node.set_value(value.as_str()));
        });
    }
}

/// The other open documents; choosing one shows it.
fn render_others(ui: &mut Ui, look: Look, others: &[(String, String)]) -> Option<DetailsEvent> {
    let mut chosen = None;
    // No heading above nothing
    if !others.is_empty() {
        render_other_files(ui, look, others, &mut chosen);
    }
    chosen.map(DetailsEvent::Activate)
}

fn render_other_files(ui: &mut Ui, look: Look, others: &[(String, String)], chosen: &mut Option<String>) {
    let css = Css::new(&[&VD_RECENT, &VD_RECENT_IN_MODAL]);
    // The margin under the properties: without this list it overlaps with that of the buttons
    ui.add_space(css.margin_top() + Css::new(&[&VD_MODAL_DL]).margin_bottom());
    let heading = Css::new(&[&VD_RECENT_H5]);
    render_text(ui, &heading, look, &t("ui.info.open-files", &[]), &TestId::from("open-files"));
    // The space of the heading, then the rows
    ui.add_space(heading.margin_bottom());
    // The same rows as the recent files of the home screen
    for (id, name) in others {
        let clicked =
            ui.push_id(id, |ui| render_file_row(ui, look, "open-file-item", Some(IconName::File), name, "").clicked());
        *chosen = chosen.take().or_else(|| clicked.inner.then(|| id.clone()));
    }
}

/// The keys of the app and the messages that say what they do, in the order of the design.
const SHORTCUTS: [(&str, &str); 21] = [
    ("Ctrl/⌘ O", "ui.shortcuts.open"),
    ("Ctrl/⌘ W", "ui.shortcuts.close-tab"),
    ("Ctrl/⌘ Tab / Shift+Tab", "ui.shortcuts.switch-tab"),
    ("Ctrl/⌘ K", "ui.shortcuts.palette"),
    ("Ctrl/⌘ Shift+F", "ui.shortcuts.search-all"),
    ("Ctrl/⌘ F", "ui.shortcuts.search"),
    ("Enter / Shift+Enter", "ui.shortcuts.next-hit"),
    ("Ctrl/⌘ G", "ui.shortcuts.goto"),
    ("PgDn / PgUp", "ui.shortcuts.page"),
    ("Home / End", "ui.shortcuts.first-last"),
    ("Ctrl/⌘ + / –", "ui.shortcuts.zoom"),
    ("0", "ui.shortcuts.actual"),
    ("1", "ui.shortcuts.fit-width"),
    ("2", "ui.shortcuts.fit-page"),
    ("F4", "ui.shortcuts.sidebar"),
    ("F11", "ui.shortcuts.fullscreen"),
    ("F5", "ui.shortcuts.present"),
    ("N", "ui.shortcuts.notes"),
    ("G", "ui.shortcuts.grid"),
    ("Ctrl/⌘ C", "ui.shortcuts.copy"),
    ("Esc", "ui.shortcuts.escape"),
];

/// The table of the keyboard shortcuts. True once it was put away.
pub fn render_shortcuts_dialog(ctx: &Context, look: Look) -> bool {
    let title = t("ui.shortcuts.title", &[]);
    let badge = (IconName::Keyboard, ConfirmTone::Info);
    // It scrolls in a low window
    render_notice(ctx, look, ("shortcuts-modal", &title), badge, &done_button("shortcuts-done", "ui.close"), |ui| {
        // One row for each key
        for (keys, key) in SHORTCUTS {
            ui.push_id(key, |ui| render_shortcut(ui, look, keys, &t(key, &[])));
        }
    })
}

fn render_shortcut(ui: &mut Ui, look: Look, keys: &str, label: &str) {
    let css = Css::new(&[&VD_MODAL_TD]);
    let kbd = Css::new(&[&VD_MODAL_KBD]);
    let text = layout_line(ui, &css, look, label);
    let shown = layout_line(ui, &kbd, look, keys);
    let cap = shown.size() + kbd.inset().sum();
    // As high as the text, with a line under it: a cap is part of the line and may reach over it
    let line: f32 = css.edges().iter().flatten().map(|line| line.width).sum();
    let height = text.size().y + css.inset().sum().y + line;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    paint_box(ui.painter(), rect, &css, look);
    // Above that line
    let row = Rect::from_min_max(rect.min, rect.max - vec2(0.0, line)) - css.inset();
    paint_text(ui.painter(), in_row(row, row.left(), text.size()).min, text);
    let place = in_row(row, row.right() - cap.x, cap);
    paint_box(ui.painter(), place, &kbd, look);
    paint_text(ui.painter(), (place - kbd.inset()).min, shown);
    // What it does, and with which keys
    let node = note(ui, rect, &TestId::from("shortcut-row"), Role::Row, label);
    describe(ui, node.id, |node| node.set_value(keys));
}
