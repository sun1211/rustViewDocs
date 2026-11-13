// PdfHandle over the PDF engine (ADR 0021): page sizes, bitmaps (whole page and tiles), text runs, hit testing,
// selection, find, bookmarks and links. A page is interpreted on first use into a display list plus text runs; a small
// bounded cache keeps recent pages. A page that fails to interpret is shown blank with a warning, never as a crash.
// Engine: $PDFCRAFT render::{PageRenderer, PageText, inspect} behaviour; handle shape follows `word/handle.ts`.

import {
  CancelledError, CorruptDocumentError, ValidationError, WARNING_CODES, findInText, positionAt, selectionRects, selectionText,
  type AreaRenderRequest, type Bitmap, type DocumentInfo, type FindHit, type FindOptions, type Hit, type LinkRegion, type OutlineItem, type PageRenderRequest,
  type PdfHandle, type PdfView, type PointPt, type Pos, type RectPt, type SizePt, type TextRun, type Warning, type WarningCode,
} from "@viewdocs/core";
import type { FontDb } from "../fonts/font-db.js";
import type { PictureKeeper } from "../image/picture-cache.js";
import type { PageDisplay } from "./display.js";
import type { PdfDocument } from "./document.js";
import type { InterpContext } from "./interp.js";
import { PdfStream, PdfString, textOf, type PdfDict } from "./objects.js";
import { readOutline } from "./outline.js";
import { Destinations, collectPages, hiddenGroups, interpretPage, pageLinks, type PdfPageInfo } from "./page.js";
import { pictureReductions, renderDisplay, weakReductions, type ReducedImages } from "./raster.js";
import { buildRuns, pageText } from "./text.js";

/** Pages kept interpreted (display list and runs): the pages being viewed. */
const PAGE_CACHE = 10;
/** Pages whose text was read without the page being viewed (search indexing, find): only their runs are kept, which are small. */
const RUNS_CACHE = 64;
/** Pages and fonts looked at when reporting fonts that are not embedded. */
const MISSING_SCAN_PAGES = 200;
const MISSING_SCAN_FONTS = 2000;

/** Dependencies of a handle. */
export interface PdfHandleDeps { readonly fonts: FontDb; /** The engine's picture budget (decoded images and their reductions); without one they live as long as their page. */ readonly pictures?: PictureKeeper; /** Whether JPEGs drawn small may be decoded at reduced size (default yes). */ readonly reducedJpeg?: boolean }

/** A page that has been interpreted. */
interface Interpreted { readonly display: PageDisplay; readonly runs: readonly TextRun[] }

/** Standard-14 family names: expected to be substituted, not worth reporting. */
const STD14 = /^(helvetica|arial|times|timesnewroman|courier|couriernew|symbol|zapfdingbats)/i;

/** Creates the handle. Throws CorruptDocumentError when the document has no pages. */
export function createPdfHandle(doc: PdfDocument, deps: PdfHandleDeps): PdfHandle {
  const { pages, truncated } = collectPages(doc, doc.limits.maxPages);
  if (pages.length === 0) throw new CorruptDocumentError("no pages");
  // Page object numbers → indexes, for destinations and bookmarks
  const pageIndex = new Map<number, number>();
  pages.forEach((p, i) => { if (p.num >= 0 && !pageIndex.has(p.num)) pageIndex.set(p.num, i); });
  const dests = new Destinations(doc, pageIndex);
  const ctx: InterpContext = { doc, fonts: deps.fonts, fontCache: new WeakMap(), hiddenOcgs: hiddenGroups(doc), pictures: deps.pictures, reducedJpeg: deps.reducedJpeg };
  let view: PdfView = { paper: "light" };
  let disposed = false;
  const cache = new Map<number, Interpreted>();
  // Text-only reads keep to their own small cache and one stashed page, so reading the text of a long document never pushes the pages
  // being viewed out of `cache` (they would be interpreted again, and their images decoded again, on the next render or zoom)
  const runsCache = new Map<number, readonly TextRun[]>();
  let stash: { readonly index: number; readonly result: Interpreted } | undefined;
  let outline: readonly OutlineItem[] | undefined;
  const linkCache = new Map<number, readonly LinkRegion[]>();
  const missingFonts = scanMissingFonts(doc, pages);
  // Reduced copies of large images, kept across renders: the page, its thumbnail and every tile of a scan reduce the same picture.
  // The key is the decoded image, which belongs to an interpreted page, so an entry goes when its page leaves the page cache
  const shrunk: ReducedImages = deps.pictures ? pictureReductions(deps.pictures) : weakReductions();

  /** The page record, validating the index at the boundary. */
  const page = (i: number): PdfPageInfo => {
    const p = Number.isInteger(i) ? pages[i] : undefined;
    if (!p) throw new ValidationError("page");
    return p;
  };
  /** Interprets a page without keeping it; a failure gives a blank page and a warning. */
  const interpret = (i: number): Interpreted => {
    // The page record validates the index; the interpreter then runs under its own budgets
    const p = page(i);
    try {
      const r = interpretPage(ctx, p);
      return { display: r.display, runs: buildRuns(r.glyphs) };
    } catch (e) {
      // Hostile or damaged content must not take the viewer down: a blank page and a warning
      if (e instanceof CancelledError) throw e;
      doc.warn("object-not-drawn");
      return { display: { width: p.width, height: p.height, ops: [] }, runs: [] };
    }
  };
  /** The interpreted page for viewing (cached); a failure shows a blank page. */
  const interpreted = (i: number): Interpreted => {
    // 1. A page in the cache moves to the front
    const hit = cache.get(i);
    if (hit) { cache.delete(i); cache.set(i, hit); return hit; }
    // 2. The page whose text was just read is the one about to be shown (the text layer and the bitmap are asked for together): reuse it
    const result = stash?.index === i ? stash.result : interpret(i);
    if (stash?.index === i) stash = undefined;
    // 3. Bounded cache: drop the least recently used page
    cache.set(i, result);
    if (cache.size > PAGE_CACHE) { const oldest = cache.keys().next().value; if (oldest !== undefined) cache.delete(oldest); }
    return result;
  };
  const raster = (i: number, scale: number, area: RectPt | undefined, signal?: AbortSignal): Bitmap => {
    // Bail before any work if already cancelled
    if (signal?.aborted) throw new CancelledError();
    const d = interpreted(i).display;
    try {
      return renderDisplay(d, { scale, paper: view.paper, shrunk, ...(area ? { area } : {}), ...(signal ? { signal } : {}) });
    } catch (e) {
      // Aborts surface as CancelledError (convention §10)
      if (signal?.aborted) throw new CancelledError();
      throw e;
    }
  };
  /** The text runs of a page; a page that is not being viewed is read without entering the page cache. */
  const runsOf = (i: number): readonly TextRun[] => {
    if (!pages[i]) return [];
    // 1. A page being viewed answers from the page cache (no change of its recency: reading text is not viewing)
    const shown = cache.get(i);
    if (shown) return shown.runs;
    // 2. A page read for its text before answers from the runs cache
    const kept = runsCache.get(i);
    if (kept) { runsCache.delete(i); runsCache.set(i, kept); return kept; }
    // 3. Otherwise interpret it, keep only the runs (and the page itself in the one-entry stash, in case it is shown next)
    const result = interpret(i);
    stash = { index: i, result };
    runsCache.set(i, result.runs);
    if (runsCache.size > RUNS_CACHE) { const oldest = runsCache.keys().next().value; if (oldest !== undefined) runsCache.delete(oldest); }
    return result.runs;
  };
  const info: DocumentInfo = { kind: "pdf", sourceFormat: "pdf", encrypted: doc.encrypted, ...infoStrings(doc) };

  return {
    kind: "pdf", info, missingFonts,
    get warnings(): readonly Warning[] {
      // Reader and interpreter warnings (only codes core knows), plus page truncation and substituted fonts
      const known = new Set<string>(WARNING_CODES);
      const w: Warning[] = [...doc.warnings].filter(([c]) => known.has(c)).map(([code, count]) => ({ code: code as WarningCode, count }));
      if (truncated) w.push({ code: "pages-truncated", count: 1 });
      if (missingFonts.length > 0) w.push({ code: "fonts-substituted", count: missingFonts.length });
      return w;
    },
    get pageCount(): number { return pages.length; },
    pageSize(i: number): SizePt { const p = page(i); return { w: p.width, h: p.height }; },
    setView(v: PdfView): void { view = v; },
    async render(req: PageRenderRequest, signal?: AbortSignal): Promise<Bitmap> { return raster(req.page, req.scale, undefined, signal); },
    async renderArea(req: AreaRenderRequest, signal?: AbortSignal): Promise<Bitmap> { return raster(req.page, req.scale, req.area, signal); },
    hitTest(i: number, pt: PointPt): Hit | undefined {
      page(i);
      // Links take priority over text positions
      const link = this.links(i).find((l) => pt.x >= l.rect.x && pt.x <= l.rect.x + l.rect.w && pt.y >= l.rect.y && pt.y <= l.rect.y + l.rect.h);
      const pos = positionAt(i, runsOf(i), pt);
      if (!link && !pos) return undefined;
      return { ...(pos ? { pos } : {}), ...(link ? { link } : {}) };
    },
    selectionRects(from: Pos, to: Pos) { return selectionRects(from, to, runsOf); },
    textRuns(i: number): readonly TextRun[] { page(i); return runsOf(i); },
    text(range?: { readonly from: Pos; readonly to: Pos }): string {
      // A range uses the page runs; no range gives every page's text in order, pages separated by a blank line
      if (range) return selectionText(range.from, range.to, runsOf);
      return pages.map((_, i) => pageText(runsOf(i))).filter((t) => t.length > 0).join("\n\n");
    },
    async find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]> {
      const hits: FindHit[] = [];
      const max = opts.maxResults ?? Infinity;
      // Pages are searched in order; each hit carries the exact edge-based rectangle of its characters
      for (let index = 0; index < pages.length && hits.length < max; index++) {
        if (signal?.aborted) throw new CancelledError();
        // Search each run's text; hits are mapped back to character edges for exact rectangles
        for (const run of runsOf(index)) {
          for (const at of findInText(run.text, query, opts)) {
            const q = query.trim().replace(/\s+/g, " ");
            const x0 = run.edgesPt[at] ?? run.rect.x, x1 = run.edgesPt[Math.min(at + q.length, run.text.length)] ?? run.rect.x + run.rect.w;
            // The result cap is checked per hit, not only per page
            if (hits.length < max) hits.push({ kind: "paged", index, rect: { x: x0, y: run.rect.y, w: x1 - x0, h: run.rect.h }, text: run.text.slice(at, at + q.length) });
          }
        }
      }
      return hits;
    },
    outline(): readonly OutlineItem[] { return (outline ??= readOutline(doc, dests)); },
    links(i: number): readonly LinkRegion[] {
      const p = page(i);
      // Link regions are computed once per page and cached
      let l = linkCache.get(i);
      if (!l) { l = pageLinks(doc, p, dests); linkCache.set(i, l); }
      return l;
    },
    dispose(): void {
      // Idempotent: drops the caches so pages can be garbage collected
      if (disposed) return;
      disposed = true;
      cache.clear(); linkCache.clear(); runsCache.clear(); stash = undefined;
      // The decoded images of this document go back to the shared budget at once
      deps.pictures?.release();
    },
  };
}

/** Title and author from the trailer's /Info dictionary (text strings). Document content: never logged. */
function infoStrings(doc: PdfDocument): { title?: string; author?: string } {
  // Title and author come from the trailer's /Info dictionary as PDF text strings
  const info = doc.dict(doc.trailer.get("Info"));
  const out: { title?: string; author?: string } = {};
  const t = doc.resolve(info?.get("Title")), a = doc.resolve(info?.get("Author"));
  if (t instanceof PdfString) { const s = textOf(t).trim(); if (s) out.title = s; }
  if (a instanceof PdfString) { const s = textOf(a).trim(); if (s) out.author = s; }
  return out;
}

/** Names of fonts used by the first pages that are neither embedded nor standard (they will be substituted). */
function scanMissingFonts(doc: PdfDocument, pages: readonly PdfPageInfo[]): readonly string[] {
  // Collected names are de-duplicated and sorted for a stable report
  const missing = new Set<string>();
  // Each font dictionary is looked at once however many pages share it
  const seen = new Set<PdfDict>();
  // Look at each page's font resources; descriptors say whether a program is embedded (nothing is parsed here)
  for (const p of pages.slice(0, MISSING_SCAN_PAGES)) {
    const fonts = doc.dict(p.resources?.get("Font"));
    if (!fonts) continue;
    for (const [, v] of fonts) {
      const f = doc.dict(v);
      if (!f || seen.has(f) || seen.size >= MISSING_SCAN_FONTS) continue;
      seen.add(f);
      const name = fontMissingName(doc, f);
      if (name) missing.add(name);
    }
  }
  return [...missing].sort();
}

/** The base font name when the font is not embedded and not one of the standard 14; undefined otherwise. */
function fontMissingName(doc: PdfDocument, f: PdfDict): string | undefined {
  const sub = doc.name(f, "Subtype");
  if (sub === "Type3") return undefined;
  // Composite fonts keep their descriptor in the descendant
  // Composite fonts keep their descriptor in the descendant font
  const holder = sub === "Type0" ? doc.dict(doc.array(f, "DescendantFonts")?.[0]) : f;
  const fd = doc.dict(holder?.get("FontDescriptor"));
  // A program stream under any FontFile key means the font is embedded
  const embedded = fd !== undefined && ["FontFile", "FontFile2", "FontFile3"].some((k) => doc.resolve(fd.get(k)) instanceof PdfStream);
  if (embedded) return undefined;
  const base = (doc.name(f, "BaseFont") ?? "").replace(/^[A-Z]{6}\+/, "");
  if (base === "" || STD14.test(base.replace(/[\s,_-]/g, ""))) return undefined;
  return base;
}
