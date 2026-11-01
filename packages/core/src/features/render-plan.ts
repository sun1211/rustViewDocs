// Which items to render and a byte-budgeted LRU cache for the results.

export interface RenderPlanInput {
  total: number;
  visible: { first: number; last: number };
  /** Extra items to prefetch on each side. */
  buffer: number;
  isCached: (index: number) => boolean;
}

/** Visible items first (top to bottom), then neighbours nearest-first. Cached items are skipped. */
export function planRender(i: RenderPlanInput): number[] {
  const out: number[] = [];
  // Only valid, not-yet-cached indexes are worth rendering
  const push = (n: number) => { if (n >= 0 && n < i.total && !i.isCached(n)) out.push(n); };
  // 1. The visible pages first, top to bottom: the user is looking at these
  for (let n = i.visible.first; n <= i.visible.last; n++) push(n);
  // 2. Then neighbours, nearest first, alternating below/above, so a short scroll finds them ready
  for (let d = 1; d <= i.buffer; d++) { push(i.visible.last + d); push(i.visible.first - d); }
  return out;
}

export class LruCache<V> {
  private readonly map = new Map<string, { v: V; bytes: number }>();
  private used = 0;
  constructor(private readonly maxBytes: number, private readonly sizeOf: (v: V) => number) {}

  get(key: string): V | undefined {
    const e = this.map.get(key);
    // Cache miss
    if (!e) return undefined;
    // Re-insert to mark as most recently used (a Map iterates in insertion order)
    this.map.delete(key);
    this.map.set(key, e);
    return e.v;
  }
  has(key: string): boolean { return this.map.has(key); }
  set(key: string, v: V): void {
    const old = this.map.get(key);
    // Replacing a key: release its old bytes before accounting for the new value
    if (old) { this.used -= old.bytes; this.map.delete(key); }
    const bytes = this.sizeOf(v);
    // A single item above the whole budget is never cached: it would evict everything for nothing
    if (bytes > this.maxBytes) return;
    this.map.set(key, { v, bytes });
    this.used += bytes;
    // Evict least-recently-used entries (the first keys of the Map) until under the byte budget
    while (this.used > this.maxBytes) {
      const oldest = this.map.keys().next();
      if (oldest.done) break;
      this.used -= this.map.get(oldest.value)!.bytes;
      this.map.delete(oldest.value);
    }
  }
  deletePrefix(prefix: string): void {
    for (const k of [...this.map.keys()]) if (k.startsWith(prefix)) { this.used -= this.map.get(k)!.bytes; this.map.delete(k); }
  }
  clear(): void { this.map.clear(); this.used = 0; }
  get bytes(): number { return this.used; }
  get size(): number { return this.map.size; }
}
