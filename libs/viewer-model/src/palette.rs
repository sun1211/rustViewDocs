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
    todo!()
}

/// A message without parameters.
fn text(t: Translate<'_>, key: &str) -> String {
    todo!()
}

/// Whether a command applies now.
fn is_offered(spec: &CommandSpec, context: &CommandContext<'_>) -> bool {
    todo!()
}

/// The commands that apply, as rankable entries; the value is the command id.
#[must_use]
pub fn command_entries(context: &CommandContext<'_>, t: Translate<'_>) -> Vec<RankableEntry<&'static str>> {
    todo!()
}

/// The ids of every command.
#[must_use]
pub fn command_ids() -> Vec<&'static str> {
    todo!()
}

/// What a command id does; `None` for an unknown id.
#[must_use]
pub fn command_action(id: &str) -> Option<PaletteAction> {
    todo!()
}

/// The `$SRC` icon name of a kind.
#[must_use]
pub fn icon_for_kind(kind: DocumentKind) -> &'static str {
    todo!()
}

/// Open documents as rankable entries; file names are not translated.
#[must_use]
pub fn document_entries(documents: &[&PaletteDocument]) -> Vec<RankableEntry<PaletteAction>> {
    todo!()
}

/// Recent files as rankable entries.
#[must_use]
pub fn recent_entries(recents: &[RecentFile]) -> Vec<RankableEntry<PaletteAction>> {
    todo!()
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
    todo!()
}

/// The command group.
fn command_rows(input: &PaletteInput<'_>, typed: bool, limit: usize, t: Translate<'_>) -> Vec<PaletteRow> {
    todo!()
}

/// The open documents, the shown one first.
fn document_rows(input: &PaletteInput<'_>, limit: usize) -> Vec<PaletteRow> {
    todo!()
}

/// The recent files.
fn recent_rows(input: &PaletteInput<'_>, limit: usize) -> Vec<PaletteRow> {
    todo!()
}

/// A section, unless it has no rows.
fn section(group: PaletteGroup, key: &str, rows: Vec<PaletteRow>, t: Translate<'_>) -> Option<PaletteSection> {
    todo!()
}

/// The sections to draw, in order, empty ones left out.
#[must_use]
pub fn build_sections(input: &PaletteInput<'_>, t: Translate<'_>) -> Vec<PaletteSection> {
    todo!()
}

/// The row of a content hit: the document, where in it, and the excerpt.
#[must_use]
pub fn hit_row(hit: &SearchHit, t: Translate<'_>) -> PaletteRow {
    todo!()
}

/// "Page 3", "Slide 5, notes", "Budget, B7".
#[must_use]
pub fn location_label(hit: &SearchHit, t: Translate<'_>) -> String {
    todo!()
}

/// UTF-16 units `start..end` of a text, kept inside it.
fn slice(units: &[u16], start: usize, end: usize) -> String {
    todo!()
}

/// The word the find bar opens with: the first match of the excerpt.
#[must_use]
pub fn find_query_for(hit: &SearchHit) -> String {
    todo!()
}

/// What a chosen hit asks of the document's screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingFind {
    pub query: String,
    pub location: ChunkLocation,
}

#[must_use]
pub fn pending_find_for(hit: &SearchHit) -> PendingFind {
    todo!()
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
    todo!()
}

/// The row after moving `delta` rows, wrapping; 0 without rows.
#[must_use]
pub fn move_active(index: i64, delta: i64, count: i64) -> i64 {
    todo!()
}

/// All rows in display order.
#[must_use]
pub fn flatten_sections(sections: &[PaletteSection]) -> Vec<&PaletteRow> {
    todo!()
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
    todo!()
}
