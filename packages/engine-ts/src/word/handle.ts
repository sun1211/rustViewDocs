// WordHandle over the TS layout (architect §4.4): bitmaps, view switching, hit testing, selection, text, find.

import {
  CancelledError, ValidationError, WARNING_CODES, buildOutlineTree, findInText, positionAt, selectionRects, selectionText,
  type Bitmap, type DocumentInfo, type FindHit, type FindOptions, type Hit, type LinkRegion, type OutlineItem, type PointPt, type Pos,
  type RectPt, type SizePt, type TextRun, type Warning, type WarningCode, type WordHandle, type WordView, type AreaRenderRequest, type PageRenderRequest,
} from "@viewdocs/core";
import type { FontDb } from "../fonts/font-db.js";
import { renderScene, type ImageCache } from "../scene/render-scene.js";
import { WordLayout, type LayoutResult } from "./layout.js";
import type { Block, WordModel } from "./model.js";

/** Plain text of blocks: paragraphs on lines, tables cell by cell. */
function plain(blocks: readonly Block[], out: string[]): void {
  // Paragraph text without deleted runs (tabs as \t); table cells recurse
  for (const b of blocks) {
    if (b.t === "p") out.push(b.inlines.map((i) => (i.t === "text" && i.style.revision !== "del" ? i.text : i.t === "tab" ? "\t" : i.t === "br" ? "\n" : "")).join(""));
    else for (const r of b.rows) for (const c of r.cells) plain(c.blocks, out);
  }
}

/** Converts the reader's warning counts to core warnings (unknown codes are dropped). */
export function toWarnings(map: ReadonlyMap<string, number>): Warning[] {
  // Only codes core knows (and the UI can translate) leave the engine
  const known = new Set<string>(WARNING_CODES);
  return [...map].filter(([c]) => known.has(c)).map(([code, count]) => ({ code: code as WarningCode, count }));
}

/** Creates the Word handle. Layout is lazy and redone on `setView`. */
export function createWordHandle(model: WordModel, deps: { readonly fonts: FontDb; readonly images: ImageCache; readonly maxPages: number; readonly encrypted: boolean }): WordHandle {
  // Default view: print layout with markup, field results, light paper
  let view: WordView = { mode: "print", markup: true, fieldCodes: false, paper: "light" };
  let layout: LayoutResult | undefined;
  let disposed = false;
  // Layout on first use; every page access after that is cheap
  const get = (): LayoutResult => (layout ??= new WordLayout(model, deps.fonts, { view, maxPages: deps.maxPages }).layout());
  const page = (i: number): LayoutResult["pages"][number] => {
    const p = get().pages[i];
    // Indices from outside are validated at the boundary
    if (!Number.isInteger(i) || !p) throw new ValidationError("page");
    return p;
  };
  // Fonts the document uses that the font pack cannot supply
  const missingFonts = deps.fonts.missing(model.fonts);
  const info: DocumentInfo = { kind: "word", sourceFormat: model.sourceFormat, encrypted: deps.encrypted || model.encrypted === true, ...(model.title ? { title: model.title } : {}), ...(model.author ? { author: model.author } : {}) };
  const raster = (i: number, scale: number, area: RectPt | undefined, signal?: AbortSignal): Bitmap => {
    // Bail before any work if already cancelled
    if (signal?.aborted) throw new CancelledError();
    try {
      return renderScene(page(i).scene, { scale, ...(area ? { area } : {}), paper: view.paper, ...(signal ? { signal } : {}) }, deps.fonts, deps.images);
    } catch (e) {
      // Aborts surface as CancelledError (convention §10)
      if (signal?.aborted) throw new CancelledError();
      throw e;
    }
  };
  const handle: WordHandle = {
    kind: "word", info,
    get warnings(): readonly Warning[] {
      // Reader warnings plus layout truncation and font substitution
      const w = toWarnings(model.warnings);
      if (layout?.truncated) w.push({ code: "pages-truncated", count: 1 });
      if (missingFonts.length) w.push({ code: "fonts-substituted", count: missingFonts.length });
      return w;
    },
    missingFonts,
    get pageCount(): number { return get().pages.length; },
    pageSize(i: number): SizePt { const s = page(i).scene; return { w: s.width, h: s.height }; },
    setView(v: WordView): void {
      // Only a change of layout-relevant fields forces re-layout (paper only changes pixels)
      if (v.mode !== view.mode || v.markup !== view.markup || v.fieldCodes !== view.fieldCodes || v.webWidthPt !== view.webWidthPt) layout = undefined;
      view = v;
    },
    async render(req: PageRenderRequest, signal?: AbortSignal): Promise<Bitmap> { return raster(req.page, req.scale, undefined, signal); },
    async renderArea(req: AreaRenderRequest, signal?: AbortSignal): Promise<Bitmap> { return raster(req.page, req.scale, req.area, signal); },
    hitTest(i: number, pt: PointPt): Hit | undefined {
      const p = page(i);
      // Links take priority over text positions
      const link = p.links.find((l) => pt.x >= l.rect.x && pt.x <= l.rect.x + l.rect.w && pt.y >= l.rect.y && pt.y <= l.rect.y + l.rect.h);
      const pos = positionAt(i, p.runs, pt);
      if (!link && !pos) return undefined;
      return { ...(pos ? { pos } : {}), ...(link ? { link } : {}) };
    },
    selectionRects(from: Pos, to: Pos) { return selectionRects(from, to, (i) => get().pages[i]?.runs ?? []); },
    textRuns(i: number): readonly TextRun[] { return page(i).runs; },
    text(range?: { readonly from: Pos; readonly to: Pos }): string {
      // A range uses the laid-out runs; no range gives the whole document in reading order
      if (range) return selectionText(range.from, range.to, (i) => get().pages[i]?.runs ?? []);
      const out: string[] = [];
      plain(model.blocks, out);
      return out.join("\n");
    },
    async find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]> {
      // Hits are capped and carry exact glyph-edge rectangles
      const hits: FindHit[] = [];
      const max = opts.maxResults ?? Infinity;
      get().pages.forEach((pg, index) => {
        if (signal?.aborted || hits.length >= max) return;
        // Exact rectangles from the character edges of each line
        for (const run of pg.runs) for (const at of findInText(run.text, query, opts)) {
          const q = query.trim().replace(/\s+/g, " ");
          const x0 = run.edgesPt[at] ?? run.rect.x, x1 = run.edgesPt[Math.min(at + q.length, run.text.length)] ?? run.rect.x + run.rect.w;
          if (hits.length < max) hits.push({ kind: "paged", index, rect: { x: x0, y: run.rect.y, w: x1 - x0, h: run.rect.h }, text: run.text.slice(at, at + q.length) });
        }
      });
      if (signal?.aborted) throw new CancelledError();
      return hits;
    },
    outline(): readonly OutlineItem[] { return buildOutlineTree(get().headings.map((h) => ({ title: h.title, level: h.level, target: { kind: "page", index: h.page } }))); },
    links(i: number): readonly LinkRegion[] { return page(i).links; },
    dispose(): void {
      // Idempotent: drops the layout so pages can be garbage collected
      if (disposed) return;
      disposed = true;
      layout = undefined;
      // The decoded pictures of this document go back to the shared budget at once
      deps.images.release();
    },
  };
  return handle;
}
