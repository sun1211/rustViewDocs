// Which engine handles are paged, and how to read their page count and size without branching on the kind everywhere.
// Pure: the handles are only inspected through their `kind` and counts (no I/O, no engine calls beyond the getters).

import type { SizePt } from "../../domain/units.js";
import type { EngineDocument, PdfHandle, SlidesHandle, WordHandle } from "../../interfaces/document-engine.js";

/** Paged documents the render service draws: Word and PDF pages, Slides. */
export type PagedHandle = WordHandle | PdfHandle | SlidesHandle;

/** Paged documents whose pages carry text runs, links and an outline (Word and PDF): the same selection and find code serves both. */
export type TextPagedHandle = WordHandle | PdfHandle;

/** True for Word and PDF handles: pages of positioned text. */
export function isTextPaged(h: EngineDocument): h is TextPagedHandle {
  return h.kind === "word" || h.kind === "pdf";
}

/** True for every handle that is shown as pages or slides (all but sheets). */
export function isPaged(h: EngineDocument): h is PagedHandle {
  return h.kind !== "sheet";
}

/** Pages (Word, PDF) or slides in a paged document. */
export function pageCountOf(h: PagedHandle): number {
  // Slides count slides; Word and PDF count pages
  return h.kind === "slides" ? h.slideCount : h.pageCount;
}

/** Size in points of page (or slide) `index`; the caller has validated the index. */
export function pageSizeOf(h: PagedHandle, index: number): SizePt {
  // Slides share one size; Word and PDF pages have their own
  return h.kind === "slides" ? h.slideSize : h.pageSize(index);
}
