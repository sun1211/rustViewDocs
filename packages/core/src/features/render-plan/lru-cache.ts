// Byte-budgeted LRU cache for bitmaps (architect §7.2 step 4).

/** LRU cache with a byte budget; values larger than the whole budget are never stored. */
export class LruCache<V> {
  private readonly map = new Map<string, { readonly v: V; readonly bytes: number }>();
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
    // Oldest keys are first in the Map: evict from the front
    while (this.used > this.maxBytes) {
      const oldest = this.map.keys().next();
      if (oldest.done) break;
      this.used -= this.map.get(oldest.value)?.bytes ?? 0;
      this.map.delete(oldest.value);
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
  /** Shrinks to a fraction of the budget (memory-pressure response). */
  trimTo(fraction: number): void {
    // Evict oldest-first (Map order is insertion order) until under the target
    const target = this.maxBytes * Math.min(1, Math.max(0, fraction));
    // Evict oldest first until under the reduced target
    while (this.used > target) {
      const oldest = this.map.keys().next();
      if (oldest.done) break;
      this.used -= this.map.get(oldest.value)?.bytes ?? 0;
      this.map.delete(oldest.value);
    }
  }
  /** Bytes currently held. */
  get bytes(): number { return this.used; }
  /** Number of entries. */
  get size(): number { return this.map.size; }
}
