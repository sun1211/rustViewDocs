// The command palette as pure logic: which commands exist for the current document, how its rows are assembled from the app's
// own lists and from content hits, how a hit is labelled, and what choosing it asks for. The component only renders these.
// Ranking is core's (`rankEntries`, the same engine as document search); nothing here scores anything.
import type { DocumentKind, RecentFile, SearchHit, SearchSignal, Snippet, TextRange, ViewSettings } from "@viewdocs/core/domain";
import { a1, isFeatureVisible, rankEntries, type PlatformCapabilities, type RankableEntry } from "@viewdocs/core/features";
import type { ViewerDocument } from "@viewdocs/core/services";
import type { PendingFind, WorkspaceSearchState } from "@viewdocs/react";
import type { IconName } from "../icons/icon.js";
import { t } from "../i18n.js";
import type { Command } from "./keys.js";

/** Which palette was opened: everything (Ctrl/Cmd+K) or only the text of the open documents (Ctrl/Cmd+Shift+F). */
export type PaletteMode = "all" | "content";

/** What choosing a row asks the app shell to do. */
export type PaletteAction =
  | { readonly kind: "command"; readonly command: Command }
  | { readonly kind: "panel"; readonly panel: "info" | "shortcuts" }
  | { readonly kind: "theme"; readonly theme: ViewSettings["appTheme"] }
  | { readonly kind: "activate"; readonly docId: string }
  | { readonly kind: "recent"; readonly sourceId: string }
  | { readonly kind: "hit"; readonly hit: SearchHit };

/** The sections of the palette, in display order. */
export type PaletteGroup = "commands" | "documents" | "recent" | "content";

/** One row as the component draws it. */
export interface PaletteRow {
  readonly id: string;
  readonly group: PaletteGroup;
  readonly icon: IconName;
  readonly title: string;
  /** Ranges of `title` that matched the query. */
  readonly titleMarks: readonly TextRange[];
  /** Second line or right-hand text: where a hit is, what kind a document is. */
  readonly detail: string | undefined;
  readonly shortcut: string | undefined;
  /** The excerpt of a content hit. */
  readonly snippet: Snippet | undefined;
  /** The signals that found a content hit, for the small badges. */
  readonly signals: readonly SearchSignal[];
  readonly action: PaletteAction;
}

/** A titled run of rows. */
export interface PaletteSection {
  readonly group: PaletteGroup;
  readonly label: string;
  readonly rows: readonly PaletteRow[];
}

/** What decides which commands are offered. */
export interface CommandContext {
  readonly kind: DocumentKind | undefined;
  readonly documentCount: number;
  readonly capabilities: PlatformCapabilities | undefined;
  readonly canFullscreen: boolean;
  /** An embedding shell owns tabs, opening and the theme: those commands are left out. */
  readonly embedded?: boolean;
}

/** One command the palette can offer. */
interface CommandSpec {
  readonly id: string;
  readonly action: PaletteAction;
  readonly icon: IconName;
  readonly shortcut?: string;
  /** True when the command acts on the shown document. */
  readonly needsDocument: boolean;
  /** The kinds it applies to (all when absent). */
  readonly kinds?: readonly DocumentKind[];
  /** A further condition on the platform, the number of documents or the window. */
  readonly when?: (ctx: CommandContext) => boolean;
  /** True for commands an embedding shell provides itself (open, tabs, theme). */
  readonly hostOwned?: boolean;
}

const PAGED_KINDS: readonly DocumentKind[] = ["word", "pdf", "vector", "design", "slides"];
const FIT_KINDS: readonly DocumentKind[] = ["word", "pdf", "vector", "design", "slides"];

/** Every command the palette knows; titles and keywords come from the catalog (`ui.command.<id>`). */
const COMMANDS: readonly CommandSpec[] = [
  { id: "open", action: { kind: "command", command: "open" }, icon: "folder", shortcut: "Ctrl/⌘ O", needsDocument: false, hostOwned: true },
  { id: "search", action: { kind: "command", command: "search" }, icon: "search", shortcut: "Ctrl/⌘ F", needsDocument: true },
  { id: "search-all", action: { kind: "command", command: "search-all" }, icon: "search", shortcut: "Ctrl/⌘ Shift+F", needsDocument: false, when: (c) => c.documentCount > 0, hostOwned: true },
  { id: "goto", action: { kind: "command", command: "goto" }, icon: "right", shortcut: "Ctrl/⌘ G", needsDocument: true },
  { id: "close-tab", action: { kind: "command", command: "close-tab" }, icon: "close", shortcut: "Ctrl/⌘ W", needsDocument: true, hostOwned: true },
  { id: "next-tab", action: { kind: "command", command: "next-tab" }, icon: "right", shortcut: "Ctrl/⌘ Tab", needsDocument: true, when: (c) => c.documentCount > 1, hostOwned: true },
  { id: "previous-tab", action: { kind: "command", command: "previous-tab" }, icon: "left", shortcut: "Ctrl/⌘ Shift+Tab", needsDocument: true, when: (c) => c.documentCount > 1, hostOwned: true },
  { id: "zoom-in", action: { kind: "command", command: "zoom-in" }, icon: "plus", shortcut: "Ctrl/⌘ +", needsDocument: true },
  { id: "zoom-out", action: { kind: "command", command: "zoom-out" }, icon: "minus", shortcut: "Ctrl/⌘ –", needsDocument: true },
  { id: "zoom-actual", action: { kind: "command", command: "zoom-actual" }, icon: "full", shortcut: "0", needsDocument: true },
  { id: "fit-width", action: { kind: "command", command: "fit-width" }, icon: "full", shortcut: "1", needsDocument: true, kinds: FIT_KINDS },
  { id: "fit-page", action: { kind: "command", command: "fit-page" }, icon: "full", shortcut: "2", needsDocument: true, kinds: FIT_KINDS },
  { id: "toggle-sidebar", action: { kind: "command", command: "toggle-sidebar" }, icon: "thumbs", shortcut: "F4", needsDocument: true },
  { id: "fullscreen", action: { kind: "command", command: "fullscreen" }, icon: "full", shortcut: "F11", needsDocument: true, kinds: PAGED_KINDS.concat("sheet"), when: (c) => c.canFullscreen },
  { id: "present", action: { kind: "command", command: "present" }, icon: "play", shortcut: "F5", needsDocument: true, kinds: ["slides"], when: (c) => c.capabilities === undefined || isFeatureVisible(c.capabilities, "slides.show") },
  { id: "toggle-notes", action: { kind: "command", command: "toggle-notes" }, icon: "notes", shortcut: "N", needsDocument: true, kinds: ["slides"] },
  { id: "toggle-grid", action: { kind: "command", command: "toggle-grid" }, icon: "grid", shortcut: "G", needsDocument: true, kinds: ["slides"] },
  { id: "properties", action: { kind: "panel", panel: "info" }, icon: "info", needsDocument: true },
  { id: "shortcuts", action: { kind: "panel", panel: "shortcuts" }, icon: "keyboard", needsDocument: false },
  { id: "theme-light", action: { kind: "theme", theme: "light" }, icon: "theme", needsDocument: false, hostOwned: true },
  { id: "theme-dark", action: { kind: "theme", theme: "dark" }, icon: "theme", needsDocument: false, hostOwned: true },
  { id: "theme-system", action: { kind: "theme", theme: "system" }, icon: "theme", needsDocument: false, hostOwned: true },
];

/** Commands shown before anything is typed (the rest appear as soon as the user types). */
const DEFAULT_COMMAND_IDS: readonly string[] = ["open", "search", "search-all", "goto", "zoom-in", "zoom-out", "toggle-sidebar", "shortcuts"];

/** Rows kept per group while a query is typed (content hits have their own paging). */
const GROUP_LIMIT = 6;
/** Recent files and documents shown before anything is typed. */
const DEFAULT_LIST_LIMIT = 5;

/** The commands that apply now, as rankable entries (translated title, translated keywords). */
export function commandEntries(ctx: CommandContext): RankableEntry<PaletteAction & { readonly specId: string }>[] {
  const out: RankableEntry<PaletteAction & { readonly specId: string }>[] = [];
  for (const spec of COMMANDS) {
    // A command that acts on the shown document needs one, of a kind it applies to
    if (spec.needsDocument && ctx.kind === undefined) continue;
    if (spec.kinds !== undefined && (ctx.kind === undefined || !spec.kinds.includes(ctx.kind))) continue;
    // An embedding shell provides open, tabs and the theme itself
    if (spec.hostOwned === true && ctx.embedded === true) continue;
    // A further condition (platform support, several tabs open) can still rule it out
    if (spec.when !== undefined && !spec.when(ctx)) continue;
    out.push({ id: `command:${spec.id}`, title: t(`ui.command.${spec.id}`), keywords: t(`ui.command.${spec.id}-keywords`), value: { ...spec.action, specId: spec.id } });
  }
  return out;
}

/** The ids of every command (for tests that check each has a translation and a unique id). */
export function commandIds(): readonly string[] {
  return COMMANDS.map((c) => c.id);
}

/** The icon of a document kind. */
export function iconForKind(kind: DocumentKind): IconName {
  // One icon per kind; the switch is exhaustive, so a new kind fails to compile until it has one
  // The icons are the ones the home screen and the tabs already use
  switch (kind) {
    case "sheet": return "sheet";
    case "slides": return "slides";
    case "pdf": return "pdf";
    case "vector": return "vector";
    case "design": return "design";
    case "word": return "file";
  }
}

/** Open documents as rankable entries; the title is the file name (document names are not translated). */
export function documentEntries(docs: readonly ViewerDocument[]): RankableEntry<PaletteAction>[] {
  return docs.map((d) => ({ id: `doc:${d.id}`, title: d.name, keywords: d.kind, value: { kind: "activate", docId: d.id } }));
}

/** Recent files as rankable entries. */
export function recentEntries(recents: readonly RecentFile[]): RankableEntry<PaletteAction>[] {
  return recents.map((r) => ({ id: `recent:${r.sourceId}`, title: r.name, keywords: r.kind ?? "", value: { kind: "recent", sourceId: r.sourceId } }));
}

/** Inputs of `buildSections`. */
export interface PaletteInput {
  readonly mode: PaletteMode;
  readonly query: string;
  readonly documents: readonly ViewerDocument[];
  readonly activeId: string | undefined;
  readonly recents: readonly RecentFile[];
  readonly commands: CommandContext;
  /** Content hits already fetched for this query. */
  readonly hits: readonly SearchHit[];
}

/** The sections to draw, in order, with empty ones left out. */
export function buildSections(input: PaletteInput): readonly PaletteSection[] {
  // The content palette shows only text hits
  if (input.mode === "content") return nonEmpty([{ group: "content", label: t("ui.palette.group-content"), rows: input.hits.map(hitRow) }]);
  const typed = input.query.trim() !== "";
  // Before anything is typed: a short list of useful commands, then the open documents and the recent files
  const limit = typed ? GROUP_LIMIT : DEFAULT_LIST_LIMIT;
  const all = commandEntries(input.commands);
  const commandPool = typed ? all : all.filter((e) => DEFAULT_COMMAND_IDS.includes(e.value.specId));
  const commands = rankedRows("commands", input.query, commandPool, limit, (v) => commandMeta(v), (v) => commandAction(v));
  const documents = rankedRows("documents", input.query, documentEntries(orderDocuments(input.documents, input.activeId)), limit, (v) => documentMeta(v, input.documents));
  const recents = rankedRows("recent", input.query, recentEntries(input.recents), limit, (v) => recentMeta(v, input.recents));
  return nonEmpty([
    { group: "commands", label: t("ui.palette.group-commands"), rows: commands },
    { group: "documents", label: t("ui.palette.group-documents"), rows: documents },
    { group: "recent", label: t("ui.palette.group-recent"), rows: recents },
    { group: "content", label: t("ui.palette.group-content"), rows: typed ? input.hits.map(hitRow) : [] },
  ]);
}

/** Keeps the sections that have rows. */
function nonEmpty(sections: readonly PaletteSection[]): readonly PaletteSection[] {
  return sections.filter((s) => s.rows.length > 0);
}

/** The shown document first, then the others in tab order (so an empty query lists the current one on top). */
function orderDocuments(docs: readonly ViewerDocument[], activeId: string | undefined): readonly ViewerDocument[] {
  const active = docs.find((d) => d.id === activeId);
  return active ? [active, ...docs.filter((d) => d.id !== activeId)] : docs;
}

/** Icon, shortcut and detail of an entry row. */
interface RowMeta { readonly icon: IconName; readonly shortcut: string | undefined; readonly detail: string | undefined }

/** The action of a command entry without the id tag it carries for lookups. */
function commandAction(entry: PaletteAction & { readonly specId: string }): PaletteAction {
  return COMMANDS.find((c) => c.id === entry.specId)?.action ?? entry;
}

/** Meta of a command row. */
function commandMeta(action: PaletteAction & { readonly specId: string }): RowMeta {
  const spec = COMMANDS.find((c) => c.id === action.specId);
  return { icon: spec?.icon ?? "search", shortcut: spec?.shortcut, detail: undefined };
}

/** Meta of an open-document row: its kind's icon and a short kind name. */
function documentMeta(action: PaletteAction, docs: readonly ViewerDocument[]): RowMeta {
  const doc = action.kind === "activate" ? docs.find((d) => d.id === action.docId) : undefined;
  return { icon: doc ? iconForKind(doc.kind) : "file", shortcut: undefined, detail: undefined };
}

/** Meta of a recent-file row. */
function recentMeta(action: PaletteAction, recents: readonly RecentFile[]): RowMeta {
  const recent = action.kind === "recent" ? recents.find((r) => r.sourceId === action.sourceId) : undefined;
  return { icon: recent?.kind ? iconForKind(recent.kind) : "file", shortcut: undefined, detail: undefined };
}

/** Ranks entries for the query (blank keeps their order) and turns the best `limit` into rows. */
function rankedRows<V extends PaletteAction>(group: PaletteGroup, query: string, entries: readonly RankableEntry<V>[], limit: number, metaOf: (value: V) => RowMeta, actionOf: (value: V) => PaletteAction = (value) => value): PaletteRow[] {
  // Ranked entries carry the id, not the title, so the title is looked up from the list that was ranked
  const byId = new Map(entries.map((e) => [e.id, e]));
  return rankEntries(query, entries, { limit }).map((r) => {
    const meta = metaOf(r.value);
    return { id: r.id, group, icon: meta.icon, title: byId.get(r.id)?.title ?? "", titleMarks: r.titleMarks, detail: meta.detail, shortcut: meta.shortcut, snippet: undefined, signals: [], action: actionOf(r.value) };
  });
}

/** A row for a content hit: the document, where in it, and the excerpt. */
export function hitRow(hit: SearchHit): PaletteRow {
  // The row id is the passage id, so a re-ordered list keeps the same rows
  return {
    id: `hit:${hit.id}`, group: "content", icon: iconForKind(hit.docKind), title: hit.docName, titleMarks: [], detail: locationLabel(hit),
    shortcut: undefined, snippet: hit.snippet, signals: hit.matchedBy, action: { kind: "hit", hit },
  };
}

/** "Page 3", "Slide 5, notes", "Budget, B7": where a hit is, in words. */
export function locationLabel(hit: SearchHit): string {
  // Where a hit is depends on the kind of place: a page, a slide (and part of it) or a cell
  const loc = hit.location;
  switch (loc.kind) {
    case "page":
      return t("ui.palette.page", { page: loc.index + 1 });
    case "slide":
      return t(slideKey(hit.part), { slide: loc.index + 1 });
    case "cell":
      // The sheet's name is document content: it goes in as a parameter, never as a key
      return t("ui.palette.cell", { sheet: hit.title ?? "", cell: a1(loc.row, loc.col) });
  }
}

/** The message for a slide location by the part of the slide the hit is in. */
function slideKey(part: SearchHit["part"]): string {
  if (part === "notes") return "ui.palette.slide-notes";
  if (part === "comment") return "ui.palette.slide-comment";
  return "ui.palette.slide";
}

/** The word the find bar opens with: the first matched word of the excerpt, which really occurs in the document. */
export function findQueryFor(hit: SearchHit): string {
  const mark = hit.snippet.marks[0];
  if (mark === undefined) return "";
  return hit.snippet.text.slice(mark.start, mark.end);
}

/** What the document's screen is asked to show when a content hit is chosen. */
export function pendingFindFor(hit: SearchHit): PendingFind {
  return { query: findQueryFor(hit), location: hit.location };
}

/** The pieces of a snippet or title, each saying whether it is a match (rendered as plain spans: the text is never HTML). */
export function textParts(text: string, marks: readonly TextRange[]): ReadonlyArray<{ readonly text: string; readonly marked: boolean }> {
  // `at` is how much of the text has been emitted so far
  const parts: Array<{ text: string; marked: boolean }> = [];
  let at = 0;
  for (const m of marks) {
    // Marks are sorted and inside the text; clamp anyway so a bad range can never throw
    const start = Math.min(Math.max(m.start, at), text.length);
    const end = Math.min(Math.max(m.end, start), text.length);
    if (start > at) parts.push({ text: text.slice(at, start), marked: false });
    if (end > start) parts.push({ text: text.slice(start, end), marked: true });
    at = end;
  }
  if (at < text.length) parts.push({ text: text.slice(at), marked: false });
  return parts;
}

/** The index after moving `delta` rows, wrapping at both ends; 0 when there are no rows. */
export function moveActive(index: number, delta: number, count: number): number {
  if (count <= 0) return 0;
  return (((index + delta) % count) + count) % count;
}

/** Rows of all sections in display order (what the arrow keys walk through). */
export function flattenSections(sections: readonly PaletteSection[]): readonly PaletteRow[] {
  return sections.flatMap((s) => s.rows);
}

/** The notes shown under the list: indexing progress, a failure, a shortened query, query parts that were not understood. */
export function statusLines(state: Pick<WorkspaceSearchState, "pending" | "failed" | "truncatedQuery" | "ignored" | "coverage">): readonly string[] {
  const lines: string[] = [];
  // A failed search is said first: the list above it may be out of date
  if (state.failed) lines.push(t("ui.palette.failed"));
  // Documents still being read: results may be missing, and the list will grow
  if (state.pending > 0) lines.push(t("ui.palette.indexing", { count: state.pending }));
  // A limit stopped indexing of some document: part of its text is not searchable
  if (state.coverage.some((c) => c.truncated)) lines.push(t("ui.palette.partial"));
  if (state.truncatedQuery) lines.push(t("ui.palette.truncated-query"));
  // Unknown filters are shown as typed, never silently dropped (the query text is the user's own, so it may be shown)
  if (state.ignored.length > 0) lines.push(t("ui.palette.ignored", { parts: state.ignored.join(" ") }));
  return lines;
}

/** The recent files that match `query` (typos and word starts included), best first; a blank query returns them all unchanged. */
export function filterRecents(recents: readonly RecentFile[], query: string): readonly RecentFile[] {
  if (query.trim() === "") return recents;
  // Ranking keys on the opaque source id, so two recents with the same name stay two rows
  const byId = new Map(recents.map((r) => [r.sourceId, r]));
  const out: RecentFile[] = [];
  for (const ranked of rankEntries(query, recentEntries(recents))) {
    // Entries come back in rank order; each one points at its recent file by source id
    const action = ranked.value;
    const recent = action.kind === "recent" ? byId.get(action.sourceId) : undefined;
    if (recent) out.push(recent);
  }
  return out;
}
