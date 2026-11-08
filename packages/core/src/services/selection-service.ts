// Text and cell selection with copy to the clipboard (architect §4.6 SelectionService).
// Engine: $WORDCRAFT layout::hit (positions), $DECKCRAFT text::TextLayout::hit.

import type { Pos } from "../domain/models.js";
import type { CellRange } from "../domain/sheet.js";
import type { PointPt, RectPt } from "../domain/units.js";
import { isTextPaged } from "../features/paged-view/handles.js";
import { orderPositions, positionAt, selectionRects, selectionText } from "../features/selection/selection.js";
import type { EngineDocument } from "../interfaces/document-engine.js";
import type { Clipboard, Unsubscribe } from "../interfaces/platform.js";
import { Emitter } from "./events.js";
import type { SheetService } from "./sheet-service.js";

/** Current selection of a document. */
export type Selection =
  | { readonly kind: "text"; readonly anchor: Pos; readonly focus: Pos }
  | { readonly kind: "cells"; readonly sheet: number; readonly range: CellRange };

/** Tracks selections per document, computes highlight rectangles and copies. */
export class SelectionService {
  private readonly selections = new Map<string, Selection>();
  private readonly events = new Emitter<{ readonly docId: string; readonly selection: Selection | undefined }>();

  constructor(private readonly clipboard: Clipboard, private readonly sheets: SheetService) {}

  /** Subscribes to selection changes. */
  onChange(listener: (e: { readonly docId: string; readonly selection: Selection | undefined }) => void): Unsubscribe { return this.events.on(listener); }

  /** Text position under a point on a page or slide (engine hit test, falling back to the text runs). */
  positionAt(handle: EngineDocument, index: number, pt: PointPt): Pos | undefined {
    if (handle.kind === "sheet") return undefined;
    // Prefer the engine's hit test; fall back to nearest character boundary in the runs
    const hit = handle.hitTest(index, pt);
    return hit?.pos ?? positionAt(index, handle.textRuns(index), pt);
  }

  /** Starts or extends a text selection (pointer down sets the anchor, drag moves the focus). */
  selectText(docId: string, anchor: Pos, focus: Pos = anchor): void {
    this.set(docId, { kind: "text", anchor, focus });
  }

  /** Selects a cell range on a sheet. */
  selectCells(docId: string, sheet: number, range: CellRange): void {
    this.set(docId, { kind: "cells", sheet, range });
  }

  /** Clears the selection. */
  clear(docId: string): void {
    this.selections.delete(docId);
    this.events.emit({ docId, selection: undefined });
  }

  /** Current selection. */
  get(docId: string): Selection | undefined { return this.selections.get(docId); }

  /** Highlight rectangles (page space) for a text selection. */
  rects(handle: EngineDocument, sel: Selection): readonly { readonly page: number; readonly rect: RectPt }[] {
    if (sel.kind !== "text" || handle.kind === "sheet") return [];
    const { from, to } = orderPositions(sel.anchor, sel.focus);
    // Word and PDF engines compute rectangles themselves; slides use the shared run maths
    if (isTextPaged(handle)) return handle.selectionRects(from, to);
    return selectionRects(from, to, (i) => handle.textRuns(i));
  }

  /** Selected text (or TSV for cells). */
  text(docId: string, handle: EngineDocument): string {
    // Cell selections copy through the sheet service; text selections through the handle
    const sel = this.selections.get(docId);
    if (!sel) return "";
    if (sel.kind === "cells") return handle.kind === "sheet" ? this.sheets.copyRange(docId, handle, sel.sheet, sel.range) : "";
    if (handle.kind === "sheet") return "";
    const { from, to } = orderPositions(sel.anchor, sel.focus);
    // Word and PDF: engine text(range) is authoritative; slides: assembled from runs
    if (isTextPaged(handle)) return handle.text({ from, to });
    return selectionText(from, to, (i) => handle.textRuns(i));
  }

  /** Copies the selection; nothing is copied when there is no selection. The text is never logged. */
  async copy(docId: string, handle: EngineDocument): Promise<boolean> {
    // Nothing selected: leave the clipboard untouched
    const t = this.text(docId, handle);
    if (!t) return false;
    await this.clipboard.writeText(t);
    return true;
  }

  /** Stores and announces a selection. */
  private set(docId: string, s: Selection): void {
    this.selections.set(docId, s);
    this.events.emit({ docId, selection: s });
  }
}
