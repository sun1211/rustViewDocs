// VectorHandle over the vector engine (ADR 0022): artboard sizes, bitmaps (whole artboard and tiles), text runs, hit testing,
// selection, find and the artboard outline. An artboard is lowered to a display list on first use (a small bounded cache keeps recent
// ones) and rasterised per call by the PDF engine's display-list rasteriser. An artboard that fails to lower is shown blank with a
// warning, never as a crash.
// Engine: $VECTORCRAFT render (artboard export), doc::Artboard; handle shape follows `pdf/handle.ts`.

import {
  CancelledError, LimitError, ValidationError, findInText, positionAt, selectionRects, selectionText,
  type AreaRenderRequest, type Bitmap, type DocumentInfo, type FindHit, type FindOptions, type Hit, type LinkRegion, type OutlineItem,
  type PageRenderRequest, type PdfView, type PointPt, type Pos, type RectPt, type SizePt, type TextRun, type VectorHandle, type Warning, type WarningCode,
} from "@viewdocs/core";
import type { FontDb } from "../fonts/font-db.js";
import type { PageDisplay } from "../pdf/display.js";
import { pictureReductions, renderDisplay, weakReductions, type ReducedImages } from "../pdf/raster.js";
import type { PictureKeeper } from "../image/picture-cache.js";
import { lowerArtboard, newEnv } from "./lower.js";
import { nodeBox } from "./live.js";
import type { VArtboard, VDocument } from "./model.js";
import { unionBox } from "./paths.js";
import { textRunsOf } from "./text.js";

/** Artboards kept lowered (display list and text runs). */
const PAGE_CACHE = 8;

/** Dependencies of a handle. */
export interface VectorHandleDeps { readonly fonts: FontDb; readonly maxPages: number; readonly maxBitmapSide: number; readonly pictures?: PictureKeeper }

/** A lowered artboard. */
interface Lowered { readonly display: PageDisplay; readonly runs: readonly TextRun[] }

/** The warning code a note (an approximation or a skipped feature) is reported under. */
export function warningCodeOf(note: string): WarningCode {
  // Images, effects and budget overruns have their own codes; everything else is an unsupported feature
  if (note.startsWith("image-")) return "image-skipped";
  if (note.startsWith("effect:")) return "effect-not-drawn";
  if (note === "ops-capped") return "object-not-drawn";
  return "feature-not-supported";
}

/** The artboards to show: the document's own, else one around the content, else a letter page. */
function boards(doc: VDocument): readonly VArtboard[] {
  // A document without a usable artboard still opens: its content's box (or a page) stands in
  if (doc.artboards.length > 0) return doc.artboards;
  const box = doc.layers.reduce<readonly [number, number, number, number] | undefined>((acc, n) => unionBox(acc, nodeBox(n)), undefined);
  const [x0, y0, x1, y1] = box && box[2] > box[0] && box[3] > box[1] ? box : [0, 0, 612, 792];
  return [{ id: 1, name: "Artboard 1", x0, y0, x1, y1, color: undefined }];
}

/** Creates the handle. */
export function createVectorHandle(doc: VDocument, deps: VectorHandleDeps): VectorHandle {
  const all = boards(doc);
  const truncated = all.length > deps.maxPages;
  const list = truncated ? all.slice(0, Math.max(1, deps.maxPages)) : all;
  const notes = new Set<string>(doc.notes);
  let view: PdfView = { paper: "light" };
  let disposed = false;
  const cache = new Map<number, Lowered>();
  // Reduced copies of large images, kept across renders (the key is the decoded image, which goes with its lowered page)
  const shrunk: ReducedImages = deps.pictures ? pictureReductions(deps.pictures) : weakReductions();

  /** The artboard record, validating the index at the boundary. */
  const board = (i: number): VArtboard => {
    const b = Number.isInteger(i) ? list[i] : undefined;
    if (!b) throw new ValidationError("page");
    return b;
  };
  /** The lowered artboard (cached); a failure shows a blank artboard. */
  const lowered = (i: number): Lowered => {
    const hit = cache.get(i);
    if (hit) { cache.delete(i); cache.set(i, hit); return hit; }
    const b = board(i);
    let result: Lowered;
    try {
      const env = newEnv(doc, b, deps.fonts, (what) => notes.add(what), deps.pictures);
      result = { display: lowerArtboard(env, b), runs: textRunsOf(env, b) };
    } catch (e) {
      // Hostile or damaged content must not take the viewer down: a blank artboard and a warning
      if (e instanceof CancelledError) throw e;
      notes.add("ops-capped");
      result = { display: { width: b.x1 - b.x0, height: b.y1 - b.y0, ops: [] }, runs: [] };
    }
    // Bounded cache: drop the least recently used artboard
    cache.set(i, result);
    if (cache.size > PAGE_CACHE) { const oldest = cache.keys().next().value; if (oldest !== undefined) cache.delete(oldest); }
    return result;
  };
  const raster = (i: number, scale: number, area: RectPt | undefined, signal?: AbortSignal): Bitmap => {
    // Bail before any work if already cancelled
    if (signal?.aborted) throw new CancelledError();
    // A bitmap larger than the limit (or not a finite size) is refused before anything is allocated
    const side = Math.max(area ? area.w : board(i).x1 - board(i).x0, area ? area.h : board(i).y1 - board(i).y0) * scale;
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
  const info: DocumentInfo = { kind: "vector", sourceFormat: "vectorcraft", encrypted: false, ...(doc.title.trim() ? { title: doc.title.trim() } : {}) };

  return {
    kind: "vector", info, missingFonts: [],
    get warnings(): readonly Warning[] {
      // Notes by code: the count is how many distinct features were approximated or left out; page truncation is reported too
      const counts = new Map<WarningCode, number>();
      for (const n of notes) { const c = warningCodeOf(n); counts.set(c, (counts.get(c) ?? 0) + 1); }
      if (truncated) counts.set("pages-truncated", 1);
      return [...counts].map(([code, count]) => ({ code, count }));
    },
    get pageCount(): number { return list.length; },
    pageSize(i: number): SizePt { const b = board(i); return { w: b.x1 - b.x0, h: b.y1 - b.y0 }; },
    setView(v: PdfView): void { view = v; },
    async render(req: PageRenderRequest, signal?: AbortSignal): Promise<Bitmap> { return raster(req.page, req.scale, undefined, signal); },
    async renderArea(req: AreaRenderRequest, signal?: AbortSignal): Promise<Bitmap> { return raster(req.page, req.scale, req.area, signal); },
    hitTest(i: number, pt: PointPt): Hit | undefined {
      board(i);
      const pos = positionAt(i, runsOf(i), pt);
      return pos ? { pos } : undefined;
    },
    selectionRects(from: Pos, to: Pos) { return selectionRects(from, to, runsOf); },
    textRuns(i: number): readonly TextRun[] { board(i); return runsOf(i); },
    text(range?: { readonly from: Pos; readonly to: Pos }): string {
      // A range uses the page runs; no range gives every artboard's text in order, artboards separated by a blank line
      if (range) return selectionText(range.from, range.to, runsOf);
      return list.map((_, i) => runsOf(i).map((r) => r.text).join("\n")).filter((t) => t.length > 0).join("\n\n");
    },
    async find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]> {
      const hits: FindHit[] = [];
      // Each run's matches are found in its text, then mapped back to the character edges
      const max = opts.maxResults ?? Infinity;
      // Artboards are searched in order; each hit carries the rectangle of its characters
      for (let index = 0; index < list.length && hits.length < max; index++) {
        if (signal?.aborted) throw new CancelledError();
        for (const run of runsOf(index)) {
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
      // One entry per artboard, each jumping to its page
      return list.map((b, i) => ({ title: b.name, level: 1, target: { kind: "page", index: i }, children: [] }));
    },
    links(i: number): readonly LinkRegion[] { board(i); return []; },
    dispose(): void {
      // Idempotent: drops the cache so artboards can be garbage collected
      if (disposed) return;
      disposed = true;
      cache.clear();
      // The decoded images of this document go back to the shared budget at once
      deps.pictures?.release();
    },
  };
}
