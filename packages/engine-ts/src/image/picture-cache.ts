// One byte budget for every picture the engine keeps while drawing (performance round 3, N-4): decoded pictures, their reduced
// copies, and the decoded images of PDF pages. Before it, a decoded 12 MP photo (46 MiB) lived as long as the document that
// referred to it, one reduced copy per zoom step stayed beside it, and nothing counted any of it.
// Anything evicted is simply made again when it is needed (decoding and reducing are deterministic), so the budget changes how
// much memory the engine holds, never what it draws.

import { LruCache } from "@viewdocs/core";

/** What the cache holds: anything whose pixels are a byte array (a decoded picture, a reduced copy, a PDF image). */
export interface PictureLike { readonly rgba: Uint8Array }

/** What the readers and handles need from the cache: keep a picture made from an owner, and give back what this holder kept. */
export interface PictureKeeper {
  /** The picture made from `owner` under `tag`: kept from before, or made now with `make`. */
  keep<V extends PictureLike>(owner: object, tag: string, make: () => V | undefined): V | undefined;
  /** The picture kept from `owner` under `tag`, or undefined when there is none (nothing is made). */
  peek<V extends PictureLike>(owner: object, tag: string): V | undefined;
  /** Drops every picture this holder kept (its document closed). */
  release(): void;
}

/** A byte-budgeted LRU of pictures, keyed by the identity of the object a picture was made from plus a tag. */
export class PictureCache {
  private readonly lru: LruCache<PictureLike>;
  /** Stable numeric ids for the objects pictures are made from (weak: an id goes with its object). */
  private readonly ids = new WeakMap<object, number>();
  /** Makes that failed (a picture that cannot be decoded is not tried again on every draw), by owner and tag. */
  private readonly failed = new WeakMap<object, Set<string>>();
  private next = 1;

  /** @param maxBytes the budget; a single picture above it is made, used and not kept */
  constructor(maxBytes: number) {
    // The LRU counts the bytes of the pixel arrays, which is where the memory is
    this.lru = new LruCache<PictureLike>(maxBytes, (p) => p.rgba.byteLength);
  }

  /** The stable id of an owner object, made on first use. */
  private idOf(owner: object): number {
    let id = this.ids.get(owner);
    if (id === undefined) { id = this.next++; this.ids.set(owner, id); }
    return id;
  }

  /**
   * The picture made from `owner` under `tag`: kept from before, or made now with `make` and kept (within the budget). A `make`
   * that returns undefined is remembered as a failure for this owner and tag, so it is not run again. A `scope` (the set of keys one
   * document made) collects the keys that were stored, so `forget(scope)` can drop them when that document closes.
   */
  keep<V extends PictureLike>(owner: object, tag: string, make: () => V | undefined, scope?: Set<string>): V | undefined {
    // 1. A failure seen before stays a failure
    if (this.failed.get(owner)?.has(tag)) return undefined;
    // 2. A hit moves the picture to the front of the LRU
    const key = `${this.idOf(owner)}:${tag}`;
    const hit = this.lru.get(key);
    if (hit) return hit as V;
    // 3. A miss makes it; failures are noted, successes are stored (the LRU drops what no longer fits)
    const made = make();
    if (!made) {
      const tags = this.failed.get(owner) ?? new Set<string>();
      tags.add(tag);
      this.failed.set(owner, tags);
      return undefined;
    }
    this.lru.set(key, made);
    scope?.add(key);
    return made;
  }

  /** The picture kept from `owner` under `tag`, or undefined (a failed make is not a picture). A hit counts as a use. */
  peek<V extends PictureLike>(owner: object, tag: string): V | undefined {
    return this.lru.get(`${this.idOf(owner)}:${tag}`) as V | undefined;
  }

  /** Drops the pictures a document kept (the keys in its scope) and empties the scope; keys already evicted are simply absent. */
  forget(scope: Set<string>): void {
    for (const key of scope) this.lru.delete(key);
    scope.clear();
  }

  /** Drops every kept picture (the host asks for this when the app is hidden or idle). Remembered failures stay: they hold no memory. */
  clear(): void {
    // Evicting down to zero releases every byte; the ids stay valid, so a picture used again is simply made again
    this.lru.trimTo(0);
  }

  /** Bytes held now. */
  get bytes(): number { return this.lru.bytes; }

  /** Pictures held now. */
  get size(): number { return this.lru.size; }
}
