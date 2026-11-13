// Cached, cancellable loading of bitmaps and page data (architect §7.2). Each hook asks the host through the shared
// priority queue, keeps results in an LRU cache and cancels the request when the component no longer needs it.
import { useEffect, useRef, useState } from "react";
import type { Bitmap, OutlineItem } from "@viewdocs/core/domain";
import type { RectPt } from "@viewdocs/core/domain";
import { isCancelled } from "@viewdocs/core/errors";
import type { PageContent } from "@viewdocs/core/services";
import { LruCache } from "@viewdocs/core/features";
import { useRuntime } from "./runtime.js";

/** What a loading hook reports. */
export interface Loaded<T> {
  readonly value: T | undefined;
  /** True while a request for the current key is outstanding. */
  readonly pending: boolean;
  /** True when the request failed (not when it was cancelled). */
  readonly failed: boolean;
}

/** Arguments shared by the page-bound hooks. */
export interface PageRequest {
  readonly docId: string;
  /** The document revision: a new revision (re-layout) makes every cached result stale. */
  readonly revision: number;
  readonly index: number;
  /** Load only while true (the page is near the viewport). */
  readonly enabled: boolean;
  /** 0 = visible, 1 = neighbour, 2 = thumbnail. */
  readonly priority: number;
}

/** Keeps `key` of a cache while the component that shows it is mounted and wants it: a bitmap on screen is never trimmed away. */
function usePin<T>(cache: LruCache<T>, key: string, enabled: boolean): void {
  useEffect(() => {
    // Only a component that asks for the value pins it; leaving the effect (scrolled away, key changed, unmount) releases it
    if (!enabled) return undefined;
    cache.pin(key);
    return () => { cache.unpin(key); };
  }, [cache, key, enabled]);
}

/** Loads one value by `key` through the queue; the cache is consulted first so scrolling back is instant. */
function useCachedLoad<T>(cache: LruCache<T>, key: string, enabled: boolean, priority: number, load: (signal: AbortSignal) => Promise<T>): Loaded<T> {
  const { queue } = useRuntime();
  // The most recent loader is read inside the effect so a changed closure does not restart the request
  const loadRef = useRef(load);
  loadRef.current = load;
  const [state, setState] = useState<{ readonly key: string; readonly failed: boolean }>({ key: "", failed: false });
  const [version, setVersion] = useState(0);

  useEffect(() => {
    // 1. Nothing to do when disabled or already cached
    if (!enabled || cache.has(key)) return undefined;
    // 2. Queue the request; leaving the effect (key change, scrolled away, unmount) aborts it
    const controller = new AbortController();
    queue.enqueue(priority, controller.signal, (signal) => loadRef.current(signal)).then(
      (value) => {
        // A result that arrives after the key changed is still useful for the cache, but must not touch state
        cache.set(key, value);
        if (!controller.signal.aborted) setVersion((v) => v + 1);
      },
      (err: unknown) => {
        // Cancellation is the normal outcome of scrolling away; only real failures are reported
        if (!controller.signal.aborted && !isCancelled(err)) setState({ key, failed: true });
      },
    );
    return () => { controller.abort(); };
  }, [cache, key, enabled, priority, queue]);

  // `version` only exists to re-render after the cache changed
  void version;
  const value = enabled ? cache.get(key) : undefined;
  const failed = state.key === key && state.failed;
  return { value, pending: enabled && value === undefined && !failed, failed };
}

/** Sizes in points of every page or slide; they arrive before any pixels so the page list can be laid out. */
export function usePageSizes(docId: string | undefined, revision: number): Loaded<readonly { readonly w: number; readonly h: number }[]> {
  const { viewer, sizes: cache } = useRuntime();
  return useCachedLoad(cache, `${docId ?? ""}:${revision}`, docId !== undefined, 0, () => viewer.pageSizes(docId ?? ""));
}

/** Result of `usePageBitmap`: the sharp bitmap, or the previous one (any scale) to show stretched until it arrives. */
export interface PageBitmap {
  readonly bitmap: Bitmap | undefined;
  /** True when `bitmap` is from another scale and should be stretched. */
  readonly stale: boolean;
  readonly pending: boolean;
  readonly failed: boolean;
}

/** The pixels of a page or slide at a scale, with a stale placeholder while the right scale loads. */
export function usePageBitmap(req: PageRequest & { readonly scale: number }): PageBitmap {
  // The cache key includes the scale bucket so zoom changes reuse bitmaps
  const { viewer, bitmaps } = useRuntime();
  const key = `${req.docId}:${req.revision}:${req.index}:${req.scale}`;
  const loaded = useCachedLoad(bitmaps, key, req.enabled, req.priority, (signal) => viewer.renderPage(req.docId, req.index, req.scale, signal));
  usePin(bitmaps, key, req.enabled);
  // Remember the last sharp bitmap of this page so a zoom change can show it (stretched) instead of a blank page
  const last = useRef<{ readonly page: string; readonly bitmap: Bitmap } | undefined>(undefined);
  const page = `${req.docId}:${req.revision}:${req.index}`;
  if (loaded.value) last.current = { page, bitmap: loaded.value };
  const placeholder = last.current?.page === page ? last.current.bitmap : undefined;
  return { bitmap: loaded.value ?? placeholder, stale: loaded.value === undefined && placeholder !== undefined, pending: loaded.pending, failed: loaded.failed };
}

/** One tile of a Word page at a high zoom. */
export function useTileBitmap(req: PageRequest & { readonly scale: number; readonly area: RectPt }): Loaded<Bitmap> {
  // The tile area is part of the key: tiles snap to a grid, so keys repeat while scrolling
  const { viewer, bitmaps } = useRuntime();
  const a = req.area;
  const key = `${req.docId}:${req.revision}:${req.index}:${req.scale}:tile:${a.x},${a.y},${a.w},${a.h}`;
  usePin(bitmaps, key, req.enabled);
  return useCachedLoad(bitmaps, key, req.enabled, req.priority, (signal) => viewer.renderTile(req.docId, req.index, req.scale, req.area, signal));
}

/** A thumbnail of a page or slide, at `scale` device px per point (the default when none is given). */
export function useThumbnail(req: PageRequest & { readonly scale?: number | undefined }): Loaded<Bitmap> {
  const { viewer, bitmaps } = useRuntime();
  const key = `${req.docId}:${req.revision}:${req.index}:thumb:${req.scale ?? ""}`;
  // A thumbnail on screen is pinned like a page, so a hidden window keeps what is showing
  usePin(bitmaps, key, req.enabled);
  return useCachedLoad(bitmaps, key, req.enabled, req.priority, (signal) => viewer.thumbnail(req.docId, req.index, req.scale, signal));
}

/** Text runs and link regions of a page (for the text layer, selection and links). */
export function usePageContent(req: PageRequest): Loaded<PageContent> {
  const { viewer, content: cache } = useRuntime();
  return useCachedLoad(cache, `${req.docId}:${req.revision}:${req.index}`, req.enabled, req.priority, () => viewer.pageContent(req.docId, req.index));
}

/** The outline tree of a document. */
export function useOutline(docId: string | undefined, revision: number): Loaded<readonly OutlineItem[]> {
  const { viewer, outlines: cache } = useRuntime();
  return useCachedLoad(cache, `${docId ?? ""}:${revision}`, docId !== undefined, 0, () => viewer.outline(docId ?? ""));
}
