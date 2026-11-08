// Per-document view state: zoom, layout mode, current page/slide/sheet, paper, markup (architect §4.6).

import type { PageLayoutMode, PaperTheme, ViewSettings } from "../domain/models.js";
import type { WordView } from "../domain/word.js";
import { clampZoom } from "../features/paged-view/zoom.js";
import type { EngineDocument } from "../interfaces/document-engine.js";
import type { Unsubscribe } from "../interfaces/platform.js";
import { Emitter } from "./events.js";
import type { RenderService } from "./render-service.js";

/** View state of one document. */
export interface DocumentViewState {
  readonly zoom: number;
  readonly layout: PageLayoutMode;
  readonly current: number;
  readonly sheet: number;
  readonly word: WordView;
}

/** Owns view state and keeps the engine view and the render cache consistent with it. */
export class ViewService {
  private readonly states = new Map<string, DocumentViewState>();
  private readonly events = new Emitter<{ readonly docId: string; readonly state: DocumentViewState }>();

  constructor(private readonly render: RenderService, private readonly defaults: ViewSettings) {}

  /** Subscribes to view changes. */
  onChange(listener: (e: { readonly docId: string; readonly state: DocumentViewState }) => void): Unsubscribe { return this.events.on(listener); }

  /** Creates the initial view state from the preferences and pushes the Word view to the engine. */
  attach(docId: string, handle: EngineDocument): DocumentViewState {
    // Initial state from the user's defaults; Word handles get the view pushed at once
    const s: DocumentViewState = {
      zoom: this.defaults.zoom, layout: this.defaults.layout, current: 0, sheet: this.firstVisibleSheet(handle),
      word: { mode: "print", markup: this.defaults.showMarkup, fieldCodes: this.defaults.showFieldCodes, paper: this.defaults.paper },
    };
    // Remember the state per document for later zoom/paper changes
    this.states.set(docId, s);
    // Word gets the whole view; a PDF, vector or design document only has a paper theme
    if (handle.kind === "word") handle.setView(s.word);
    else if (handle.kind === "pdf" || handle.kind === "vector" || handle.kind === "design") handle.setView({ paper: s.word.paper });
    return s;
  }

  /** The first sheet tab that is not hidden. */
  private firstVisibleSheet(handle: EngineDocument): number {
    if (handle.kind !== "sheet") return 0;
    const i = handle.sheets.findIndex((s) => s.visibility === "visible");
    return Math.max(0, i);
  }

  /** Current state of a document. */
  get(docId: string): DocumentViewState | undefined { return this.states.get(docId); }

  /** Stable hash of everything that changes rendered pixels (part of the render cache key). */
  viewHash(docId: string): string {
    const w = this.states.get(docId)?.word;
    return w ? `${w.mode}|${w.paper}|${w.markup ? 1 : 0}|${w.fieldCodes ? 1 : 0}` : "";
  }

  /** Sets zoom (clamped). Pixels at other scales stay cached and are reused when zooming back. */
  setZoom(docId: string, zoom: number): void { this.update(docId, { zoom: clampZoom(zoom) }); }
  /** Sets the page layout mode. */
  setLayout(docId: string, layout: PageLayoutMode): void { this.update(docId, { layout }); }
  /** Sets the current page/slide (validated by the caller against counts). */
  setCurrent(docId: string, current: number): void { this.update(docId, { current: Math.max(0, Math.floor(current)) }); }
  /** Selects a sheet tab. */
  setSheet(docId: string, sheet: number): void { this.update(docId, { sheet: Math.max(0, Math.floor(sheet)) }); }

  /** Changes the Word view (mode, markup, field codes, paper), or a PDF's paper: the engine applies it and cached pixels are dropped. */
  setWordView(docId: string, handle: EngineDocument, patch: Partial<WordView>): void {
    const s = this.states.get(docId);
    if (!s || (handle.kind !== "word" && handle.kind !== "pdf" && handle.kind !== "vector" && handle.kind !== "design")) return;
    const word: WordView = { ...s.word, ...patch };
    // 1. The engine re-lays out (page count may change in web/read modes); a PDF only repaints with the new paper
    if (handle.kind === "word") handle.setView(word);
    else handle.setView({ paper: word.paper });
    // 2. Old bitmaps show the old view: drop them
    this.render.invalidate(docId);
    // 3. Keep the current page in range after re-layout
    this.update(docId, { word, current: Math.min(s.current, Math.max(0, handle.pageCount - 1)) });
  }

  /** Paper theme shortcut. */
  setPaper(docId: string, handle: EngineDocument, paper: PaperTheme): void { this.setWordView(docId, handle, { paper }); }

  /** Forgets a closed document. */
  detach(docId: string): void { this.states.delete(docId); }

  /** Applies a patch and notifies listeners. */
  private update(docId: string, patch: Partial<DocumentViewState>): void {
    const s = this.states.get(docId);
    // Unknown documents are ignored (the view may outlive a close by one frame)
    if (!s) return;
    const next = { ...s, ...patch };
    this.states.set(docId, next);
    this.events.emit({ docId, state: next });
  }
}
