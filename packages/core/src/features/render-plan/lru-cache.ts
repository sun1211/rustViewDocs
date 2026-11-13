// Byte-budgeted LRU cache for bitmaps (architect §7.2 step 4).

/** LRU cache with a byte budget; values larger than the whole budget are never stored. */
export class LruCache<V> {
  private readonly map = new Map<string, { readonly v: V; readonly bytes: number }>();
  /** Keys that must stay while they are pinned (a bitmap on screen), with how many holders pinned each. */
  private readonly pins = new Map<string, number>();
  private used = 0;

  constructor(private readonly maxBytes: number, private readonly sizeOf: (v: V) => number) {}

  /** Returns a value and marks it most recently used. */
  get(key: string): V | undefined {
    const e = this.map.get(key);
    // Miss
    if (!e) return undefined;
    // Re-insert to move the key to the end of the Map's insertion order (= most recent)
    this.map.delete(key);
    this.map.set(key, e);
    return e.v;
  }
  /** True when the key is cached (does not change recency). */
  has(key: string): boolean { return this.map.has(key); }
  /** Stores a value and evicts least-recently-used entries until within budget. */
  set(key: string, v: V): void {
    const old = this.map.get(key);
    // Replacing a key releases its old bytes first
    if (old) { this.used -= old.bytes; this.map.delete(key); }
    const bytes = this.sizeOf(v);
    // A single value above the budget would evict everything for nothing
    if (bytes > this.maxBytes) return;
    this.map.set(key, { v, bytes });
    this.used += bytes;
    // Oldest unpinned keys are first in the Map: evict from the front until within budget
    this.evictWhile(() => this.used > this.maxBytes);
  }
  /** Removes one key (a no-op for an absent key), pinned or not. */
  delete(key: string): void {
    // An absent key has nothing to release
    const e = this.map.get(key);
    if (!e) return;
    this.used -= e.bytes;
    this.map.delete(key);
  }
  /** Keeps `key` while pinned: eviction and `trimTo` skip it. Pins count, so two holders of one key both have to unpin it. */
  pin(key: string): void { this.pins.set(key, (this.pins.get(key) ?? 0) + 1); }
  /** Releases one pin of `key`; the entry is then evictable again. */
  unpin(key: string): void {
    const n = this.pins.get(key) ?? 0;
    if (n <= 1) this.pins.delete(key); else this.pins.set(key, n - 1);
  }
  /** Evicts oldest-first, skipping pinned keys, for as long as `more()` says so (it stops when only pinned entries are left). */
  private evictWhile(more: () => boolean): void {
    if (!more()) return;
    // A Map iterator tolerates deleting the key it is on, so the oldest entries go without copying the key list
    for (const k of this.map.keys()) {
      // A pinned entry stays, however old
      if (this.pins.has(k)) continue;
      this.used -= this.map.get(k)?.bytes ?? 0;
      this.map.delete(k);
      if (!more()) return;
    }
  }
  /** Drops every key starting with a prefix (e.g. one document). */
  deletePrefix(prefix: string): void {
    // Drop every entry of one document (keys start with its id) and release its bytes
    for (const k of [...this.map.keys()]) {
      if (!k.startsWith(prefix)) continue;
      this.used -= this.map.get(k)?.bytes ?? 0;
      this.map.delete(k);
    }
  }
  /** Shrinks to a fraction of the budget (memory-pressure response); pinned entries are kept, so it may stay above the target. */
  trimTo(fraction: number): void {
    // Evict oldest-first (Map order is insertion order) until under the reduced target
    const target = this.maxBytes * Math.min(1, Math.max(0, fraction));
    this.evictWhile(() => this.used > target);
  }
  /** Bytes currently held. */
  get bytes(): number { return this.used; }
  /** Number of entries. */
  get size(): number { return this.map.size; }
}
