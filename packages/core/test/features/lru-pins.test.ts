// Pinned entries of the byte-budgeted LRU (performance round 3, N-7): a bitmap on screen is pinned, so trimming the cache when the
// app is hidden keeps it, while every other entry goes.
import { describe, expect, it } from "vitest";
import { LruCache } from "../../src/features/render-plan/lru-cache.js";

/** A cache of byte arrays sized by their length. */
const cache = (budget: number): LruCache<Uint8Array> => new LruCache<Uint8Array>(budget, (b) => b.byteLength);
const bytes = (n: number): Uint8Array => new Uint8Array(n);

describe("LruCache pins", () => {
  it("[F-PERF-14] trimTo keeps pinned entries and drops the rest, oldest first", () => {
    // Three entries; the oldest is pinned
    const c = cache(1000);
    c.set("a", bytes(100)); c.set("b", bytes(100)); c.set("c", bytes(100));
    c.pin("a");
    // Trimming to nothing leaves exactly the pinned one (it may stay above the target: pins win)
    c.trimTo(0);
    expect([c.has("a"), c.has("b"), c.has("c")]).toEqual([true, false, false]);
    expect(c.bytes).toBe(100);
    // Once unpinned, it is an ordinary entry again
    c.unpin("a");
    c.trimTo(0);
    expect(c.size).toBe(0);
    expect(c.bytes).toBe(0);
  });

  it("[F-PERF-14] eviction under budget pressure skips pinned entries, and stops when only pinned entries are left", () => {
    // The budget holds three entries; the first is pinned, so adding a fourth evicts the second
    const c = cache(300);
    c.set("a", bytes(100)); c.set("b", bytes(100)); c.set("c", bytes(100));
    c.pin("a");
    c.set("d", bytes(100));
    expect([c.has("a"), c.has("b"), c.has("c"), c.has("d")]).toEqual([true, false, true, true]);
    // Everything pinned: the cache may exceed its budget rather than drop what is on screen, and eviction terminates
    c.pin("c"); c.pin("d");
    c.set("e", bytes(100));
    expect(c.has("a") && c.has("c") && c.has("d")).toBe(true);
    expect(c.bytes).toBeLessThanOrEqual(400);
  });

  it("[F-PERF-14] pins are counted: two holders of one key both have to release it", () => {
    // A key shown twice is pinned twice; trimming keeps it until the second release
    const c = cache(1000);
    c.set("a", bytes(50));
    c.pin("a"); c.pin("a");
    c.unpin("a");
    c.trimTo(0);
    expect(c.has("a")).toBe(true);
    c.unpin("a");
    c.trimTo(0);
    expect(c.has("a")).toBe(false);
    // An unpin without a pin is harmless
    c.unpin("never-pinned");
    expect(c.size).toBe(0);
  });

  it("[F-PERF-13] delete removes one key and releases its bytes, and ignores an absent key", () => {
    // Exact keys matter for caches whose keys are prefixes of each other (revision 1 and revision 12)
    const c = cache(1000);
    c.set("doc:1", bytes(10)); c.set("doc:12", bytes(20));
    c.delete("doc:1");
    expect([c.has("doc:1"), c.has("doc:12"), c.bytes]).toEqual([false, true, 20]);
    c.delete("doc:1");
    expect(c.bytes).toBe(20);
  });
});
