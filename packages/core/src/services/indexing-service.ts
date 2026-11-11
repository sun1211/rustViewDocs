// Builds and keeps the in-memory search index of the open documents (ADR 0025). One segment per document, filled in
// time slices so the engine host stays responsive, dropped when the document closes or its layout changes. Search never
// waits for it: a query answers from what is indexed and the coverage says how far indexing has come.
// Reference: gitextension/docs/researchs/hybrid_search.md §4.4 (IndexingService), SD-4 (incremental indexing, batches, cancel).

import type { DocumentKind, OpenLimits, TextRun } from "../domain/models.js";
import type { DocumentCoverage, IndexState, SearchLimits } from "../domain/search.js";
import { CancelledError, isCancelled } from "../errors/index.js";
import { assemblePageLines, packText, rowChunks, slideChunks, type RowCell } from "../features/search/chunking.js";
import type { ChunkMeta } from "../features/search/filters.js";
import { HybridIndex } from "../features/search/hybrid-index.js";
import type { EngineDocument } from "../interfaces/document-engine.js";
import type { Clock, Unsubscribe } from "../interfaces/platform.js";
import { silentLog, type Log } from "../log/log.js";
import { systemScheduler } from "./deadline.js";
import { Emitter } from "./events.js";

/** An open document as indexing sees it: identity, layout revision and the engine handle to read text from. */
export interface IndexableDocument {
  readonly id: string;
  readonly name: string;
  readonly kind: DocumentKind;
  /** Bumps when the layout changes (Word view change); a different revision means the text must be read again. */
  readonly revision: number;
  readonly handle: EngineDocument;
}

/** Fired whenever a document's index changes state (started, finished, failed, dropped). */
export interface IndexEvent {
  readonly docId: string;
  readonly state: IndexState | "dropped";
}

/** Collaborators of the indexing service. */
export interface IndexingDeps {
  readonly limits: SearchLimits;
  /** The open limits: the cell window cap applies to the windows indexing asks the sheet engine for. */
  readonly openLimits: OpenLimits;
  readonly clock: Clock;
  /** Gives other work a turn (default: a zero-delay timer). Tests pass a no-op. */
  readonly yieldToHost?: () => Promise<void>;
  readonly log?: Log;
}

/** Progress and bookkeeping of one document's index. */
interface DocState {
  readonly doc: IndexableDocument;
  readonly controller: AbortController;
  state: IndexState;
  done: number;
  total: number;
  truncated: boolean;
  chars: number;
  /** Units (pages, slides, row bands) the engine failed on and that were skipped. */
  failedUnits: number;
  promise: Promise<void>;
}

/** Thrown inside a run to stop reading because a limit was reached; never leaves the service. */
class StopIndexing extends Error {}

/** Owns the hybrid index of the open documents and fills it incrementally. */
export class IndexingService {
  /** The index itself; `HybridSearchService` queries it. */
  readonly index = new HybridIndex<ChunkMeta>();
  private readonly states = new Map<string, DocState>();
  private readonly events = new Emitter<IndexEvent>();
  private readonly log: Log;
  private readonly yieldToHost: () => Promise<void>;

  constructor(private readonly deps: IndexingDeps) {
    this.log = deps.log ?? silentLog;
    // Default turn-taking: a zero-delay timer lets queued engine calls (renders, pages) run between slices
    this.yieldToHost = deps.yieldToHost ?? (() => new Promise<void>((resolve) => { systemScheduler.setTimeout(resolve, 0); }));
  }

  /** Subscribes to index state changes. */
  onChange(listener: (e: IndexEvent) => void): Unsubscribe { return this.events.on(listener); }

  /** Starts indexing a document unless its index for this revision exists or is being built; resolves when it finishes. */
  ensure(doc: IndexableDocument): Promise<void> {
    const existing = this.states.get(doc.id);
    // Same revision: share the work already done or under way
    if (existing && existing.doc.revision === doc.revision) return existing.promise;
    // A different revision: what was read belongs to the old layout
    if (existing) this.drop(doc.id);
    const controller = new AbortController();
    const state: DocState = { doc, controller, state: "pending", done: 0, total: 0, truncated: false, chars: 0, failedUnits: 0, promise: Promise.resolve() };
    this.states.set(doc.id, state);
    this.events.emit({ docId: doc.id, state: "pending" });
    // The run never rejects: every outcome becomes a state
    state.promise = this.run(state);
    return state.promise;
  }

  /** Forgets a document: stops its run and frees its passages and vocabulary. */
  drop(docId: string): void {
    const state = this.states.get(docId);
    if (!state) return;
    // Abort first so a run waiting for its turn stops before it adds anything more
    state.controller.abort();
    this.states.delete(docId);
    this.index.removeSegment(docId);
    this.events.emit({ docId, state: "dropped" });
  }

  /** Progress of one document, or of all of them in the order they were added. */
  coverage(docId?: string): readonly DocumentCoverage[] {
    // Documents appear in the order they were added (Map insertion order)
    const out: DocumentCoverage[] = [];
    for (const [id, s] of this.states) {
      if (docId !== undefined && id !== docId) continue;
      out.push({ docId: id, name: s.doc.name, state: s.state, done: s.done, total: s.total, chunks: this.index.segmentSize(id), truncated: s.truncated });
    }
    return out;
  }

  /** Documents whose index is not finished. */
  pending(): number {
    let n = 0;
    for (const s of this.states.values()) if (s.state === "pending" || s.state === "indexing") n += 1;
    return n;
  }

  /** Reads the document and fills its segment; every outcome (done, failed, dropped) is recorded, none is thrown. */
  private async run(state: DocState): Promise<void> {
    const { doc, controller } = state;
    // 1. Let the caller finish what it is doing (open, render) before the first engine read
    state.state = "indexing";
    this.events.emit({ docId: doc.id, state: "indexing" });
    const clock = this.deps.clock;
    const started = clock.now();
    let sliceStart = started;
    // 2. After each unit of work: honour cancellation, the time budget and the slice length
    const tick = async (): Promise<void> => {
      if (controller.signal.aborted) throw new CancelledError();
      const now = clock.now();
      // Over the budget: keep what is indexed and say so
      if (now - started > this.deps.limits.maxIndexMillis) { state.truncated = true; throw new StopIndexing(); }
      if (now - sliceStart >= this.deps.limits.sliceMillis) {
        await this.yieldToHost();
        // The document may have closed while others had their turn
        if (controller.signal.aborted) throw new CancelledError();
        sliceStart = clock.now();
      }
    };
    // 3. Adding a passage is the one place the size limits are enforced
    const add = (text: string, meta: ChunkMeta): void => {
      // Past either cap the document is marked truncated and reading stops; what is indexed stays
      if (this.index.segmentSize(doc.id) >= this.deps.limits.maxChunksPerDocument || state.chars + text.length > this.deps.limits.maxCharsPerDocument) {
        state.truncated = true;
        throw new StopIndexing();
      }
      state.chars += text.length;
      this.index.add(doc.id, { text, ...(meta.title !== undefined ? { title: meta.title } : {}), meta });
    };
    try {
      await this.readDocument(state, add, tick);
      // 4. Done. A document where every unit failed is "failed"; one bad page does not make the rest unsearchable
      state.state = state.total > 0 && state.failedUnits >= state.total ? "failed" : "ready";
    } catch (e) {
      if (e instanceof StopIndexing) state.state = "ready";
      // A dropped document records nothing: its state is already gone
      else if (isCancelled(e)) return;
      else {
        state.state = "failed";
        // Only the document kind and error kind are logged, never the text or the name (convention §13)
        this.log.warn("search index failed", { docId: doc.id, kind: doc.kind, errorKind: e instanceof Error ? e.name : "unknown" });
      }
    }
    // 5. Tell listeners, unless the document was dropped (or replaced) while this run was finishing
    if (this.states.get(doc.id) === state) this.events.emit({ docId: doc.id, state: state.state });
  }

  /** Dispatches on the handle kind; each reader adds passages through `add` and calls `tick` between units. */
  private async readDocument(state: DocState, add: (text: string, meta: ChunkMeta) => void, tick: () => Promise<void>): Promise<void> {
    // The handle kind decides what a unit of work is: a page, a slide or a band of sheet rows
    // Word, PDF, vector and design share the page reader: their handles carry the same text runs
    const h = state.doc.handle;
    switch (h.kind) {
      case "word":
      case "pdf":
      case "vector":
      case "design":
        return this.readPages(state, h.pageCount, (p) => h.textRuns(p), add, tick);
      case "slides":
        return this.readSlides(state, h, add, tick);
      case "sheet":
        return this.readSheets(state, h, add, tick);
    }
  }

  /** Pages of positioned text: runs → lines → passages. */
  private async readPages(state: DocState, count: number, runsOf: (page: number) => readonly TextRun[], add: (text: string, meta: ChunkMeta) => void, tick: () => Promise<void>): Promise<void> {
    const { doc } = state;
    // Progress is counted in pages
    state.total = count;
    for (let page = 0; page < count; page++) {
      try {
        // One page can fail (a damaged content stream) without making the others unsearchable
        for (const text of packText(assemblePageLines(runsOf(page)))) {
          add(text, { docId: doc.id, docName: doc.name, docKind: doc.kind, location: { kind: "page", index: page }, part: "body", title: undefined });
        }
      } catch (e) {
        if (e instanceof StopIndexing || isCancelled(e)) throw e;
        state.failedUnits += 1;
      }
      state.done = page + 1;
      await tick();
    }
  }

  /** Slides: title and body, notes, comments. Hidden slides are included, like the find. */
  private async readSlides(state: DocState, h: Extract<EngineDocument, { kind: "slides" }>, add: (text: string, meta: ChunkMeta) => void, tick: () => Promise<void>): Promise<void> {
    const { doc } = state;
    // Progress is counted in slides; hidden slides are read too
    state.total = h.slideCount;
    for (let slide = 0; slide < h.slideCount; slide++) {
      try {
        // Title, notes and comments come from the slide info; the body comes from the text runs
        const info = h.slideInfo(slide);
        const chunks = slideChunks({ title: info.title, lines: assemblePageLines(h.textRuns(slide)), notes: info.notes, comments: info.comments.map((c) => c.text) });
        // Every part of a slide lands on the slide itself; the part only labels the hit
        for (const chunk of chunks) {
          add(chunk.text, { docId: doc.id, docName: doc.name, docKind: doc.kind, location: { kind: "slide", index: slide }, part: chunk.part, title: info.title });
        }
      } catch (e) {
        if (e instanceof StopIndexing || isCancelled(e)) throw e;
        state.failedUnits += 1;
      }
      state.done = slide + 1;
      await tick();
    }
  }

  /** Visible sheets: the sheet's name, then its rows in bands, skipping hidden rows and columns and empty cells. */
  private async readSheets(state: DocState, h: Extract<EngineDocument, { kind: "sheet" }>, add: (text: string, meta: ChunkMeta) => void, tick: () => Promise<void>): Promise<void> {
    const { doc } = state;
    // Hidden sheets have no tab to land on, so they are not offered (the same rule as the find's hidden rows)
    const visible = h.sheets.map((summary, index) => ({ summary, index })).filter((s) => s.summary.visibility === "visible");
    // Progress counts rows; geometry is cheap, so the total is known before the first window is read
    const geometries = visible.map((s) => ({ ...s, geo: h.geometry(s.index) }));
    state.total = geometries.reduce((sum, g) => sum + g.geo.usedRows, 0);
    const maxCols = Math.max(1, this.deps.openLimits.maxCellWindow);
    for (const { summary, index, geo } of geometries) {
      // The name of the sheet is itself searchable and lands on its first cell
      add(summary.name, { docId: doc.id, docName: doc.name, docKind: doc.kind, location: { kind: "cell", sheet: index, row: 0, col: 0 }, part: "body", title: summary.name, sheetName: summary.name });
      if (geo.usedRows === 0 || geo.usedCols === 0) continue;
      const hiddenRows = new Set(geo.hiddenRows);
      const hiddenCols = new Set(geo.hiddenCols);
      // A band is as many rows as fit the cell window cap (and at most 500, so a slice stays short)
      const cols = Math.min(geo.usedCols, maxCols);
      const bandRows = Math.max(1, Math.min(500, Math.floor(this.deps.openLimits.maxCellWindow / cols)));
      for (let first = 0; first < geo.usedRows; first += bandRows) {
        const last = Math.min(geo.usedRows, first + bandRows) - 1;
        try {
          // Group the band's non-empty, visible cells by row
          const rows = new Map<number, RowCell[]>();
          for (const cell of h.window(index, { firstRow: first, firstCol: 0, lastRow: last, lastCol: cols - 1 })) {
            if (hiddenRows.has(cell.row) || hiddenCols.has(cell.col) || cell.text.trim() === "") continue;
            const list = rows.get(cell.row) ?? [];
            list.push({ col: cell.col, text: cell.text });
            rows.set(cell.row, list);
          }
          // Rows in order, so passages of equal score keep their top-to-bottom order
          for (const row of [...rows.keys()].sort((a, b) => a - b)) {
            for (const chunk of rowChunks(rows.get(row) ?? [])) {
              add(chunk.text, { docId: doc.id, docName: doc.name, docKind: doc.kind, location: { kind: "cell", sheet: index, row, col: chunk.col }, part: "body", title: summary.name, sheetName: summary.name, cells: chunk.cells });
            }
          }
        } catch (e) {
          if (e instanceof StopIndexing || isCancelled(e)) throw e;
          // Progress and failures count rows for sheets, so "every unit failed" compares like with like
          state.failedUnits += last - first + 1;
        }
        state.done += last - first + 1;
        await tick();
      }
    }
  }
}
