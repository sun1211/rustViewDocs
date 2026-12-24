//! The dialogs over the document: the oldest question, and the open panel. Closing one is an answer as well.
// Ported: $SRC packages/ui-dom/src/screens/viewer-app.tsx (`renderDialog`, `renderPanel`)

use eframe::egui::Context;
use serde_json::json;
use vd_contracts::{DocId, OpenDocument, OpenDocuments};
use vd_kernel::{CommandRequest, ReadView};
use vd_ui_kit::Intents;
use vd_ui_kit::widgets::{
    Confirm, DetailsEvent, DocumentDetails, Look, PasswordEvent, render_confirm, render_details_dialog,
    render_password_dialog, render_shortcuts_dialog, render_warnings_dialog,
};

use crate::{Answer, AnswerParams, Dialog, DialogAnswer, Dialogs, Panel, ShowPanel};

/// What lies over the document now: a question comes before the panel that was open when it was asked.
pub fn render_dialogs(ctx: &Context, look: Look, view: &ReadView, out: &mut Intents) {
    let Some(dialogs) = view.slice::<Dialogs>() else { return };
    // One at a time
    match (dialogs.current(), dialogs.panel) {
        (Some((id, Dialog::Warnings { warnings, missing_fonts, .. })), _) => {
            if render_warnings_dialog(ctx, look, warnings, missing_fonts.len()) {
                out.push(CommandRequest::of::<Answer>(AnswerParams { id: id.to_owned(), answer: None }));
            }
        }
        // The whole address, as it will be opened
        (Some((id, Dialog::ExternalLink { url })), _) => render_yes_no(ctx, look, id, &Confirm::link(url.clone()), out),
        (Some((id, Dialog::LargeFile { file_name, bytes, .. })), _) => {
            render_yes_no(ctx, look, id, &Confirm::large_file(*bytes, file_name), out);
        }
        (Some((id, Dialog::Password { retry, .. })), _) => render_password(ctx, look, id, *retry, out),
        // The palette belongs to `search`
        (None, None | Some(Panel::Palette | Panel::PaletteContent)) => {}
        (None, Some(Panel::Properties)) => render_properties(ctx, look, view, out),
        (None, Some(Panel::Shortcuts)) => render_shortcuts(ctx, look, out),
    }
}

/// A question with two answers.
fn render_yes_no(ctx: &Context, look: Look, id: &str, question: &Confirm, out: &mut Intents) {
    // Cancel, Escape and a click beside it all say no
    if let Some(is_wanted) = render_confirm(ctx, look, question) {
        out.push(CommandRequest::of::<Answer>(AnswerParams {
            id: id.to_owned(),
            answer: Some(DialogAnswer::Yes(is_wanted)),
        }));
    }
}

/// Asks for the password of a protected file; `retry` after a wrong one.
fn render_password(ctx: &Context, look: Look, id: &str, retry: bool, out: &mut Intents) {
    let event = render_password_dialog(ctx, look, retry);
    out.extend(event.map(|event| answer_password(id, event)));
}

/// No text in the answer is a cancel.
fn answer_password(id: &str, event: PasswordEvent) -> CommandRequest {
    let answer = match event {
        // Kept nowhere but in this request
        PasswordEvent::Submit(password) => Some(DialogAnswer::Text(password)),
        PasswordEvent::Cancel => None,
    };
    CommandRequest::of::<Answer>(AnswerParams { id: id.to_owned(), answer })
}

fn close_panel() -> CommandRequest {
    CommandRequest::of::<ShowPanel>(None)
}

fn render_shortcuts(ctx: &Context, look: Look, out: &mut Intents) {
    if render_shortcuts_dialog(ctx, look) {
        out.push(close_panel());
    }
}

fn details<'a>(document: &'a OpenDocument, others: &'a [(String, String)]) -> DocumentDetails<'a> {
    // What the reader found; the dialog leaves out what is not there
    DocumentDetails {
        name: &document.name,
        kind: document.kind,
        source_format: &document.info.source_format,
        bytes: document.size_bytes,
        count: document.count,
        // What the author wrote into the file
        title: document.info.title.as_deref(),
        author: document.info.author.as_deref(),
        encrypted: document.info.encrypted,
        others,
    }
}

/// The facts of the active document, and the other open files.
fn render_properties(ctx: &Context, look: Look, view: &ReadView, out: &mut Intents) {
    let documents = view.slice::<OpenDocuments>();
    let active = documents.and_then(|documents| documents.get(documents.active?));
    // The document closed under the dialog
    let (Some(documents), Some(document)) = (documents, active) else { return out.push(close_panel()) };
    // For the list of files that can be shown instead
    let others = documents.list.iter().filter(|other| other.id != document.id);
    let others: Vec<_> = others.map(|other| (other.id.0.to_string(), other.name.clone())).collect();
    let event = render_details_dialog(ctx, look, &details(document, &others));
    out.extend(event.into_iter().flat_map(|event| answer_details(&event, document.id)));
}

/// Every answer puts the dialog away.
fn answer_details(event: &DetailsEvent, doc: DocId) -> Vec<CommandRequest> {
    // The documents belong to another feature, which is reached by the names of its commands
    let other = match event {
        DetailsEvent::Done => None,
        DetailsEvent::CloseFile => Some(CommandRequest::named("documents.close", json!(doc))),
        // A text that is no id only closes the dialog
        DetailsEvent::Activate(id) => {
            id.parse().ok().map(|id| CommandRequest::named("documents.activate", json!(DocId(id))))
        }
    };
    [close_panel()].into_iter().chain(other).collect()
}
