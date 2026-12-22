//! The command palette (`$SRC` `logic/palette.ts`): which commands apply, how the rows are put together, how a hit is
//! labelled and what choosing a row asks for. Ranking is `vd-search`'s.

use crate::capabilities::{PlatformCapabilities, ViewerFeature, is_feature_visible};
use crate::keys::Command;
use crate::recents::{kind_id, recent_entry};
use crate::{Arg, Translate};
use std::collections::HashMap;
use vd_contracts::{
    AppTheme, ChunkLocation, ChunkPart, DocumentCoverage, DocumentKind, RecentFile, SearchHit, SearchSignal, Snippet,
    TextRange,
};
use vd_doc_rules::a1::a1;
use vd_doc_rules::find::is_js_space;
use vd_search::{RankEntriesOptions, RankableEntry, rank_entries};

/// Everything, or only the text of the open documents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteMode {
    All,
    Content,
}

/// A side panel of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Info,
    Shortcuts,
}

/// What choosing a row asks the shell to do.
#[derive(Clone, Debug, PartialEq)]
pub enum PaletteAction {
    Command(Command),
    Panel(Panel),
    Theme(AppTheme),
    Activate { doc_id: String },
    Recent { source_id: String },
    Hit(Box<SearchHit>),
}

/// The sections, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteGroup {
    Commands,
    Documents,
    Recent,
    Content,
}

/// One row as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct PaletteRow {
    pub id: String,
    pub group: PaletteGroup,
    /// The `$SRC` icon name.
    pub icon: &'static str,
    pub title: String,
    pub title_marks: Vec<TextRange>,
    pub detail: Option<String>,
    pub shortcut: Option<&'static str>,
    pub snippet: Option<Snippet>,
    pub signals: Vec<SearchSignal>,
    pub action: PaletteAction,
}

/// A titled run of rows.
#[derive(Clone, Debug, PartialEq)]
pub struct PaletteSection {
    pub group: PaletteGroup,
    pub label: String,
    pub rows: Vec<PaletteRow>,
}

/// What decides which commands are offered.
#[derive(Clone, Copy, Debug)]
pub struct CommandContext<'a> {
    pub kind: Option<DocumentKind>,
    pub document_count: usize,
    pub capabilities: Option<&'a PlatformCapabilities>,
    pub can_fullscreen: bool,
    /// An embedding shell owns tabs, opening and the theme.
    pub embedded: bool,
}

/// An open document, as far as the palette needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteDocument {
    pub id: String,
    pub name: String,
    pub kind: DocumentKind,
}

/// A further condition of a command.
#[derive(Clone, Copy, PartialEq, Eq)]
enum When {
    Always,
    AnyDocument,
    SeveralDocuments,
    Fullscreen,
    SlideShow,
}

struct CommandSpec {
    id: &'static str,
    action: SpecAction,
    icon: &'static str,
    shortcut: Option<&'static str>,
    needs_document: bool,
    /// Empty = every kind.
    kinds: &'static [DocumentKind],
    when: When,
    host_owned: bool,
}

/// [`PaletteAction`] as a constant.
#[derive(Clone, Copy)]
enum SpecAction {
    Command(Command),
    Panel(Panel),
    Theme(AppTheme),
}

/// A command on the shown document.
const fn on_document(command: Command, icon: &'static str, shortcut: &'static str) -> CommandSpec {
    // The id is filled in by the table
    // The common shape; the table overrides what differs
    CommandSpec {
        id: "",
        action: SpecAction::Command(command),
        icon,
        shortcut: Some(shortcut),
        needs_document: true,
        kinds: &[],
        when: When::Always,
        host_owned: false,
    }
}

const PAGED_AND_SHEET: &[DocumentKind] = &[
    DocumentKind::Word,
    DocumentKind::Pdf,
    DocumentKind::Vector,
    DocumentKind::Design,
    DocumentKind::Slides,
    DocumentKind::Sheet,
];
const FIT_KINDS: &[DocumentKind] =
    &[DocumentKind::Word, DocumentKind::Pdf, DocumentKind::Vector, DocumentKind::Design, DocumentKind::Slides];
const SLIDES: &[DocumentKind] = &[DocumentKind::Slides];

/// Every command; titles and keywords are `ui.command.<id>`.
const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        id: "open",
        needs_document: false,
        host_owned: true,
        ..on_document(Command::Open, "folder", "Ctrl/⌘ O")
    },
    CommandSpec { id: "search", ..on_document(Command::Search, "search", "Ctrl/⌘ F") },
    CommandSpec {
        id: "search-all",
        needs_document: false,
        when: When::AnyDocument,
        host_owned: true,
        ..on_document(Command::SearchAll, "search", "Ctrl/⌘ Shift+F")
    },
    CommandSpec { id: "goto", ..on_document(Command::Goto, "right", "Ctrl/⌘ G") },
    CommandSpec { id: "close-tab", host_owned: true, ..on_document(Command::CloseTab, "close", "Ctrl/⌘ W") },
    CommandSpec {
        id: "next-tab",
        when: When::SeveralDocuments,
        host_owned: true,
        ..on_document(Command::NextTab, "right", "Ctrl/⌘ Tab")
    },
    CommandSpec {
        id: "previous-tab",
        when: When::SeveralDocuments,
        host_owned: true,
        ..on_document(Command::PreviousTab, "left", "Ctrl/⌘ Shift+Tab")
    },
    CommandSpec { id: "zoom-in", ..on_document(Command::ZoomIn, "plus", "Ctrl/⌘ +") },
    CommandSpec { id: "zoom-out", ..on_document(Command::ZoomOut, "minus", "Ctrl/⌘ –") },
    CommandSpec { id: "zoom-actual", ..on_document(Command::ZoomActual, "full", "0") },
    CommandSpec { id: "fit-width", kinds: FIT_KINDS, ..on_document(Command::FitWidth, "full", "1") },
    CommandSpec { id: "fit-page", kinds: FIT_KINDS, ..on_document(Command::FitPage, "full", "2") },
    CommandSpec { id: "toggle-sidebar", ..on_document(Command::ToggleSidebar, "thumbs", "F4") },
    CommandSpec {
        id: "fullscreen",
        kinds: PAGED_AND_SHEET,
        when: When::Fullscreen,
        ..on_document(Command::Fullscreen, "full", "F11")
    },
    CommandSpec { id: "present", kinds: SLIDES, when: When::SlideShow, ..on_document(Command::Present, "play", "F5") },
    CommandSpec { id: "toggle-notes", kinds: SLIDES, ..on_document(Command::ToggleNotes, "notes", "N") },
    CommandSpec { id: "toggle-grid", kinds: SLIDES, ..on_document(Command::ToggleGrid, "grid", "G") },
    CommandSpec {
        id: "properties",
        action: SpecAction::Panel(Panel::Info),
        shortcut: None,
        ..on_document(Command::Escape, "info", "")
    },
    CommandSpec {
        id: "shortcuts",
        action: SpecAction::Panel(Panel::Shortcuts),
        shortcut: None,
        needs_document: false,
        ..on_document(Command::Escape, "keyboard", "")
    },
    CommandSpec {
        id: "theme-light",
        action: SpecAction::Theme(AppTheme::Light),
        shortcut: None,
        needs_document: false,
        host_owned: true,
        ..on_document(Command::Escape, "theme", "")
    },
    CommandSpec {
        id: "theme-dark",
        action: SpecAction::Theme(AppTheme::Dark),
        shortcut: None,
        needs_document: false,
        host_owned: true,
        ..on_document(Command::Escape, "theme", "")
    },
];

/// Commands listed before anything is typed.
const DEFAULT_COMMAND_IDS: [&str; 8] =
    ["open", "search", "search-all", "goto", "zoom-in", "zoom-out", "toggle-sidebar", "shortcuts"];
/// Rows per group while a query is typed.
const GROUP_LIMIT: usize = 6;
/// Rows per group before that.
const DEFAULT_LIST_LIMIT: usize = 5;

fn spec_action(action: SpecAction) -> PaletteAction {
    // The constant form as the row's action
    match action {
        SpecAction::Command(c) => PaletteAction::Command(c),
        SpecAction::Panel(p) => PaletteAction::Panel(p),
        SpecAction::Theme(a) => PaletteAction::Theme(a),
    }
}

/// A message without parameters.
fn text(t: Translate<'_>, key: &str) -> String {
    t(key, &[] as &[(&str, Arg<'_>)])
}

/// Whether a command applies now.
fn is_offered(spec: &CommandSpec, context: &CommandContext<'_>) -> bool {
    // A command on the shown document needs one, of a kind it applies to
    let has_document = !spec.needs_document || context.kind.is_some();
    let right_kind = spec.kinds.is_empty() || context.kind.is_some_and(|k| spec.kinds.contains(&k));
    // An embedding shell provides open, tabs and the theme itself
    let ours = !(spec.host_owned && context.embedded);
    let condition = match spec.when {
        When::Always => true,
        When::AnyDocument => context.document_count > 0,
        When::SeveralDocuments => context.document_count > 1,
        When::Fullscreen => context.can_fullscreen,
        // Unknown capabilities do not hide the show
        When::SlideShow => context.capabilities.is_none_or(|c| is_feature_visible(c, ViewerFeature::SlidesShow)),
    };
    has_document && right_kind && ours && condition
}

/// The commands that apply, as rankable entries; the value is the command id.
#[must_use]
pub fn command_entries(context: &CommandContext<'_>, t: Translate<'_>) -> Vec<RankableEntry<&'static str>> {
    // Titles and keywords come from the catalog
    // The value is the id: the action is looked up when the row is chosen
    let entry = |spec: &CommandSpec| RankableEntry {
        id: format!("command:{}", spec.id),
        title: text(t, &format!("ui.command.{}", spec.id)),
        keywords: Some(text(t, &format!("ui.command.{}-keywords", spec.id))),
        value: spec.id,
    };
    COMMANDS.iter().filter(|spec| is_offered(spec, context)).map(entry).collect()
}

/// The ids of every command.
#[must_use]
pub fn command_ids() -> Vec<&'static str> {
    COMMANDS.iter().map(|c| c.id).collect()
}

/// What a command id does; `None` for an unknown id.
#[must_use]
pub fn command_action(id: &str) -> Option<PaletteAction> {
    COMMANDS.iter().find(|c| c.id == id).map(|c| spec_action(c.action))
}

/// The `$SRC` icon name of a kind.
#[must_use]
pub fn icon_for_kind(kind: DocumentKind) -> &'static str {
    // Only Word differs from its kind name
    match kind {
        DocumentKind::Word => "file",
        other => kind_id(other),
    }
}

/// Open documents as rankable entries; file names are not translated.
#[must_use]
pub fn document_entries(documents: &[&PaletteDocument]) -> Vec<RankableEntry<PaletteAction>> {
    // The kind is the keyword
    // The id is prefixed, so it cannot collide with a command or a recent file
    let entry = |d: &&PaletteDocument| RankableEntry {
        id: format!("doc:{}", d.id),
        title: d.name.clone(),
        keywords: Some(kind_id(d.kind).to_owned()),
        value: PaletteAction::Activate { doc_id: d.id.clone() },
    };
    documents.iter().map(entry).collect()
}

/// Recent files as rankable entries.
#[must_use]
pub fn recent_entries(recents: &[RecentFile]) -> Vec<RankableEntry<PaletteAction>> {
    recents.iter().map(|r| recent_entry(r, PaletteAction::Recent { source_id: r.source_id.clone() })).collect()
}

/// Inputs of [`build_sections`].
#[derive(Clone, Copy, Debug)]
pub struct PaletteInput<'a> {
    pub mode: PaletteMode,
    pub query: &'a str,
    pub documents: &'a [PaletteDocument],
    pub active_id: Option<&'a str>,
    pub recents: &'a [RecentFile],
    pub commands: CommandContext<'a>,
    /// Content hits already fetched for this query.
    pub hits: &'a [SearchHit],
}

/// The parts of a row that do not come from ranking.
struct Meta {
    icon: &'static str,
    shortcut: Option<&'static str>,
    action: PaletteAction,
}

/// Ranks entries and turns the best `limit` into rows.
fn ranked_rows<V: Clone>(
    group: PaletteGroup,
    query: &str,
    entries: &[RankableEntry<V>],
    limit: usize,
    meta_of: impl Fn(&V) -> Option<Meta>,
) -> Vec<PaletteRow> {
    // A blank query keeps the given order
    // An entry without meta is left out
    // Ranked entries carry the id, so the title is looked up in the ranked list
    let titles: HashMap<&str, &str> = entries.iter().map(|e| (e.id.as_str(), e.title.as_str())).collect();
    let options = RankEntriesOptions { limit: Some(limit), ..RankEntriesOptions::default() };
    rank_entries(query, entries, options)
        .into_iter()
        .filter_map(|r| {
            let meta = meta_of(&r.value)?;
            let title = titles.get(r.id.as_str()).copied().unwrap_or_default().to_owned();
            Some(PaletteRow {
                id: r.id,
                group,
                icon: meta.icon,
                title,
                title_marks: r.title_marks,
                detail: None,
                shortcut: meta.shortcut,
                snippet: None,
                signals: Vec::new(),
                action: meta.action,
            })
        })
        .collect()
}

/// The command group.
fn command_rows(input: &PaletteInput<'_>, typed: bool, limit: usize, t: Translate<'_>) -> Vec<PaletteRow> {
    // Icon and shortcut come from the table
    let mut pool = command_entries(&input.commands, t);
    // Before typing, a short fixed set
    if !typed {
        pool.retain(|e| DEFAULT_COMMAND_IDS.contains(&e.value));
    }
    ranked_rows(PaletteGroup::Commands, input.query, &pool, limit, |id| {
        let spec = COMMANDS.iter().find(|c| c.id == *id)?;
        Some(Meta { icon: spec.icon, shortcut: spec.shortcut, action: spec_action(spec.action) })
    })
}

/// The open documents, the shown one first.
fn document_rows(input: &PaletteInput<'_>, limit: usize) -> Vec<PaletteRow> {
    // The icon follows the document's kind
    let mut ordered: Vec<&PaletteDocument> = input.documents.iter().collect();
    // A stable sort keeps the tab order behind the shown document
    ordered.sort_by_key(|d| Some(d.id.as_str()) != input.active_id);
    ranked_rows(PaletteGroup::Documents, input.query, &document_entries(&ordered), limit, |action| {
        let PaletteAction::Activate { doc_id } = action else { return None };
        let doc = input.documents.iter().find(|d| d.id == *doc_id);
        let icon = doc.map_or("file", |d| icon_for_kind(d.kind));
        Some(Meta { icon, shortcut: None, action: action.clone() })
    })
}

/// The recent files.
fn recent_rows(input: &PaletteInput<'_>, limit: usize) -> Vec<PaletteRow> {
    // A recent file without a kind gets the plain file icon
    ranked_rows(PaletteGroup::Recent, input.query, &recent_entries(input.recents), limit, |action| {
        let PaletteAction::Recent { source_id } = action else { return None };
        let recent = input.recents.iter().find(|r| r.source_id == *source_id);
        let icon = recent.and_then(|r| r.kind).map_or("file", icon_for_kind);
        Some(Meta { icon, shortcut: None, action: action.clone() })
    })
}

/// A section, unless it has no rows.
fn section(group: PaletteGroup, key: &str, rows: Vec<PaletteRow>, t: Translate<'_>) -> Option<PaletteSection> {
    (!rows.is_empty()).then(|| PaletteSection { group, label: text(t, key), rows })
}

/// The sections to draw, in order, empty ones left out.
#[must_use]
pub fn build_sections(input: &PaletteInput<'_>, t: Translate<'_>) -> Vec<PaletteSection> {
    // A shorter list before anything is typed
    let hits = || input.hits.iter().map(|h| hit_row(h, t)).collect::<Vec<_>>();
    let content = |rows| section(PaletteGroup::Content, "ui.palette.group-content", rows, t);
    // The content palette shows only text hits
    if input.mode == PaletteMode::Content {
        return content(hits()).into_iter().collect();
    }
    let typed = !input.query.trim_matches(is_js_space).is_empty();
    let limit = if typed { GROUP_LIMIT } else { DEFAULT_LIST_LIMIT };
    let commands = command_rows(input, typed, limit, t);
    [
        section(PaletteGroup::Commands, "ui.palette.group-commands", commands, t),
        section(PaletteGroup::Documents, "ui.palette.group-documents", document_rows(input, limit), t),
        section(PaletteGroup::Recent, "ui.palette.group-recent", recent_rows(input, limit), t),
        // Hits of an older query are not shown before anything is typed
        content(if typed { hits() } else { Vec::new() }),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The row of a content hit: the document, where in it, and the excerpt.
#[must_use]
pub fn hit_row(hit: &SearchHit, t: Translate<'_>) -> PaletteRow {
    // The excerpt and its signals go along for drawing
    // The id is the passage's, so a re-ordered list keeps the same rows
    PaletteRow {
        id: format!("hit:{}", hit.id),
        group: PaletteGroup::Content,
        icon: icon_for_kind(hit.doc_kind),
        title: hit.doc_name.clone(),
        title_marks: Vec::new(),
        detail: Some(location_label(hit, t)),
        shortcut: None,
        snippet: Some(hit.snippet.clone()),
        signals: hit.matched_by.clone(),
        action: PaletteAction::Hit(Box::new(hit.clone())),
    }
}

/// "Page 3", "Slide 5, notes", "Budget, B7".
#[must_use]
pub fn location_label(hit: &SearchHit, t: Translate<'_>) -> String {
    // Numbers are shown from 1
    let number = |index: u32| Arg::Int(i64::from(index) + 1);
    match hit.location {
        // Each kind of place has its own message
        ChunkLocation::Page { index } => t("ui.palette.page", &[("page", number(index))]),
        ChunkLocation::Slide { index } => {
            let key = match hit.part {
                ChunkPart::Notes => "ui.palette.slide-notes",
                ChunkPart::Comment => "ui.palette.slide-comment",
                ChunkPart::Body => "ui.palette.slide",
            };
            t(key, &[("slide", number(index))])
        }
        // The sheet name is document content: a parameter, never a key
        ChunkLocation::Cell { row, col, .. } => {
            let sheet = Arg::Text(hit.title.as_deref().unwrap_or_default());
            t("ui.palette.cell", &[("sheet", sheet), ("cell", Arg::Text(&a1(row, col)))])
        }
    }
}

/// UTF-16 units `start..end` of a text, kept inside it.
fn slice(units: &[u16], start: usize, end: usize) -> String {
    String::from_utf16_lossy(units.get(start..end.min(units.len())).unwrap_or_default())
}

/// The word the find bar opens with: the first match of the excerpt.
#[must_use]
pub fn find_query_for(hit: &SearchHit) -> String {
    let units: Vec<u16> = hit.snippet.text.encode_utf16().collect();
    hit.snippet.marks.first().map_or_else(String::new, |m| slice(&units, m.start as usize, m.end as usize))
}

/// What a chosen hit asks of the document's screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingFind {
    pub query: String,
    pub location: ChunkLocation,
}

#[must_use]
pub fn pending_find_for(hit: &SearchHit) -> PendingFind {
    PendingFind { query: find_query_for(hit), location: hit.location }
}

/// A piece of a title or snippet, drawn as plain text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextPart {
    pub text: String,
    pub marked: bool,
}

/// Cuts a text at its marks (UTF-16 offsets).
#[must_use]
pub fn text_parts(value: &str, marks: &[TextRange]) -> Vec<TextPart> {
    let units: Vec<u16> = value.encode_utf16().collect();
    let part = |start, end, marked| TextPart { text: slice(&units, start, end), marked };
    let mut parts = Vec::new();
    // `at` is how much has been emitted
    let mut at = 0;
    for m in marks {
        // A bad range is clamped, never an error
        let start = (m.start as usize).max(at).min(units.len());
        let end = (m.end as usize).max(start).min(units.len());
        if start > at {
            parts.push(part(at, start, false));
        }
        if end > start {
            parts.push(part(start, end, true));
        }
        at = end;
    }
    // What follows the last mark
    if at < units.len() {
        parts.push(part(at, units.len(), false));
    }
    parts
}

/// The row after moving `delta` rows, wrapping; 0 without rows.
#[must_use]
pub fn move_active(index: i64, delta: i64, count: i64) -> i64 {
    // The remainder wraps a move past either end
    if count <= 0 {
        return 0;
    }
    index.saturating_add(delta).rem_euclid(count)
}

/// All rows in display order.
#[must_use]
pub fn flatten_sections(sections: &[PaletteSection]) -> Vec<&PaletteRow> {
    sections.iter().flat_map(|s| &s.rows).collect()
}

/// What the notes under the list are made from.
#[derive(Clone, Copy, Debug, Default)]
pub struct SearchStatus<'a> {
    pub pending: u32,
    pub failed: bool,
    pub truncated_query: bool,
    pub ignored: &'a [String],
    pub coverage: &'a [DocumentCoverage],
}

/// The notes under the list.
#[must_use]
pub fn status_lines(state: &SearchStatus<'_>, t: Translate<'_>) -> Vec<String> {
    let mut lines = Vec::new();
    // A failure first: the list above may be out of date
    if state.failed {
        lines.push(text(t, "ui.palette.failed"));
    }
    // Documents still being read: the list will grow
    if state.pending > 0 {
        lines.push(t("ui.palette.indexing", &[("count", Arg::Int(i64::from(state.pending)))]));
    }
    // A limit stopped some document: part of its text is not searchable
    if state.coverage.iter().any(|c| c.truncated) {
        lines.push(text(t, "ui.palette.partial"));
    }
    if state.truncated_query {
        lines.push(text(t, "ui.palette.truncated-query"));
    }
    // Unknown filters are shown as typed, never dropped in silence
    if !state.ignored.is_empty() {
        lines.push(t("ui.palette.ignored", &[("parts", Arg::Text(&state.ignored.join(" ")))]));
    }
    lines
}
