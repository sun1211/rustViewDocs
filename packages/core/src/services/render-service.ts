// Render scheduling, cancellation and the bitmap cache (architect §7.2).
// Pattern: $WORDCRAFT ui-egui canvas.rs (visible pages + neighbours, cache by page and scale).

import type { Bitmap } from "../domain/models.js";
import type { RectPt } from "../domain/units.js";
import { CancelledError, LimitError, ValidationError } from "../errors/index.js";
import { bitmapSize } from "../features/paged-view/coordinates.js";
import { LruCache } from "../features/render-plan/lru-cache.js";
import { planRender } from "../features/render-plan/plan.js";
import { pageCountOf, pageSizeOf, type PagedHandle } from "../features/paged-view/handles.js";
import type { DesignHandle, PdfHandle, VectorHandle, WordHandle } from "../interfaces/document-engine.js";
import type { OpenLimits } from "../domain/models.js";
import { Emitter } from "./events.js";
import type { Unsubscribe } from "../interfaces/platform.js";

/** A page or slide became available in the cache. */
export interface PageReadyEvent { readonly docId: string; readonly index: number; readonly key: string }

/** Renders pages/slides/tiles with caching, de-duplication and cancellation. */
/** Device px per point of a thumbnail when the caller does not say (a page is then about 120 px wide). */
export const THUMBNAIL_SCALE = 0.2;

export class RenderService {
  private readonly cache: LruCache<Bitmap>;
  private readonly inFlight = new Map<string, { readonly promise: Promise<Bitmap>; readonly controller: AbortController; readonly docId: string; readonly index: number }>();
  private readonly events = new Emitter<PageReadyEvent>();

  constructor(private readonly limits: OpenLimits, budgetBytes = 256 * 1024 * 1024) {
    // Budget by bytes: a 4K page bitmap is ~30 MB, so counting entries would be meaningless
    this.cache = new LruCache<Bitmap>(budgetBytes, (b) => b.rgba.byteLength);
  }

  /** Subscribes to page-ready events. */
  onPageReady(listener: (e: PageReadyEvent) => void): Unsubscribe { return this.events.on(listener); }

  /** Cache key: document, index, exact scale, tile and the view hash (paper/markup/mode change the pixels). */
  key(docId: string, index: number, scale: number, viewHash: string, tile?: RectPt, step?: number): string {
    const t = tile ? `@${tile.x.toFixed(1)},${tile.y.toFixed(1)}` : "";
    const s = step === undefined ? "" : `#${step}`;
    return `${docId}:${index}:${scale.toFixed(6)}:${viewHash}${t}${s}`;
  }

  /** Checks a request against the bitmap limits before any engine work (check before allocating). */
  private validate(handle: PagedHandle, index: number, scale: number): void {
    const count = pageCountOf(handle);
    // Indices from outside core are validated at the boundary
    if (!Number.isInteger(index) || index < 0 || index >= count) throw new ValidationError("index");
    if (!(scale > 0) || scale > this.limits.maxRenderScale) throw new LimitError("maxRenderScale", scale, this.limits.maxRenderScale);
    const size = pageSizeOf(handle, index);
    const px = bitmapSize(size.w, size.h, scale);
    if (Math.max(px.w, px.h) > this.limits.maxBitmapSide) throw new LimitError("maxBitmapSide", Math.max(px.w, px.h), this.limits.maxBitmapSide);
  }

  /** Renders (or returns cached) a whole page or slide. */
  async render(docId: string, handle: PagedHandle, index: number, scale: number, viewHash = "", step?: number, signal?: AbortSignal): Promise<Bitmap> {
    this.validate(handle, index, scale);
    const k = this.key(docId, index, scale, viewHash, undefined, step);
    // Cache hit: no engine work
    const hit = this.cache.get(k);
    if (hit) return hit;
    // Same request already running: share it
    const running = this.inFlight.get(k);
    if (running) return running.promise;
    // Render exactly the scale asked for: the caller sized the page box to the pixels this scale gives, so any other scale would be resampled on screen
    return this.start(k, docId, index, signal, (sig) => renderPaged(handle, index, scale, step, sig));
  }

  /** Renders a tile of a Word or PDF page (high zoom). */
  async renderTile(docId: string, handle: WordHandle | PdfHandle | VectorHandle | DesignHandle, page: number, scale: number, area: RectPt, viewHash = "", signal?: AbortSignal): Promise<Bitmap> {
    // Tiles are bounded by area, not by page size, so only the scale limit applies
    if (!(scale > 0) || scale > this.limits.maxRenderScale) throw new LimitError("maxRenderScale", scale, this.limits.maxRenderScale);
    if (page < 0 || page >= handle.pageCount) throw new ValidationError("page");
    const k = this.key(docId, page, scale, viewHash, area);
    const hit = this.cache.get(k);
    if (hit) return hit;
    return this.start(k, docId, page, signal, (sig) => handle.renderArea({ page, scale, area }, sig));
  }

  /** Starts an engine render, links the caller's signal, caches and announces the result. */
  private start(k: string, docId: string, index: number, signal: AbortSignal | undefined, run: (s: AbortSignal) => Promise<Bitmap>): Promise<Bitmap> {
    const controller = new AbortController();
    // The caller's cancellation cancels the engine call too
    signal?.addEventListener("abort", () => controller.abort(), { once: true });
    const promise = run(controller.signal)
      .then((bmp) => {
        // A cancelled render is dropped even if the engine finished anyway
        if (controller.signal.aborted) throw new CancelledError();
        this.cache.set(k, bmp);
        this.events.emit({ docId, index, key: k });
        return bmp;
      })
      .finally(() => this.inFlight.delete(k));
    this.inFlight.set(k, { promise, controller, docId, index });
    return promise;
  }

  /** Plans and starts renders for the visible range; cancels in-flight pages that scrolled away. */
  prefetch(docId: string, handle: PagedHandle, visible: { readonly first: number; readonly last: number }, scale: number, viewHash = "", buffer = 1): readonly number[] {
    const total = pageCountOf(handle);
    const inFlight = [...this.inFlight.values()].filter((f) => f.docId === docId);
    const plan = planRender({
      total, visible, buffer, inFlight: inFlight.map((f) => f.index),
      isCached: (n) => this.cache.has(this.key(docId, n, scale, viewHash)),
    });
    // Cancel what is no longer wanted (the UI treats CancelledError as "no error")
    for (const f of inFlight) if (plan.cancel.includes(f.index)) f.controller.abort();
    // Fire-and-forget: results arrive through onPageReady; cancellations are expected and ignored here
    for (const n of plan.render) this.render(docId, handle, n, scale, viewHash).catch(() => undefined);
    return plan.render;
  }

  /** Thumbnail at the scale the caller needs for its size in device pixels (about 0.2 device px per point when it gives none). */
  thumbnail(docId: string, handle: PagedHandle, index: number, scale = THUMBNAIL_SCALE, signal?: AbortSignal): Promise<Bitmap> {
    return this.render(docId, handle, index, scale, "thumb", undefined, signal);
  }

  /** Drops every cached bitmap of a document (close, reload, view change). */
  invalidate(docId: string): void {
    // Cancel running renders of the document, then forget cached pixels
    for (const [k, f] of this.inFlight) if (f.docId === docId) { f.controller.abort(); this.inFlight.delete(k); }
    this.cache.deletePrefix(`${docId}:`);
  }

  /** Memory-pressure response: shrink the cache to a fraction of its budget. */
  trim(fraction: number): void { this.cache.trimTo(fraction); }

  /** Bytes held by the cache. */
  get cachedBytes(): number { return this.cache.bytes; }
}

/** Starts the engine render for any paged handle: pages for Word and PDF, slides (optionally a show step) for Slides. */
function renderPaged(handle: PagedHandle, index: number, scale: number, step: number | undefined, signal: AbortSignal): Promise<Bitmap> {
  // Slides take a slide index and an optional animation step; Word and PDF take a page index
  if (handle.kind === "slides") return handle.render(step === undefined ? { slide: index, scale } : { slide: index, scale, step }, signal);
  return handle.render({ page: index, scale }, signal);
}
