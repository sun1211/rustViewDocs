// Which engine handles are paged, and how to read their page count and size without branching on the kind everywhere.
// Pure: the handles are only inspected through their `kind` and counts (no I/O, no engine calls beyond the getters).

import type { SizePt } from "../../domain/units.js";
import type { DesignHandle, EngineDocument, PdfHandle, SlidesHandle, VectorHandle, WordHandle } from "../../interfaces/document-engine.js";

/** Paged documents the render service draws: Word, PDF, vector and design pages, Slides. */
export type PagedHandle = WordHandle | PdfHandle | VectorHandle | DesignHandle | SlidesHandle;

/** Paged documents whose pages carry text runs, links and an outline (Word, PDF, vector, design): the same selection and find code serves all. */
export type TextPagedHandle = WordHandle | PdfHandle | VectorHandle | DesignHandle;

/** True for Word, PDF, vector and design handles: pages of positioned text. */
export function isTextPaged(h: EngineDocument): h is TextPagedHandle {
  return h.kind === "word" || h.kind === "pdf" || h.kind === "vector" || h.kind === "design";
}

/** True for every handle that is shown as pages or slides (all but sheets). */
export function isPaged(h: EngineDocument): h is PagedHandle {
  return h.kind !== "sheet";
}

/** Pages (Word, PDF, vector) or slides in a paged document. */
export function pageCountOf(h: PagedHandle): number {
  // Slides count slides; the others count pages
  return h.kind === "slides" ? h.slideCount : h.pageCount;
}

/** Size in points of page (or slide) `index`; the caller has validated the index. */
export function pageSizeOf(h: PagedHandle, index: number): SizePt {
  // Slides share one size; the other pages have their own
  return h.kind === "slides" ? h.slideSize : h.pageSize(index);
}
