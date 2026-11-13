// DesignHandle over the design engine (ADR 0023): screen sizes, bitmaps (whole screen and tiles), text runs, hit testing, selection, find and the outline of
// document pages with their screens. A screen is lowered to a display list on first use (a small bounded cache keeps recent ones) and rasterised per call by the
// display-list rasteriser. A screen that fails to lower is shown blank with a warning, never as a crash.
// Engine: $FIGCRAFT render (export of a frame), doc::Document::pages; handle shape follows `pdf/handle.ts`.

import {
  CancelledError, LimitError, ValidationError, findInText, positionAt, selectionRects, selectionText,
  type AreaRenderRequest, type Bitmap, type DesignHandle, type DocumentInfo, type FindHit, type FindOptions, type Hit, type LinkRegion, type OutlineItem,
  type PageRenderRequest, type PdfView, type PointPt, type Pos, type RectPt, type SizePt, type TextRun, type Warning, type WarningCode,
} from "@viewdocs/core";
import type { FontDb } from "../fonts/font-db.js";
import type { PageDisplay } from "../pdf/display.js";
import { pictureReductions, renderDisplay, weakReductions, type ReducedImages } from "../pdf/raster.js";
import type { PictureKeeper } from "../image/picture-cache.js";
import { lowerScreen, newEnv, screenBox, screensOf } from "./lower.js";
import type { DDocument, DNode } from "./model.js";

/** Screens kept lowered (display list and text runs). */
const PAGE_CACHE = 8;

/** Dependencies of a handle. */
export interface DesignHandleDeps { readonly fonts: FontDb; readonly maxPages: number; readonly maxBitmapSide: number; readonly pictures?: PictureKeeper }

/** A lowered screen. */
interface Lowered { readonly display: PageDisplay; readonly runs: readonly TextRun[] }

/** The warning code a note (an approximation or a skipped feature) is reported under. */
export function warningCodeOf(note: string): WarningCode {
  // Images, effects and budget overruns have their own codes; everything else is an unsupported feature
  if (note.startsWith("image-")) return "image-skipped";
  if (note.startsWith("effect:")) return "effect-not-drawn";
  if (note === "ops-capped") return "object-not-drawn";
  return "feature-not-supported";
}

/** Creates the handle. Throws nothing: a document without screens has one blank page. */
export function createDesignHandle(doc: DDocument, deps: DesignHandleDeps): DesignHandle {
  const all = screensOf(doc);
  const truncated = all.length > deps.maxPages;
  const list = truncated ? all.slice(0, Math.max(1, deps.maxPages)) : all;
  const notes = new Set<string>(doc.notes);
  let view: PdfView = { paper: "light" };
  let disposed = false;
  const cache = new Map<number, Lowered>();
  // Reduced copies of large images, kept across renders (the key is the decoded image, which goes with its lowered page)
  const shrunk: ReducedImages = deps.pictures ? pictureReductions(deps.pictures) : weakReductions();
  const blank: { readonly page: DNode; readonly node: DNode } | undefined = undefined;

  /** The screen record, validating the index at the boundary. */
  const screen = (i: number): { readonly page: DNode; readonly node: DNode } => {
    const s = Number.isInteger(i) ? list[i] : blank;
    if (!s) throw new ValidationError("page");
    return s;
  };
  /** The size of a screen in points. */
  const sizeOf = (i: number): SizePt => { const b = screenBox(screen(i).node); return { w: b[2] - b[0], h: b[3] - b[1] }; };
  /** The lowered screen (cached); a failure shows a blank screen. */
  const lowered = (i: number): Lowered => {
    const hit = cache.get(i);
    // Return early for the degenerate or already-answered case
    if (hit) { cache.delete(i); cache.set(i, hit); return hit; }
    const sc = screen(i);
    const size = sizeOf(i);
    let result: Lowered;
    try {
      const env = newEnv(doc, deps.fonts, (what) => notes.add(what), size.w, size.h, deps.pictures);
      const display = lowerScreen(env, sc.page, sc.node);
      result = { display, runs: env.runs };
    } catch (e) {
      // Hostile or damaged content must not take the viewer down: a blank screen and a warning
      if (e instanceof CancelledError) throw e;
      notes.add("ops-capped");
      result = { display: { width: size.w, height: size.h, ops: [] }, runs: [] };
    }
    // Notes the document met while making this screen's nodes (Figma files make nodes lazily)
    for (const n of doc.notes) notes.add(n);
    // Bounded cache: drop the least recently used screen
    cache.set(i, result);
    if (cache.size > PAGE_CACHE) { const oldest = cache.keys().next().value; if (oldest !== undefined) cache.delete(oldest); }
    return result;
  };
  const raster = (i: number, scale: number, area: RectPt | undefined, signal?: AbortSignal): Bitmap => {
    // Bail before any work if already cancelled; refuse a bitmap past the limit before anything is allocated
    if (signal?.aborted) throw new CancelledError();
    const size = sizeOf(i);
    const side = Math.max(area ? area.w : size.w, area ? area.h : size.h) * scale;
    if (!(scale > 0) || !Number.isFinite(side) || side > deps.maxBitmapSide) throw new LimitError("maxBitmapSide", side, deps.maxBitmapSide);
    const d = lowered(i).display;
    try {
      return renderDisplay(d, { scale, paper: view.paper, shrunk, ...(area ? { area } : {}), ...(signal ? { signal } : {}) });
    } catch (e) {
      // Aborts surface as CancelledError (convention §10)
      if (signal?.aborted) throw new CancelledError();
      throw e;
    }
  };
  const runsOf = (i: number): readonly TextRun[] => (list[i] ? lowered(i).runs : []);
  const info: DocumentInfo = { kind: "design", sourceFormat: doc.source, encrypted: false, ...(doc.name.trim() ? { title: doc.name.trim() } : {}) };

  return {
    kind: "design", info, missingFonts: [],
    get warnings(): readonly Warning[] {
      // Notes by code: the count is how many distinct features were approximated or left out; page truncation is reported too
      const counts = new Map<WarningCode, number>();
      for (const n of notes) { const c = warningCodeOf(n); counts.set(c, (counts.get(c) ?? 0) + 1); }
      if (truncated) counts.set("pages-truncated", 1);
      return [...counts].map(([code, count]) => ({ code, count }));
    },
    get pageCount(): number { return list.length; },
    pageSize(i: number): SizePt { return sizeOf(i); },
    setView(v: PdfView): void { view = v; },
    async render(req: PageRenderRequest, signal?: AbortSignal): Promise<Bitmap> { return raster(req.page, req.scale, undefined, signal); },
    async renderArea(req: AreaRenderRequest, signal?: AbortSignal): Promise<Bitmap> { return raster(req.page, req.scale, req.area, signal); },
    hitTest(i: number, pt: PointPt): Hit | undefined {
      screen(i);
      const pos = positionAt(i, runsOf(i), pt);
      return pos ? { pos } : undefined;
    },
    selectionRects(from: Pos, to: Pos) { return selectionRects(from, to, runsOf); },
    textRuns(i: number): readonly TextRun[] { screen(i); return runsOf(i); },
    text(range?: { readonly from: Pos; readonly to: Pos }): string {
      // A range uses the page runs; no range gives every screen's text in order, screens separated by a blank line
      if (range) return selectionText(range.from, range.to, runsOf);
      return list.map((_, i) => runsOf(i).map((r) => r.text).join("\n")).filter((t) => t.length > 0).join("\n\n");
    },
    async find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]> {
      const hits: FindHit[] = [];
      const max = opts.maxResults ?? Infinity;
      // Screens are searched in order; each hit carries the rectangle of its characters
      for (let index = 0; index < list.length && hits.length < max; index++) {
        if (signal?.aborted) throw new CancelledError();
        for (const run of runsOf(index)) {
          // Each match is mapped back to character edges for its exact rectangle
          for (const at of findInText(run.text, query, opts)) {
            const q = query.trim().replace(/\s+/g, " ");
            const x0 = run.edgesPt[at] ?? run.rect.x, x1 = run.edgesPt[Math.min(at + q.length, run.text.length)] ?? run.rect.x + run.rect.w;
            if (hits.length < max) hits.push({ kind: "paged", index, rect: { x: x0, y: run.rect.y, w: x1 - x0, h: run.rect.h }, text: run.text.slice(at, at + q.length) });
          }
        }
      }
      return hits;
    },
    outline(): readonly OutlineItem[] {
      // Document pages with their screens as children (each entry jumps to its page; a page jumps to its first screen)
      const items: OutlineItem[] = [];
      // One group per document page (screens of a page are neighbours), found by the page node itself
      list.forEach((sc, i) => {
        let group = items.find((g) => g.title === sc.page.name && g.target.index <= i && g.children.length > 0 && list[g.target.index]?.page === sc.page);
        if (!group) { group = { title: sc.page.name || "Page", level: 1, target: { kind: "page", index: i }, children: [] }; items.push(group); }
        // The screen under its page
        (group.children as OutlineItem[]).push({ title: sc.node.name || `Screen ${i + 1}`, level: 2, target: { kind: "page", index: i }, children: [] });
      });
      return items;
    },
    links(i: number): readonly LinkRegion[] { screen(i); return []; },
    dispose(): void {
      // Idempotent: drops the cache so screens can be garbage collected
      if (disposed) return;
      disposed = true;
      cache.clear();
      // The decoded images of this document go back to the shared budget at once
      deps.pictures?.release();
    },
  };
}
