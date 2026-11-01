// Outline per document (architect §4.6): headings, slide titles/sections, sheet tabs.
// Engine: $WORDCRAFT layout::outline, $DECKCRAFT Presentation.sections.

import type { OutlineItem } from "../domain/models.js";
import type { EngineDocument } from "../interfaces/document-engine.js";

/** Caches the outline of each document (it only changes when the view re-lays out). */
export class OutlineService {
  private readonly cache = new Map<string, readonly OutlineItem[]>();

  /** The outline tree; recomputed after `invalidate`. */
  outline(docId: string, handle: EngineDocument): readonly OutlineItem[] {
    let o = this.cache.get(docId);
    if (!o) { o = handle.outline(); this.cache.set(docId, o); }
    return o;
  }

  /** Forgets a cached outline (view change, close). */
  invalidate(docId: string): void { this.cache.delete(docId); }
}
