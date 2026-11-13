// The viewer API: everything a UI needs, addressed by document id, with plain serialisable data only.
// Apps never hold engine handles: they call this interface directly (in process) or through `@viewdocs/protocol`.
import type { Bitmap, DocumentInfo, DocumentKind, FindHit, LinkRegion, LinkTarget, OutlineItem, Pos, RecentFile, TextRun, ViewSettings, Warning } from "../domain/models.js";
import type { CellInfo, CellRange, CellView, SheetGeometry, SheetObjects, SheetSummary, StyleRecord } from "../domain/sheet.js";
import type { SearchIndexInfo, SearchRequest, SearchResponse, ViewerFindOptions } from "../domain/search.js";
import type { MediaItem, ShowStartOptions, ShowStep, SlideInfo } from "../domain/slides.js";
import type { PointPt, RectPt, SizePt } from "../domain/units.js";
import type { WordView } from "../domain/word.js";
import type { PdfView } from "../domain/pdf.js";
import type { ErrorDescription } from "../errors/index.js";
import type { PlatformCapabilities } from "../features/capabilities/capabilities.js";
import type { NavigationTarget } from "../features/links/navigation.js";
import type { OpenedFile, Unsubscribe } from "../interfaces/platform.js";
import type { PresenterData } from "./slide-show-service.js";
import type { ViewerDialog } from "./viewer-dialogs.js";

/** One open document as the UI sees it: metadata and counts, never the engine handle. */
export interface ViewerDocument {
  readonly id: string;
  readonly name: string;
  readonly sizeBytes: number;
  readonly kind: DocumentKind;
  readonly info: DocumentInfo;
  /** What the reader skipped or approximated, as it stands now: a Word document learns it truncated its pages only once it is laid out. */
  readonly warnings: readonly Warning[];
  /** The warnings that were not yet known when the open dialog showed its list (kinds that appeared after the first layout). */
  readonly lateWarnings?: readonly Warning[];
  readonly missingFonts: readonly string[];
  readonly changedOnDisk: boolean;
  /** Pages (word), slides (slides) or sheet tabs (sheet). */
  readonly count: number;
  /** Slide size in points (slides only). */
  readonly slideSize?: SizePt;
  /** Sheet tabs (sheet only). */
  readonly sheets?: readonly SheetSummary[];
  /** Current Word view (word only). */
  readonly word?: WordView;
  /** Current paper-only view (pdf, vector and design): the paper theme. */
  readonly pdf?: PdfView;
  /** Bumps whenever the engine view changes (page count or layout); UI caches key on it. */
  readonly revision: number;
}

/** The last open that failed, with enough to retry it. */
export interface ViewerFailure {
  readonly fileName: string;
  readonly file?: OpenedFile;
  readonly error: ErrorDescription;
}

/** A running slide show (one at a time). */
export interface ViewerShow {
  readonly docId: string;
  readonly step: ShowStep;
  /** Milliseconds since the epoch when this step began (transition and animation time base). */
  readonly stepStartedAt: number;
}

/** All state the UI renders. Pushed whole on every change: it is metadata only and small. */
export interface ViewerSnapshot {
  /** Increases on every change so the UI can drop stale snapshots. */
  readonly revision: number;
  readonly documents: readonly ViewerDocument[];
  readonly activeId: string | undefined;
  /** File names currently being opened. */
  readonly opening: readonly string[];
  readonly failure: ViewerFailure | undefined;
  readonly view: ViewSettings;
  readonly recents: readonly RecentFile[];
  readonly capabilities: PlatformCapabilities;
  /** The dialog to show now, if any. */
  readonly dialog: ViewerDialog | undefined;
  readonly show: ViewerShow | undefined;
  /** How many documents the search index is still reading, and a counter that changes with it (re-ask when it moves). */
  readonly searchIndex: SearchIndexInfo;
}

/** Text runs and link regions of one page or slide, in points. */
export interface PageContent {
  readonly runs: readonly TextRun[];
  readonly links: readonly LinkRegion[];
}

/** A highlight rectangle on a page or slide, in points. */
export interface SelectionRect {
  readonly page: number;
  readonly rect: RectPt;
}

/** All hits of a query plus where the cursor is. */
export interface SearchOutcome {
  readonly query: string;
  readonly hits: readonly FindHit[];
  /** 0-based index of the current hit; -1 before the first step. */
  readonly position: number;
}

/** The hit a next/previous step landed on. */
export interface SearchStep {
  readonly query: string;
  readonly total: number;
  readonly position: number;
  readonly current: FindHit | undefined;
}

/** What activating a link did; `navigate` carries where the UI should go. */
export type LinkResult =
  | { readonly result: "navigate"; readonly to: NavigationTarget }
  | { readonly result: "opened" | "declined" | "blocked" | "dead" };

/** Direction of a search step. */
export type SearchDirection = "next" | "previous";

/**
 * How much memory the host may give back: `background` (the window has been hidden or the user idle for a while) drops the
 * host's bitmap cache and the engine's decoded pictures; `suspend` (the system is going to sleep or the screen is locked) also
 * drops the sheet cell bands. Open documents and the search index are kept in both cases.
 */
export type MemoryReleaseLevel = "background" | "suspend";

/** The viewer API. Every async method accepts an `AbortSignal` last where it can take long (convention §7). */
export interface ViewerApi {
  /** Current state; `onChange` pushes the following ones. */
  snapshot(): Promise<ViewerSnapshot>;
  /** Subscribes to state changes. */
  onChange(listener: (snapshot: ViewerSnapshot) => void): Unsubscribe;

  // ---- documents -------------------------------------------------------------------------------
  /** Shows the file picker and opens the chosen files. */
  pickAndOpen(signal?: AbortSignal): Promise<void>;
  /** Opens files the host already knows (drag-drop, argv, open-file events). */
  openFiles(files: readonly OpenedFile[], signal?: AbortSignal): Promise<void>;
  /** Opens a recent file by its opaque source id. */
  openRecent(sourceId: string, signal?: AbortSignal): Promise<void>;
  /** Makes an open document the active one. */
  activate(docId: string): Promise<void>;
  /** Closes a document and frees its engine memory. */
  close(docId: string): Promise<void>;
  /** Re-reads a document from disk (offered when it changed). */
  reload(docId: string, signal?: AbortSignal): Promise<void>;
  /** Forgets the last failed open. */
  dismissFailure(): Promise<void>;
  /** Hides the "file changed on disk" notice of a document until the file changes again. */
  dismissChange(docId: string): Promise<void>;
  /** Answers the dialog `id` (password, yes/no, dismiss). */
  answerDialog(id: string, answer: string | boolean | undefined): Promise<void>;

  // ---- paged documents (Word, Slides) -----------------------------------------------------------
  /** Size in points of every page or slide (for layout without rendering). */
  pageSizes(docId: string): Promise<readonly SizePt[]>;
  /** Renders a page or slide at `scale` device pixels per point (served from the host cache when possible). */
  renderPage(docId: string, index: number, scale: number, signal?: AbortSignal): Promise<Bitmap>;
  /** Renders a rectangle of a Word page (a tile for high zoom). */
  renderTile(docId: string, page: number, scale: number, area: RectPt, signal?: AbortSignal): Promise<Bitmap>;
  /** A small preview for the thumbnail list; `scale` is device px per point (the list asks for its own width in device pixels so it is shown 1:1). */
  thumbnail(docId: string, index: number, scale?: number, signal?: AbortSignal): Promise<Bitmap>;
  /** Text runs and link regions for the text layer, selection and link hit areas. */
  pageContent(docId: string, index: number): Promise<PageContent>;
  /** Per-slide metadata (title, notes, hidden, transition…). */
  slideInfos(docId: string): Promise<readonly SlideInfo[]>;
  /** Embedded audio and video of a slide (played by the UI after a user gesture). */
  media(docId: string, index: number): Promise<readonly MediaItem[]>;

  // ---- selection and copy ----------------------------------------------------------------------
  /** Text position under a point on a page or slide. */
  positionAt(docId: string, index: number, pt: PointPt): Promise<Pos | undefined>;
  /** Sets a text selection and returns its highlight rectangles. */
  selectText(docId: string, anchor: Pos, focus: Pos): Promise<readonly SelectionRect[]>;
  /** Selects a cell range on a sheet. */
  selectCells(docId: string, sheet: number, range: CellRange): Promise<void>;
  /** Clears the selection. */
  clearSelection(docId: string): Promise<void>;
  /** Copies the selection to the clipboard; false when nothing is selected. */
  copySelection(docId: string): Promise<boolean>;

  // ---- search, outline, links -------------------------------------------------------------------
  /** Finds a query (a newer search cancels this one); an empty query clears. */
  search(docId: string, query: string, options: ViewerFindOptions, signal?: AbortSignal): Promise<SearchOutcome>;
  /** Moves to the next or previous hit, wrapping. */
  searchStep(docId: string, direction: SearchDirection): Promise<SearchStep>;
  /** Clears the search of a document. */
  clearSearch(docId: string): Promise<void>;
  /** Starts indexing every open document for hybrid search (and documents opened later); idempotent, returns at once. */
  prepareSearch(): Promise<void>;
  /** Hybrid search over the open documents (ADR 0025): ranked passages with snippets and per-document index coverage. */
  searchAll(request: SearchRequest, signal?: AbortSignal): Promise<SearchResponse>;
  /** Up to three alternative spellings of a query, drawn from one document's own words (empty until it is indexed). */
  suggest(docId: string, query: string): Promise<readonly string[]>;
  /** Headings, slide titles or sheet tabs as one tree. */
  outline(docId: string): Promise<readonly OutlineItem[]>;
  /** Applies the link policy: internal links navigate, external ones ask, unsafe ones are blocked. */
  activateLink(docId: string, target: LinkTarget): Promise<LinkResult>;

  // ---- sheets ----------------------------------------------------------------------------------
  /** Deduplicated cell styles; cells reference them by id. */
  sheetStyles(docId: string): Promise<readonly StyleRecord[]>;
  /** Widths, heights, freeze panes and merges of a sheet. */
  sheetGeometry(docId: string, sheet: number): Promise<SheetGeometry>;
  /** Cells inside a range (capped by `maxCellWindow`, served from the host's band cache). */
  sheetWindow(docId: string, sheet: number, range: CellRange): Promise<readonly CellView[]>;
  /** Charts, images, comments, links, sparklines of a sheet. */
  sheetObjects(docId: string, sheet: number): Promise<SheetObjects>;
  /** Formula, raw value and note of one cell. */
  cellInfo(docId: string, sheet: number, row: number, col: number): Promise<CellInfo>;
  /** Recalculates formulas (off by default; capability-gated). */
  recalc(docId: string, sheet: number | undefined, signal?: AbortSignal): Promise<void>;

  // ---- slide show ------------------------------------------------------------------------------
  /** Starts the show. */
  startShow(docId: string, options: ShowStartOptions): Promise<ShowStep>;
  /** Next click or slide; `undefined` once the show ended. */
  showNext(docId: string): Promise<ShowStep | undefined>;
  /** Previous click or slide. */
  showPrevious(docId: string): Promise<ShowStep | undefined>;
  /** Jumps to a slide. */
  showGoto(docId: string, slide: number): Promise<ShowStep | undefined>;
  /** The current frame at the current time (transition and animation progress). */
  showFrame(docId: string, scale: number, signal?: AbortSignal): Promise<Bitmap | undefined>;
  /** Notes, next slide and elapsed time. */
  showPresenter(docId: string): Promise<PresenterData | undefined>;
  /** Ends the show. */
  stopShow(docId: string): Promise<void>;

  // ---- view and settings -----------------------------------------------------------------------
  /** Changes the Word view (mode, markup, field codes, paper): the engine re-lays out. */
  setWordView(docId: string, patch: Partial<WordView>): Promise<void>;
  /** Updates persisted view preferences. */
  updateView(patch: Partial<ViewSettings>): Promise<void>;
  /** Clears the recent list. */
  clearRecents(): Promise<void>;

  // ---- memory ----------------------------------------------------------------------------------
  /** Gives back what can be rebuilt (see `MemoryReleaseLevel`); nothing the user can see changes, and what is needed again is made again. */
  releaseMemory(level: MemoryReleaseLevel): Promise<void>;
}
