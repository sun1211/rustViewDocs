//! The palette: one field over the commands, the open documents, the recent files and the text of the open documents.
//! And the other spellings that the find bar offers.
// Ported: $SRC packages/ui-dom/src/components/command-palette.tsx, `runPaletteAction` of screens/viewer-app.tsx,
// packages/react/src/use-workspace-search.ts

use eframe::egui::Context;
use serde_json::{Value, json};
use vd_contracts::{DocId, OpenDocuments, RecentFiles, SearchHit};
use vd_kernel::{CommandRequest, ReadView};
use vd_ui_kit::Intents;

use vd_ui_kit::widgets::{Look, Palette, PaletteEvent, render_palette, translate};
use vd_viewer_model::keys::Command;
use vd_viewer_model::palette::{
    CommandContext, PaletteAction, PaletteDocument, PaletteInput, PaletteMode, PaletteSection, Panel, SearchStatus,
    build_sections, pending_find_for, status_lines,
};
use vd_viewer_model::view_settings::ViewSettingsPatch;

use crate::{Ask, AskParams, Close, More, Prepare, Search, Suggest, SuggestParams, Suggestions};

/// What only the window knows. It starts afresh each time the palette opens.
#[derive(Clone, Debug, Default)]
pub struct PaletteUi {
    mode: Option<PaletteMode>,
    query: String,
    /// The highlighted row, counted through all groups.
    active: usize,
    /// Chosen, and run when the palette is gone.
    chosen: Option<Command>,
}

impl PaletteUi {
    /// Follows the palette opening and closing, whoever does it. The answer is a command that was chosen in it: it comes
    /// one frame after the palette has gone, so the document has the keyboard again.
    pub fn follow(&mut self, mode: Option<PaletteMode>, out: &mut Intents) -> Option<Command> {
        if self.mode == mode {
            return self.chosen.take_if(|_| mode.is_none());
        }
        // Nothing typed before is kept
        *self = Self { mode, chosen: self.chosen, ..Self::default() };
        out.push(CommandRequest::of::<Close>(()));
        // Reading starts now, so that the text is there when the typing ends
        out.extend(mode.map(|_| CommandRequest::of::<Prepare>(())));
        None
    }
}

/// The palette as it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct PaletteVm {
    pub mode: PaletteMode,
    pub query: String,
    pub sections: Vec<PaletteSection>,
    pub active: usize,
    pub is_searching: bool,
    pub can_show_more: bool,
    /// Progress, failure and limits of the search.
    pub status: Vec<String>,
}

/// `None` while the palette is closed.
#[must_use]
pub fn palette_vm(view: &ReadView, state: &PaletteUi) -> Option<PaletteVm> {
    let mode = state.mode?;
    let open = view.slice::<OpenDocuments>().cloned().unwrap_or_default();
    // In the order of their tabs
    let documents: Vec<_> = open
        .list
        .iter()
        .map(|document| PaletteDocument {
            id: document.id.0.to_string(),
            name: document.name.clone(),
            kind: document.kind,
        })
        .collect();
    // Which commands make sense now
    let active_id = open.active.map(|doc| doc.0.to_string());
    let commands = CommandContext {
        kind: open.active.and_then(|doc| open.get(doc)).map(|document| document.kind),
        document_count: documents.len(),
        // Everything there is works on the desktop
        capabilities: None,
        can_fullscreen: true,
        embedded: false,
    };
    // The hits of the last question stay until the next answer, so the list does not flicker
    let search = view.slice::<Search>();
    let answer = search.and_then(|search| search.answer.as_deref());
    let input = PaletteInput {
        mode,
        query: &state.query,
        documents: &documents,
        active_id: active_id.as_deref(),
        recents: view.slice::<RecentFiles>().map_or(&[][..], |recents| &recents.0),
        commands,
        hits: answer.map_or(&[][..], |answer| &answer.hits),
    };
    // Ranked and labelled by the rules of `vd-viewer-model`
    Some(PaletteVm {
        mode,
        query: state.query.clone(),
        sections: build_sections(&input, &translate),
        active: state.active,
        is_searching: search.is_some_and(|search| search.is_searching),
        can_show_more: search.is_some_and(Search::can_show_more),
        status: search.map(status_of).unwrap_or_default(),
    })
}

/// The notes below the list.
fn status_of(search: &Search) -> Vec<String> {
    let answer = search.answer.as_deref();
    // What the answer says of itself: the index may have grown since
    let status = SearchStatus {
        pending: answer.map_or(0, |answer| answer.pending),
        failed: search.has_failed,
        truncated_query: answer.is_some_and(|answer| answer.truncated_query),
        ignored: answer.map_or(&[][..], |answer| &answer.ignored),
        coverage: answer.map_or(&[][..], |answer| &answer.coverage),
    };
    // In words, most important first
    status_lines(&status, &translate)
}

/// The palette over the window.
pub fn render_palette_panel(ctx: &Context, look: Look, vm: &PaletteVm, state: &mut PaletteUi, out: &mut Intents) {
    let palette = Palette {
        mode: vm.mode,
        query: &vm.query,
        sections: &vm.sections,
        active: vm.active,
        // The notes and what else can come
        searching: vm.is_searching,
        can_show_more: vm.can_show_more,
        status: &vm.status,
    };
    // Drawn first, answered after
    let mut events = Vec::new();
    render_palette(ctx, look, &palette, &mut events);
    events.into_iter().for_each(|event| answer(event, state, out));
}

fn close() -> CommandRequest {
    // Panels belong to another feature, which is reached by the name of its command
    CommandRequest::named("interaction.showPanel", Value::Null)
}

fn answer(event: PaletteEvent, state: &mut PaletteUi, out: &mut Intents) {
    match event {
        PaletteEvent::Query(query) => {
            // Another list: the first row is highlighted
            (state.query, state.active) = (query.clone(), 0);
            // The search waits for a pause itself. It is always over every document
            out.push(CommandRequest::of::<Ask>(AskParams { query, doc: None }));
        }
        PaletteEvent::Highlight(row) => state.active = row,
        PaletteEvent::ShowMore => out.push(CommandRequest::of::<More>(())),
        PaletteEvent::Close => out.push(close()),
        // It closes first, and so gives the keyboard back
        PaletteEvent::Run(action) => {
            out.push(close());
            run(action, state, out);
        }
    }
}

/// Does what a row says. The other features are reached by the names of their commands.
fn run(action: PaletteAction, state: &mut PaletteUi, out: &mut Intents) {
    match action {
        // Of the window and the screen in front, as for a key
        PaletteAction::Command(command) => state.chosen = Some(command),
        // In the place of the palette
        PaletteAction::Panel(panel) => out.push(CommandRequest::named("interaction.showPanel", json!(name_of(panel)))),
        PaletteAction::Theme(theme) => {
            let patch = ViewSettingsPatch { app_theme: Some(theme), ..ViewSettingsPatch::default() };
            // Nothing in a patch can fail to be written
            out.push(CommandRequest::named("settings.update", serde_json::to_value(patch).unwrap_or_default()));
        }
        PaletteAction::Activate { doc_id } => out.extend(doc_of(&doc_id).map(activate)),
        // Through the platform again: the file may have moved
        PaletteAction::Recent { source_id } => out.push(CommandRequest::named("recents.open", json!(source_id))),
        PaletteAction::Hit(hit) => out.extend(show_hit(&hit)),
    }
}

fn name_of(panel: Panel) -> &'static str {
    // The names of `interaction`
    match panel {
        Panel::Info => "properties",
        Panel::Shortcuts => "shortcuts",
    }
}

/// `None` for a text that is no number of a document.
fn doc_of(id: &str) -> Option<DocId> {
    id.parse().ok().map(DocId)
}

fn activate(doc: DocId) -> CommandRequest {
    CommandRequest::named("documents.activate", json!(doc))
}

/// The document of a hit comes to the front at the place of the hit, with the find bar on the word that matched.
fn show_hit(hit: &SearchHit) -> Vec<CommandRequest> {
    let Some(doc) = doc_of(&hit.doc_id) else { return Vec::new() };
    let find = pending_find_for(hit);
    // `find` searches this document from the place on
    let start = json!({ "doc": doc, "query": find.query, "anchor": find.location });
    vec![activate(doc), CommandRequest::named("find.start", start)]
}

/// Other spellings for a word that a document does not have; `missing` is `None` while there is no such word. A new word is
/// asked for, and the answer comes in a later frame.
pub fn other_spellings(view: &ReadView, doc: DocId, missing: Option<&str>, out: &mut Intents) -> Vec<String> {
    let Some(known) = view.document::<Suggestions>(doc) else { return Vec::new() };
    let query = missing.unwrap_or_default();
    // Asked already; the words may still be on their way
    if known.query == query {
        return known.words.to_vec();
    }
    // Those of the word before would be wrong
    out.push(CommandRequest::of::<Suggest>(SuggestParams { doc, query: query.to_owned() }));
    Vec::new()
}
