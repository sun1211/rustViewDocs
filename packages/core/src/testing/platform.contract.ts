// Contract suites for platform adapters (convention §12): FileSource and KeyValueStore.

import type { FileSource, KeyValueStore, OpenedFile } from "../interfaces/platform.js";
import type { TestApi } from "./test-api.js";

/** FileSource adapters: read returns the exact bytes; there is no write method. */
export function fileSourceContract(t: TestApi, make: () => Promise<{ readonly source: FileSource; readonly file: OpenedFile; readonly bytes: Uint8Array }>): void {
  t.describe("FileSource contract", () => {
    t.it("[F-CORE-16] reads the exact bytes", async () => {
      // The source must hand back the bytes unchanged and report their size
      const { source, file, bytes } = await make();
      const got = await source.read(file);
      t.expect(Array.from(got)).toEqual(Array.from(bytes));
      t.expect(file.size).toBe(bytes.length);
    });
    t.it("[F-CORE-16] has no write method", async () => {
      // Read-only by construction (architect §9.3)
      const { source } = await make();
      const names = [...Object.keys(source), ...Object.getOwnPropertyNames(Object.getPrototypeOf(source) ?? {})];
      t.expect(names.some((n) => /^(write|save|delete|remove|rename|lock)/i.test(n))).toBe(false);
    });
  });
}

/** KeyValueStore adapters: set/get/delete round-trip and missing keys are undefined. */
export function keyValueStoreContract(t: TestApi, make: () => KeyValueStore): void {
  t.describe("KeyValueStore contract", () => {
    t.it("[F-CORE-11] round-trips values and returns undefined for missing keys", () => {
      const s = make();
      // Missing keys read as undefined
      t.expect(s.get("missing")).toBe(undefined);
      // The last write wins
      s.set("k", "v1");
      s.set("k", "v2");
      t.expect(s.get("k")).toBe("v2");
      // Delete removes the key
      s.delete("k");
      t.expect(s.get("k")).toBe(undefined);
    });
  });
}
