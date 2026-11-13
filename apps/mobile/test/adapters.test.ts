// The small adapters of the host (plan MOB-12): the read-only file source, the write-behind settings store, and the TextDecoder
// that replaces Hermes' when it is too small for the engine.
import { describe, expect, it } from "vitest";
import { CancelledError, NotFoundError, PermissionError } from "@viewdocs/core";
import type { HostIo } from "../src/engine/host-io.js";
import { MobileFileSource } from "../src/engine/mobile-file-source.js";
import { SyncedKeyValueStore } from "../src/engine/synced-store.js";
import { PolyfillTextDecoder, installTextDecoder } from "../src/engine/text-decoder.js";

/** A device whose reads and stats behave as told. */
function io(over: Partial<HostIo>): HostIo {
  return { loadSettings: async () => ({}), saveSettings: async () => undefined, stat: async () => ({ name: "a.docx", size: 3 }), read: async () => new Uint8Array([1, 2, 3]), pick: async () => undefined, copyText: async () => undefined, openUrl: async () => undefined, loadFonts: async () => [], ...over };
}

describe("file source", () => {
  it("[F-MOB-03] describes a path by name and size, reads it, and maps device errors to typed errors without the path", async () => {
    // 1. The happy path
    const files = new MobileFileSource(io({}));
    const file = await files.describe("/x/a.docx");
    expect(file).toEqual({ id: "/x/a.docx", name: "a.docx", size: 3 });
    expect((await files.read(file)).byteLength).toBe(3);
    // 2. A missing file is "not found", a refused one is a permission error; neither message carries the path
    const missing = new MobileFileSource(io({ stat: async () => { throw new Error("ENOENT: /x/a.docx"); } }));
    await expect(missing.describe("/x/a.docx")).rejects.toBeInstanceOf(NotFoundError);
    const denied = new MobileFileSource(io({ read: async () => { throw new Error("Permission denied"); } }));
    await expect(denied.read({ id: "/x/a.docx", name: "a.docx", size: 3 })).rejects.toBeInstanceOf(PermissionError);
    await missing.describe("/x/a.docx").catch((e: Error) => expect(e.message).not.toContain("/x/"));
  });

  it("[F-MOB-03] a pick that was cancelled by the user or aborted by the caller opens nothing", async () => {
    // The picker answers undefined when the user cancels; an aborted signal is a cancel
    expect(await new MobileFileSource(io({})).pick({ kinds: ["word"], multiple: false })).toBeUndefined();
    const controller = new AbortController();
    controller.abort();
    await expect(new MobileFileSource(io({ pick: async () => ["/x/a.docx"] })).pick({ kinds: ["word"], multiple: false }, controller.signal)).rejects.toBeInstanceOf(CancelledError);
  });
});

describe("settings store", () => {
  it("[F-MOB-03] reads synchronously, folds changes made in one turn into one save, and never runs two saves at once", async () => {
    // Saves take a moment; changes made meanwhile wait for the next one
    const saves: Record<string, string>[] = [];
    let running = 0;
    let overlap = false;
    // Set up what the step below needs
    const store = new SyncedKeyValueStore({ a: "1" }, async (entries) => { running += 1; overlap = overlap || running > 1; await new Promise((r) => setTimeout(r, 5)); saves.push({ ...entries }); running -= 1; }, () => undefined);
    expect(store.get("a")).toBe("1");
    store.set("b", "2");
    store.set("c", "3");
    store.delete("a");
    await store.flush();
    store.set("d", "4");
    await store.flush();
    expect(overlap).toBe(false);
    expect(saves.at(-1)).toEqual({ b: "2", c: "3", d: "4" });
    expect(saves.length).toBeLessThanOrEqual(3);
  });

  it("[F-MOB-03] a failed save is reported and does not break reading or the next save", async () => {
    // The first save fails, the second succeeds
    let calls = 0;
    let errors = 0;
    // Set up what the step below needs
    const store = new SyncedKeyValueStore({}, async () => { calls += 1; if (calls === 1) throw new Error("disk full"); }, () => { errors += 1; });
    store.set("a", "1");
    await store.flush();
    store.set("b", "2");
    await store.flush();
    expect(errors).toBe(1);
    expect(store.get("a")).toBe("1");
    expect(calls).toBe(2);
  });
});

describe("text decoder", () => {
  it("[F-MOB-03] decodes the encodings the engine needs: UTF-8 (fatal or lenient), UTF-16 in both orders, and latin1/windows-1252", () => {
    // 1. UTF-8 with a three-byte and a four-byte character
    expect(new PolyfillTextDecoder("utf-8").decode(new Uint8Array([0x48, 0xe2, 0x82, 0xac, 0xf0, 0x9f, 0x98, 0x80]))).toBe("H€😀");
    // 2. Invalid bytes: replacement character, or an error when fatal
    expect(new PolyfillTextDecoder("utf-8").decode(new Uint8Array([0xff]))).toBe("�");
    expect(() => new PolyfillTextDecoder("utf-8", { fatal: true }).decode(new Uint8Array([0xff]))).toThrow(TypeError);
    // 3. UTF-16 little and big endian
    expect(new PolyfillTextDecoder("utf-16le").decode(new Uint8Array([0x41, 0x00, 0x42, 0x00]))).toBe("AB");
    expect(new PolyfillTextDecoder("utf-16be").decode(new Uint8Array([0x00, 0x41, 0x00, 0x42]))).toBe("AB");
    // 4. latin1 is windows-1252: 0x80 is the euro sign, 0xe9 is é
    expect(new PolyfillTextDecoder("latin1").decode(new Uint8Array([0x80, 0xe9]))).toBe("€é");
    // 5. An unknown label is a RangeError, like the platform class
    expect(() => new PolyfillTextDecoder("klingon")).toThrow(RangeError);
  });

  it("[F-MOB-03] keeps a complete platform decoder and replaces a missing or partial one", () => {
    // A platform class that knows only UTF-8 (like Hermes') is replaced; a complete one is kept
    class Utf8Only { constructor(label = "utf-8") { if (label !== "utf-8") throw new RangeError("label"); } decode(): string { return ""; } }
    const partial: { TextDecoder?: unknown } = { TextDecoder: Utf8Only };
    installTextDecoder(partial);
    // Check the outcome
    expect(partial.TextDecoder).toBe(PolyfillTextDecoder);
    const missing: { TextDecoder?: unknown } = {};
    installTextDecoder(missing);
    expect(missing.TextDecoder).toBe(PolyfillTextDecoder);
    const complete: { TextDecoder?: unknown } = { TextDecoder: globalThis.TextDecoder };
    installTextDecoder(complete);
    expect(complete.TextDecoder).toBe(globalThis.TextDecoder);
  });
});
