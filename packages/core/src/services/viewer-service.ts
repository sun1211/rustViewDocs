// The viewer facade: implements `ViewerApi` over the document, render, view, sheet, selection, search, outline, link and
// slide-show services, so a UI never touches an engine handle (architect §4.6, convention §0.1).
// Engine: $WORDCRAFT engine/io.rs (open), $GRIDCRAFT engine/io.rs (open), $DECKCRAFT engine/cmd/file.rs (open).
import { assertNever } from "../domain/assert-never.js";
import { DOCUMENT_KINDS, type Bitmap, type FindHit, type LinkTarget, type OpenLimits, type OutlineItem, type Pos, type ViewSettings, type Warning } from "../domain/models.js";
import type { CellInfo, CellRange, CellView, SheetGeometry, SheetObjects, StyleRecord } from "../domain/sheet.js";
import type { SearchRequest, SearchResponse, ViewerFindOptions } from "../domain/search.js";
import type { MediaItem, ShowStartOptions, ShowStep, SlideInfo } from "../domain/slides.js";
import type { PointPt, RectPt, SizePt } from "../domain/units.js";
import type { WordView } from "../domain/word.js";
import { CancelledError, NotFoundError, ValidationError, describeError, isCancelled } from "../errors/index.js";
import type { PlatformCapabilities } from "../features/capabilities/capabilities.js";
import { pickActiveAfterClose } from "../features/tabs/tabs.js";
import { pageCountOf, pageSizeOf, type PagedHandle, type TextPagedHandle } from "../features/paged-view/handles.js";
import type { EngineDocument, SlidesHandle } from "../interfaces/document-engine.js";
import type { FileSource, OpenedFile, Unsubscribe } from "../interfaces/platform.js";
import type { DocumentEvent, DocumentService, OpenDocument } from "./document-service.js";
import { Emitter } from "./events.js";
import type { HybridSearchService } from "./hybrid-search-service.js";
import type { IndexableDocument, IndexingService } from "./indexing-service.js";
import type { LinkService } from "./link-service.js";
import type { OutlineService } from "./outline-service.js";
import type { RecentFilesService } from "./recent-files-service.js";
import type { RenderService } from "./render-service.js";
import type { SearchService } from "./search-service.js";
import type { SelectionService } from "./selection-service.js";
import type { SettingsService } from "./settings-service.js";
import type { SheetService } from "./sheet-service.js";
import type { PresenterData, SlideShowService } from "./slide-show-service.js";
import type { ViewService } from "./view-service.js";
import type { DialogQueue } from "./viewer-dialogs.js";
import type { LinkResult, MemoryReleaseLevel, PageContent, SearchDirection, SearchOutcome, SearchStep, SelectionRect, ViewerApi, ViewerDocument, ViewerFailure, ViewerShow, ViewerSnapshot } from "./viewer-api.js";

/** Collaborators of the facade; `createViewer` builds them once for every app. */
export interface ViewerDeps {
  readonly documents: DocumentService;
  readonly render: RenderService;
  readonly views: ViewService;
  readonly sheets: SheetService;
  readonly selection: SelectionService;
  readonly search: SearchService;
  /** Hybrid search: the in-memory index of the open documents and the queries over it (ADR 0025). */
  readonly indexing: IndexingService;
  readonly hybrid: HybridSearchService;
  readonly outline: OutlineService;
  readonly links: LinkService;
  readonly show: SlideShowService;
  readonly settings: SettingsService;
  readonly recents: RecentFilesService;
  readonly files: FileSource;
  readonly dialogs: DialogQueue;
  readonly capabilities: PlatformCapabilities;
  readonly limits: OpenLimits;
  /** Asks the engine to drop what it can rebuild (its decoded pictures); absent for an engine without such caches. */
  readonly releaseEngineMemory?: () => void;
}

/** What a host can read about the caches of the services, for diagnostics and the end-to-end probes (not part of the viewer API). */
export interface ViewerCacheStats {
  /** Bytes of rendered pages, thumbnails and tiles held by the host. */
  readonly renderBytes: number;
}

/** Documents are addressed by id; this is the one place that turns an id into an engine handle. */
export class ViewerService implements ViewerApi {
  private readonly changes = new Emitter<ViewerSnapshot>();
  private readonly revisions = new Map<string, number>();
  private readonly sizes = new Map<string, readonly SizePt[]>();
  private activeId: string | undefined;
  /** The late warning codes of each document as of the last snapshot (comma-joined), to see when layout adds one. */
  private readonly lateCodes = new Map<string, string>();
  /** Which tab takes over when a document closes, decided before the list changes (closed id → next id). */
  private readonly closeNext = new Map<string, string | undefined>();
  private failure: ViewerFailure | undefined;
  private opening: readonly string[] = [];
  private lastAttempt: OpenedFile | undefined;
  private showState: ViewerShow | undefined;
  private revision = 0;
  private publishQueued = false;
  /** True once the user has used search: documents opened from then on are indexed without being asked. */
  private searchWarm = false;
  /** Changes whenever an index changes state, so the UI knows to ask again. */
  private indexRevision = 0;

  constructor(private readonly deps: ViewerDeps) {
    // 1. Document lifecycle drives the list, the active document and the failure state
    deps.documents.onEvent((e) => this.onDocumentEvent(e));
    // 2. Dialog queue changes (password asked, answered…) reach the UI through the snapshot
    deps.dialogs.onChange(() => this.publish());
    // 3. Index progress (started, finished, dropped) reaches the UI through the snapshot
    deps.indexing.onChange(() => { this.indexRevision += 1; this.publish(); });
    // 4. Slide-show steps (including timer-driven ones) update the show state
    deps.show.onEvent((e) => {
      this.showState = e.type === "step" ? { docId: e.docId, step: e.step, stepStartedAt: e.startedAt } : undefined;
      this.publish();
    });
  }

  // ---- state ------------------------------------------------------------------------------------

  /** Current state. */
  async snapshot(): Promise<ViewerSnapshot> { return this.buildSnapshot(); }

  /** Subscribes to state changes. */
  onChange(listener: (snapshot: ViewerSnapshot) => void): Unsubscribe { return this.changes.on(listener); }

  /** Builds the snapshot from the services' current state. */
  private buildSnapshot(): ViewerSnapshot {
    // Everything the UI renders comes from service state, never from engine handles
    // Documents are described one by one; settings and recents are read as they are now
    const { documents, settings, recents, dialogs, capabilities } = this.deps;
    return {
      revision: this.revision,
      documents: documents.list().map((d) => this.describe(d)),
      activeId: this.activeId,
      opening: this.opening,
      failure: this.failure,
      view: settings.view,
      recents: recents.list(),
      capabilities,
      dialog: dialogs.current(),
      show: this.showState,
      searchIndex: { pending: this.deps.indexing.pending(), revision: this.indexRevision },
    };
  }

  /** Metadata of one open document; counts come from the handle, content never does. */
  private describe(d: OpenDocument): ViewerDocument {
    // Word documents report the view that the engine was last given
    const h = d.handle;
    // Word and sheet warnings are read from the handle as they stand now: layout can add one (pages-truncated) after the open dialog
    // listed its own, and a workbook reads its other sheets when they are first shown (one that cannot be read adds sheet-skipped).
    // What the dialog could not have listed is `lateWarnings`, which the UI turns into a notice. Every other kind keeps the list of the
    // open dialog: a deck learns its substituted fonts and a PDF its skipped images as pages are drawn, and that never was a notice
    const late = this.lateOf(d);
    const live = h.kind === "word" || h.kind === "sheet" ? h.warnings : d.warnings;
    this.lateCodes.set(d.id, lateKey(late));
    const base = { id: d.id, name: d.file.name, sizeBytes: d.file.size, kind: d.kind, info: d.info, warnings: live, ...(late.length ? { lateWarnings: late } : {}), missingFonts: d.missingFonts, changedOnDisk: this.changedOnDisk.has(d.id), revision: this.revisions.get(d.id) ?? 0 };
    // Counts and kind-specific fields depend on the handle type
    switch (h.kind) {
      case "word": return { ...base, count: h.pageCount, word: this.deps.views.get(d.id)?.word ?? { mode: "print", markup: true, fieldCodes: false, paper: "light" } };
      case "pdf":
      case "vector":
      case "design": return { ...base, count: h.pageCount, pdf: { paper: this.deps.views.get(d.id)?.word.paper ?? "light" } };
      case "slides": return { ...base, count: h.slideCount, slideSize: h.slideSize };
      case "sheet": return { ...base, count: h.sheets.length, sheets: h.sheets };
      default: return assertNever(h);
    }
  }

  private readonly changedOnDisk = new Set<string>();

  /** Emits one snapshot per tick however many changes happened in it (coalescing keeps the UI calm). */
  private publish(): void {
    // Several changes in one tick (open, dialog, recents) produce one snapshot
    // Bump now so a snapshot built later in the tick is newer than the last one sent
    this.revision += 1;
    if (this.publishQueued) return;
    this.publishQueued = true;
    queueMicrotask(() => {
      this.publishQueued = false;
      this.changes.emit(this.buildSnapshot());
    });
  }

  /** Reacts to document lifecycle events (state transitions opening → open | failed, open → closed). */
  private onDocumentEvent(e: DocumentEvent): void {
    switch (e.type) {
      case "opening":
        // Show progress for the file, and forget an older failure
        this.opening = [...this.opening, e.fileName];
        this.failure = undefined;
        break;
      case "opened":
        // Register the view before the first render, then make the document active
        this.opening = removeOne(this.opening, e.doc.file.name);
        this.attachView(e.doc);
        this.activeId = e.doc.id;
        // Once search is in use, a new document becomes searchable without a further request
        this.indexIfWarm(e.doc);
        break;
      case "failed":
        // Cancellation is not an error for the UI (convention §10)
        this.opening = removeOne(this.opening, e.fileName);
        if (!isCancelled(e.error)) {
          this.failure = { fileName: e.fileName, error: describeError(e.error), ...(this.lastAttempt ? { file: this.lastAttempt } : {}) };
        }
        break;
      case "closed":
        this.dropDocument(e.id);
        break;
      case "changed-on-disk":
        this.changedOnDisk.add(e.id);
        break;
      case "reloaded":
        // The new document replaces the old one; the old one's "closed" event already cleaned up
        this.changedOnDisk.delete(e.previousId);
        this.activeId = e.doc.id;
        this.indexIfWarm(e.doc);
        break;
    }
    this.publish();
  }

  /** Creates the view state of a new document and applies the saved preferences to its engine view. */
  private attachView(doc: OpenDocument): void {
    // Preferences saved since start-up apply to the new document's markup, field codes and paper
    const { views, settings } = this.deps;
    views.attach(doc.id, doc.handle);
    this.revisions.set(doc.id, 0);
    // The ViewService was built with the preferences of start-up; bring Word views up to date with the current ones
    if (doc.handle.kind === "word") {
      const v = settings.view;
      views.setWordView(doc.id, doc.handle, { markup: v.showMarkup, fieldCodes: v.showFieldCodes, paper: v.paper });
    } else if (doc.handle.kind === "pdf" || doc.handle.kind === "vector" || doc.handle.kind === "design") {
      // A PDF, vector or design document only has the paper theme
      views.setWordView(doc.id, doc.handle, { paper: settings.view.paper });
    }
  }

  /** Ends the session: refuses pending dialogs and closes every document (the host calls this on quit). */
  dispose(): void {
    // Dialogs first, so an open waiting on a password stops before its document is torn down
    this.deps.dialogs.cancelAll();
    this.deps.documents.closeAll();
  }

  /** Frees everything cached for a closed document. */
  private dropDocument(id: string): void {
    const { render, sheets, search, selection, outline, show, links, indexing } = this.deps;
    // 1. Services drop their caches and per-document state (the search index frees the document's passages)
    indexing.drop(id);
    render.invalidate(id);
    sheets.drop(id);
    search.clear(id);
    selection.clear(id);
    outline.invalidate(id);
    show.stop(id);
    links.forget(id);
    // 2. Local bookkeeping
    this.revisions.delete(id);
    this.sizes.delete(id);
    this.lateCodes.delete(id);
    this.changedOnDisk.delete(id);
    // 3. When the active document closed, activate the tab that slid into its place (else the last remaining one)
    const next = this.closeNext.get(id);
    this.closeNext.delete(id);
    if (this.activeId === id) {
      const left = this.deps.documents.list().filter((d) => d.id !== id);
      this.activeId = left.find((d) => d.id === next)?.id ?? left[left.length - 1]?.id;
    }
  }

  // ---- documents --------------------------------------------------------------------------------

  /** Shows the picker and opens the chosen files one after another. */
  async pickAndOpen(signal?: AbortSignal): Promise<void> {
    let picked: readonly OpenedFile[] | undefined;
    try {
      picked = await this.deps.files.pick({ kinds: DOCUMENT_KINDS, multiple: true }, signal);
    } catch (e) {
      // A chosen file that vanished or cannot be read fails here (describing it); show it like any failed open
      if (isCancelled(e)) return;
      this.failure = { fileName: "", error: describeError(e) };
      this.publish();
      return;
    }
    // The user cancelled the dialog: nothing to do
    if (!picked || picked.length === 0) return;
    await this.openFiles(picked, signal);
  }

  /** Opens files; failures become the snapshot's `failure` instead of exceptions (the UI shows them). */
  async openFiles(files: readonly OpenedFile[], signal?: AbortSignal): Promise<void> {
    for (const file of files) {
      this.lastAttempt = file;
      try {
        // 1. The document service runs the whole pipeline: limits, read, detect, engine open, password loop
        const doc = await this.deps.documents.open(file, signal);
        // 2. Remember the file (name and opaque id only, never content)
        this.deps.recents.add(file.name, file.id, doc.kind);
      } catch {
        // Already reported through the "failed" event, which sets `failure`; one bad file must not stop the rest
      }
    }
    this.publish();
  }

  /** Opens a recent file by its opaque id (the host resolves it again; it may no longer exist). */
  async openRecent(sourceId: string, signal?: AbortSignal): Promise<void> {
    const recent = this.deps.recents.list().find((r) => r.sourceId === sourceId);
    if (!recent) throw new NotFoundError("recent file");
    // The id is the host's opaque handle. Its current size comes from the file source so the size limits apply before
    // any byte is read (a size of 0 would skip the hard limit); a file that is gone fails here with a typed error
    const describe = this.deps.files.describe;
    let file: OpenedFile;
    try {
      file = describe ? await describe.call(this.deps.files, recent.sourceId) : { id: recent.sourceId, name: recent.name, size: Number.MAX_SAFE_INTEGER };
    } catch (e) {
      // The file moved, was deleted or is not readable: show it as a failed open (with the name) instead of rejecting the call
      if (isCancelled(e)) return;
      this.failure = { fileName: recent.name, error: describeError(e) };
      this.publish();
      return;
    }
    await this.openFiles([file], signal);
  }

  /** Makes a document active. */
  async activate(docId: string): Promise<void> {
    this.open(docId);
    this.activeId = docId;
    this.publish();
  }

  /** Closes a document. */
  async close(docId: string): Promise<void> {
    // Decide the successor now: once the document is gone its position in the tab order is unknown
    const ids = this.deps.documents.list().map((d) => d.id);
    // An unknown id has nothing to close (and must not leave a stale entry behind)
    if (ids.includes(docId)) this.closeNext.set(docId, pickActiveAfterClose(ids, docId));
    this.deps.documents.close(docId);
  }

  /** Reloads a document from disk. */
  async reload(docId: string, signal?: AbortSignal): Promise<void> {
    this.open(docId);
    await this.deps.documents.reload(docId, signal);
  }

  /** Forgets the last failed open. */
  async dismissFailure(): Promise<void> {
    this.failure = undefined;
    this.publish();
  }

  /** Hides the "changed on disk" notice (the user chose to keep the version they have). */
  async dismissChange(docId: string): Promise<void> {
    // The document must exist; the next change event raises the notice again
    this.open(docId);
    this.changedOnDisk.delete(docId);
    this.publish();
  }

  /** Answers a dialog. */
  async answerDialog(id: string, answer: string | boolean | undefined): Promise<void> {
    this.deps.dialogs.answer(id, answer);
  }

  // ---- paged documents ---------------------------------------------------------------------------

  /** Page or slide sizes in points (cached until the Word view changes). */
  async pageSizes(docId: string): Promise<readonly SizePt[]> {
    // Sizes are computed once per layout; they only change when the Word view changes
    const h = this.paged(docId);
    let sizes = this.sizes.get(docId);
    if (!sizes) {
      // Slides share one size; Word and PDF pages may differ (sections, mixed page boxes)
      sizes = Array.from({ length: pageCountOf(h) }, (_, i) => pageSizeOf(h, i));
      this.sizes.set(docId, sizes);
    }
    // Laying out every page may have added a warning (pages-truncated): publish once so the UI can tell the reader, not on every call
    this.publishIfLateWarningsChanged(docId);
    return sizes;
  }

  /** Renders a page or slide (cached by the render service). */
  async renderPage(docId: string, index: number, scale: number, signal?: AbortSignal): Promise<Bitmap> {
    const h = this.paged(docId);
    this.checkIndex(index, pageCountOf(h));
    return this.deps.render.render(docId, h, index, scale, this.deps.views.viewHash(docId), undefined, signal);
  }

  /** Renders a tile of a Word or PDF page. */
  async renderTile(docId: string, page: number, scale: number, area: RectPt, signal?: AbortSignal): Promise<Bitmap> {
    const h = this.textPaged(docId);
    this.checkIndex(page, h.pageCount);
    return this.deps.render.renderTile(docId, h, page, scale, area, this.deps.views.viewHash(docId), signal);
  }

  /** Thumbnail of a page or slide. */
  async thumbnail(docId: string, index: number, scale?: number, signal?: AbortSignal): Promise<Bitmap> {
    const h = this.paged(docId);
    this.checkIndex(index, pageCountOf(h));
    return this.deps.render.thumbnail(docId, h, index, scale, signal);
  }

  /** Text runs and link regions of a page or slide. */
  async pageContent(docId: string, index: number): Promise<PageContent> {
    const h = this.paged(docId);
    this.checkIndex(index, pageCountOf(h));
    return { runs: h.textRuns(index), links: h.links(index) };
  }

  /** Slide metadata for all slides. */
  async slideInfos(docId: string): Promise<readonly SlideInfo[]> {
    const h = this.slides(docId);
    return Array.from({ length: h.slideCount }, (_, i) => h.slideInfo(i));
  }

  /** Media of a slide. */
  async media(docId: string, index: number): Promise<readonly MediaItem[]> {
    const h = this.slides(docId);
    this.checkIndex(index, h.slideCount);
    return h.media(index);
  }

  // ---- selection ---------------------------------------------------------------------------------

  /** Text position under a point. */
  async positionAt(docId: string, index: number, pt: PointPt): Promise<Pos | undefined> {
    const h = this.paged(docId);
    this.checkIndex(index, pageCountOf(h));
    return this.deps.selection.positionAt(h, index, pt);
  }

  /** Sets a text selection and returns its rectangles. */
  async selectText(docId: string, anchor: Pos, focus: Pos): Promise<readonly SelectionRect[]> {
    // The selection service stores the selection; the rectangles are derived from the handle
    const h = this.paged(docId);
    const { selection } = this.deps;
    selection.selectText(docId, anchor, focus);
    const sel = selection.get(docId);
    return sel ? selection.rects(h, sel) : [];
  }

  /** Selects cells. */
  async selectCells(docId: string, sheet: number, range: CellRange): Promise<void> {
    this.sheet(docId);
    this.deps.selection.selectCells(docId, sheet, range);
  }

  /** Clears the selection. */
  async clearSelection(docId: string): Promise<void> {
    this.deps.selection.clear(docId);
  }

  /** Copies the selection to the clipboard. */
  async copySelection(docId: string): Promise<boolean> {
    return this.deps.selection.copy(docId, this.open(docId).handle);
  }

  // ---- search, outline, links ---------------------------------------------------------------------

  /** Finds a query; superseded searches resolve with the newest result's empty placeholder. */
  async search(docId: string, query: string, options: ViewerFindOptions, signal?: AbortSignal): Promise<SearchOutcome> {
    const handle = this.open(docId).handle;
    // On sheets, hits inside hidden rows or columns cannot be shown or selected, so they are not offered
    const accept = handle.kind === "sheet" ? (hit: FindHit): boolean => this.isShownCell(docId, handle, hit) : undefined;
    const session = await this.deps.search.search(docId, handle, query, options, signal, accept);
    // A newer search replaced this one: report cancellation so the UI ignores it
    if (!session && query.trim() !== "") throw new CancelledError();
    // Nothing is selected until the first step, even when an anchor moved the cursor to just before its hit
    return session ? { query: session.query, hits: session.hits, position: -1 } : { query: "", hits: [], position: -1 };
  }

  /** True unless the hit is a cell in a hidden row or column (those have no area on screen). */
  private isShownCell(docId: string, handle: Extract<EngineDocument, { kind: "sheet" }>, hit: FindHit): boolean {
    if (hit.kind !== "cell") return true;
    const m = this.deps.sheets.metrics(docId, handle, hit.sheet);
    return m.rowH(hit.row) > 0 && m.colW(hit.col) > 0;
  }

  /** Steps to the next or previous hit. */
  async searchStep(docId: string, direction: SearchDirection): Promise<SearchStep> {
    const session = this.deps.search.session(docId);
    // No search yet: a step has nothing to move over
    if (!session) return { query: "", total: 0, position: -1, current: undefined };
    const current = direction === "next" ? session.next() : session.previous();
    return { query: session.query, total: session.hits.length, position: session.position, current };
  }

  /** Clears the search. */
  async clearSearch(docId: string): Promise<void> {
    this.deps.search.clear(docId);
  }

  /** Indexes every open document and, from now on, every document that opens. */
  async prepareSearch(): Promise<void> {
    this.searchWarm = true;
    // Indexing runs in the background; the call returns at once and progress arrives through the snapshot
    for (const doc of this.deps.documents.list()) void this.deps.indexing.ensure(this.indexable(doc));
  }

  /** Hybrid search over the open documents; a scope naming a document that is not open is a typed error. */
  async searchAll(request: SearchRequest, signal?: AbortSignal): Promise<SearchResponse> {
    // An id from outside is never trusted
    if (request.scope.kind === "document") this.open(request.scope.docId);
    // Searching starts the index (a no-op when it is already built or being built)
    await this.prepareSearch();
    return this.deps.hybrid.search(request, signal);
  }

  /** Alternative spellings from one document's words; starts that document's index if search was not used yet. */
  async suggest(docId: string, query: string): Promise<readonly string[]> {
    // Suggestions need the document's words: start its index now, answer with what exists so far
    const doc = this.open(docId);
    this.searchWarm = true;
    void this.deps.indexing.ensure(this.indexable(doc));
    return this.deps.hybrid.suggest(docId, query);
  }

  /** What indexing needs to know about an open document. */
  private indexable(doc: OpenDocument): IndexableDocument {
    return { id: doc.id, name: doc.file.name, kind: doc.kind, revision: this.revisions.get(doc.id) ?? 0, handle: doc.handle };
  }

  /** Starts indexing a document when search is in use. */
  private indexIfWarm(doc: OpenDocument): void {
    if (this.searchWarm) void this.deps.indexing.ensure(this.indexable(doc));
  }

  /** The outline tree. */
  async outline(docId: string): Promise<readonly OutlineItem[]> {
    return this.deps.outline.outline(docId, this.open(docId).handle);
  }

  /** Applies the link policy to a link. */
  async activateLink(docId: string, target: LinkTarget): Promise<LinkResult> {
    // Bookmarks resolve through the outline: a heading with the same title is the best target the viewer can name
    const tree = this.deps.outline.outline(docId, this.open(docId).handle);
    const bookmarkPage = (name: string): number | undefined => findOutlinePage(tree, name);
    return this.deps.links.activate(docId, target, bookmarkPage);
  }

  // ---- sheets ------------------------------------------------------------------------------------

  /** Cell styles of the workbook. */
  async sheetStyles(docId: string): Promise<readonly StyleRecord[]> { return this.sheet(docId).styles(); }

  /** Geometry of a sheet. */
  async sheetGeometry(docId: string, sheet: number): Promise<SheetGeometry> {
    // 1. The geometry is the first thing asked of a sheet being shown, so this is where a workbook reads that sheet
    const geo = this.deps.sheets.metrics(docId, this.sheet(docId), sheet).geo;
    // 2. A sheet that could not be read adds a warning: publish once so the UI can tell the reader
    this.publishIfLateWarningsChanged(docId);
    return geo;
  }

  /** Cells in a range. */
  async sheetWindow(docId: string, sheet: number, range: CellRange): Promise<readonly CellView[]> {
    return this.deps.sheets.window(docId, this.sheet(docId), sheet, range);
  }

  /** Objects of a sheet. */
  async sheetObjects(docId: string, sheet: number): Promise<SheetObjects> {
    return this.deps.sheets.objects(docId, this.sheet(docId), sheet);
  }

  /** One cell's details. */
  async cellInfo(docId: string, sheet: number, row: number, col: number): Promise<CellInfo> {
    return this.deps.sheets.cellInfo(this.sheet(docId), sheet, row, col);
  }

  /** Recalculates formulas. */
  async recalc(docId: string, sheet: number | undefined, signal?: AbortSignal): Promise<void> {
    await this.deps.sheets.recalc(docId, this.sheet(docId), sheet, signal);
    // Cached values changed: the UI refetches windows when the revision changes
    this.revisions.set(docId, (this.revisions.get(docId) ?? 0) + 1);
    this.publish();
  }

  // ---- slide show --------------------------------------------------------------------------------

  /** Starts the show. */
  async startShow(docId: string, options: ShowStartOptions): Promise<ShowStep> {
    return this.deps.show.start(docId, this.slides(docId), options);
  }

  /** Next step. */
  async showNext(docId: string): Promise<ShowStep | undefined> { return this.deps.show.next(docId); }

  /** Previous step. */
  async showPrevious(docId: string): Promise<ShowStep | undefined> { return this.deps.show.previous(docId); }

  /** Jumps to a slide. */
  async showGoto(docId: string, slide: number): Promise<ShowStep | undefined> {
    this.checkIndex(slide, this.slides(docId).slideCount);
    return this.deps.show.goto(docId, slide);
  }

  /** Current frame. */
  async showFrame(docId: string, scale: number, signal?: AbortSignal): Promise<Bitmap | undefined> {
    return this.deps.show.frame(docId, scale, signal);
  }

  /** Presenter data. */
  async showPresenter(docId: string): Promise<PresenterData | undefined> { return this.deps.show.presenter(docId); }

  /** Ends the show. */
  async stopShow(docId: string): Promise<void> {
    this.deps.show.stop(docId);
  }

  // ---- view and settings ---------------------------------------------------------------------------

  /** Changes the Word view (or a PDF's paper); layout, outline, selection and search all refer to the old layout and are reset. */
  async setWordView(docId: string, patch: Partial<WordView>): Promise<void> {
    const h = this.textPaged(docId);
    const { views, outline, selection, search } = this.deps;
    // 1. The engine re-lays out and the render cache drops the old pixels
    views.setWordView(docId, h, patch);
    // 2. Everything derived from the old layout is stale
    outline.invalidate(docId);
    selection.clear(docId);
    search.clear(docId);
    this.sizes.delete(docId);
    // 3. Bump the revision so UI caches keyed on it refetch
    this.revisions.set(docId, (this.revisions.get(docId) ?? 0) + 1);
    // 4. The indexed text belongs to the old layout (page numbers moved): drop it, and read it again if search is in use
    this.deps.indexing.drop(docId);
    this.indexIfWarm(this.open(docId));
    this.publish();
  }

  /** Updates persisted view preferences. */
  async updateView(patch: Partial<ViewSettings>): Promise<void> {
    this.deps.settings.updateView(patch);
    this.publish();
  }

  /** Clears the recent list. */
  async clearRecents(): Promise<void> {
    this.deps.recents.clear();
    this.publish();
  }

  // ---- memory ------------------------------------------------------------------------------------

  /** Gives back what can be rebuilt; open documents, their sizes and the search index stay (rebuilding the index costs more than it holds). */
  async releaseMemory(level: MemoryReleaseLevel): Promise<void> {
    const { render, sheets, releaseEngineMemory } = this.deps;
    // 1. The host's bitmap cache: the UI keeps the pages it is showing, so this copy only served what the UI had evicted
    render.trim(0);
    // 2. The engine's decoded pictures and reduced copies (it makes them again when a page is drawn)
    releaseEngineMemory?.();
    // 3. A suspended system also gives back the sheet cell bands (fetched again when a sheet scrolls into view)
    if (level === "suspend") sheets.releaseBands();
  }

  /** Sizes of the host's caches (diagnostics; the end-to-end probes read them, the viewer API does not carry them). */
  cacheStats(): ViewerCacheStats { return { renderBytes: this.deps.render.cachedBytes }; }

  // ---- lookups -----------------------------------------------------------------------------------

  /** The open document or a typed not-found error (an id from outside is never trusted). */
  private open(docId: string): OpenDocument {
    const doc = this.deps.documents.get(docId);
    if (!doc) throw new NotFoundError("document");
    return doc;
  }

  /**
   * The warnings the reader learns of after the open dialog: for Word, the kinds layout added (pages-truncated); for a workbook, the
   * sheets that could not be read when they were first shown (sheet-skipped above the count the dialog listed). None for any other kind.
   */
  private lateOf(d: OpenDocument): readonly Warning[] {
    const h = d.handle;
    // 1. Word: whatever kind the dialog did not list is late (only Word documents are laid out as a whole)
    if (h.kind === "word") {
      const shown = new Set(d.warnings.map((w) => w.code));
      return h.warnings.filter((w) => !shown.has(w.code));
    }
    // 2. Sheets are read on first use: the sheets skipped since the dialog are late (other codes join the live list without a notice)
    if (h.kind === "sheet") {
      const skipped = (ws: readonly Warning[]): number => ws.find((w) => w.code === "sheet-skipped")?.count ?? 0;
      const extra = skipped(h.warnings) - skipped(d.warnings);
      return extra > 0 ? [{ code: "sheet-skipped", count: extra }] : [];
    }
    // 3. Decks, PDFs, vector and design files keep the dialog's list
    return [];
  }

  /** Publishes a snapshot when the document's late warnings differ from the ones the last snapshot carried (layout found something new). */
  private publishIfLateWarningsChanged(docId: string): void {
    // 1. What the handle says now, compared with what the last snapshot carried
    const now = lateKey(this.lateOf(this.open(docId)));
    // 2. A change is published (and `describe` records it, so the next call finds no change)
    if (now !== (this.lateCodes.get(docId) ?? "")) this.publish();
  }

  /** A page-based handle (Word, PDF or Slides). */
  private paged(docId: string): PagedHandle {
    const h = this.open(docId).handle;
    if (h.kind === "sheet") throw new ValidationError("kind");
    return h;
  }

  /** A Word, PDF, vector or design handle: pages of positioned text (tiles, view changes). */
  private textPaged(docId: string): TextPagedHandle {
    const h = this.open(docId).handle;
    if (h.kind !== "word" && h.kind !== "pdf" && h.kind !== "vector" && h.kind !== "design") throw new ValidationError("kind");
    return h;
  }

  /** A Slides handle. */
  private slides(docId: string): SlidesHandle {
    const h = this.open(docId).handle;
    if (h.kind !== "slides") throw new ValidationError("kind");
    return h;
  }

  /** A Sheet handle. */
  private sheet(docId: string): Extract<EngineDocument, { kind: "sheet" }> {
    const h = this.open(docId).handle;
    if (h.kind !== "sheet") throw new ValidationError("kind");
    return h;
  }

  /** Validates an index from outside against a count (convention §7: indices are validated at the boundary). */
  private checkIndex(index: number, count: number): void {
    if (!Number.isInteger(index) || index < 0 || index >= count) throw new ValidationError("index");
  }
}

/** Late warnings as a comparable key: code and count, so a second sheet that cannot be read is a change too. */
function lateKey(late: readonly Warning[]): string {
  return late.map((w) => `${w.code}:${w.count}`).join(",");
}

/** Removes one occurrence of a name from the list of files being opened. */
function removeOne(list: readonly string[], name: string): readonly string[] {
  const i = list.indexOf(name);
  return i < 0 ? list : [...list.slice(0, i), ...list.slice(i + 1)];
}

/** Finds the page of the first outline entry titled `name` (bookmarks resolve to headings). */
function findOutlinePage(items: readonly OutlineItem[], name: string): number | undefined {
  for (const item of items) {
    // Match this entry first, then look in its children (depth is bounded by the outline's own depth)
    if (item.title === name && item.target.kind === "page") return item.target.index;
    const inner = findOutlinePage(item.children, name);
    if (inner !== undefined) return inner;
  }
  return undefined;
}
