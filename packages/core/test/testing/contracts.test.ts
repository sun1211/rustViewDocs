import { describe, expect, it } from "vitest";
import { MemoryFileSource, MemoryKeyValueStore, compareImages, blankBitmap, fileSourceContract, keyValueStoreContract } from "../../src/testing/index.js";

// The in-memory fakes must satisfy the same contracts real adapters run
fileSourceContract({ describe, it, expect: expect as never }, async () => {
  const source = new MemoryFileSource();
  const bytes = new Uint8Array([1, 2, 3]);
  return { source, file: source.add("a", "a.txt", bytes), bytes };
});
keyValueStoreContract({ describe, it, expect: expect as never }, () => new MemoryKeyValueStore());

describe("compareImages", () => {
  it("[F-CORE-16] counts differing pixels with a tolerance", () => {
    // One changed channel is one differing pixel unless the tolerance absorbs it
    const a = blankBitmap(2, 2), b = blankBitmap(2, 2);
    b.rgba[0] = 0;
    expect(compareImages(a, b).differentPixels).toBe(1);
    expect(compareImages(a, b, 255).differentPixels).toBe(0);
    // Different sizes are reported, not compared
    expect(compareImages(a, blankBitmap(3, 2)).sameSize).toBe(false);
  });
});
