// Scene scheduling and caching for Word pages and Slides.

import type { Scene } from "../domain/scene.js";
import { LruCache, planRender } from "../features/render-plan.js";
import { sceneBytes } from "../features/scene-svg.js";
import { ViewDocsError, outOfRange } from "../errors/index.js";
import type { SlidesHandle, WordHandle } from "../interfaces/engine.js";

type Paged = WordHandle | SlidesHandle;
const count = (h: Paged) => (h.kind === "word" ? h.pageCount : h.slideCount);

export class RenderService {
  private readonly cache: LruCache<Scene>;
  private readonly inflight = new Map<string, Promise<Scene>>();

  constructor(budgetBytes = 64 * 1024 * 1024) { this.cache = new LruCache(budgetBytes, sceneBytes); }

  private key(docId: string, i: number) { return `${docId}:${i}`; }

  async scene(docId: string, handle: Paged, index: number): Promise<Scene> {
    if (!Number.isInteger(index) || index < 0 || index >= count(handle)) throw outOfRange(handle.kind === "word" ? "Page" : "Slide", index);
    const k = this.key(docId, index);
    const hit = this.cache.get(k);
    if (hit) return hit;
    const pending = this.inflight.get(k);
    if (pending) return pending;
    const p = Promise.resolve(handle.renderScene(index)).then((s) => { this.cache.set(k, s); return s; }).finally(() => this.inflight.delete(k));
    this.inflight.set(k, p);
    return p;
  }

  /** Renders the visible range first, then neighbours, skipping cached items. Stops when `isCancelled` returns true. */
  async prefetch(docId: string, handle: Paged, visible: { first: number; last: number }, buffer = 2, isCancelled: () => boolean = () => false): Promise<void> {
    const todo = planRender({ total: count(handle), visible, buffer, isCached: (n) => this.cache.has(this.key(docId, n)) });
    for (const n of todo) {
      if (isCancelled()) throw new ViewDocsError("CANCELLED", "Rendering was cancelled.");
      await this.scene(docId, handle, n);
    }
  }

  drop(docId: string): void { this.cache.deletePrefix(`${docId}:`); }
  get cachedBytes(): number { return this.cache.bytes; }
}
