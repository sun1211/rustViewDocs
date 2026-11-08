// Reading VectorCraft files (F-VEC-01, 02, 18): plain JSON, gzip, the three file versions, the old format name, the header checks and typed
// errors, the engine's own detection, and the document properties and outline the handle reports.
import { describe, expect, it } from "vitest";
import { UnsupportedFormatError, CorruptDocumentError, type VectorHandle } from "@viewdocs/core";
import { gzipSync } from "fflate";
import { readVectorFile } from "../src/vector/read.js";
import { artboard, box, layer, red, vectorBytes, vectorDoc } from "./fixtures/vector.js";
import { LIMITS, engine, openBytes } from "./helpers.js";

/** A small document: one red box. */
const small = (extra: Partial<Parameters<typeof vectorDoc>[0]> = {}): Uint8Array => vectorBytes(vectorDoc({ layers: [layer([box(10, 10, 50, 50, [red])])], ...extra }));

describe("F-VEC-01 opening files", () => {
  it("[F-VEC-01] opens plain JSON and gzip-compressed JSON, and the old format name", async () => {
    // The same document three ways: plain, gzip (told apart by its magic bytes) and under the format name `drawcraft`
    for (const bytes of [small(), vectorBytes(vectorDoc({ layers: [layer([box(10, 10, 50, 50, [red])])] }), { gzip: true }), small({ format: "drawcraft", version: 1 })]) {
      const h = await openBytes("a.vectorcraft", bytes);
      expect(h.kind).toBe("vector");
      expect(h.info).toMatchObject({ kind: "vector", sourceFormat: "vectorcraft", encrypted: false });
      expect((h as VectorHandle).pageCount).toBe(1);
    }
  });

  it("[F-VEC-01] reads file versions 1 to 4 and refuses a newer one with a typed error", async () => {
    // A version above 4 is "too new" (UnsupportedFormatError); 1 to 4 open; a byte-order mark and an unknown field are harmless
    for (const version of [1, 2, 3, 4]) expect((await openBytes("a.vectorcraft", small({ version }))).kind).toBe("vector");
    await expect(openBytes("a.vectorcraft", small({ version: 5 }))).rejects.toBeInstanceOf(UnsupportedFormatError);
    const bom = new Uint8Array([0xef, 0xbb, 0xbf, ...small({ extra: { future_field: { a: [1, 2, 3] } } })]);
    expect((await openBytes("a.vectorcraft", bom)).kind).toBe("vector");
  });

  it("[F-VEC-01] rejects data that is not a VectorCraft document with a typed error", async () => {
    // Not JSON, JSON of another kind, a header without a document, damaged gzip: all CorruptDocumentError, never a crash
    const enc = (s: string): Uint8Array => new TextEncoder().encode(s);
    for (const bytes of [enc("{ not json"), enc('{"format":"geojson","document":{}}'), enc('{"format":"vectorcraft","version":4}'), enc("[1,2,3]"), new Uint8Array([0x1f, 0x8b, 8, 0, 1, 2, 3, 4, 5, 6])]) {
      await expect(openBytes("a.vectorcraft", bytes)).rejects.toBeInstanceOf(CorruptDocumentError);
    }
  });

  it("[F-VEC-01] reports the document properties (title, artboards, generator) in the handle's info", async () => {
    // The title becomes the info title; the artboard names the outline entries (F-VEC-18)
    const h = (await openBytes("a.vectorcraft", small({ title: "  Poster  ", artboards: [artboard(0, 0, 100, 50, "Front"), artboard(0, 100, 100, 150, "Back")] }))) as VectorHandle;
    expect(h.info.title).toBe("Poster");
    expect(h.pageCount).toBe(2);
    expect(h.outline()).toEqual([{ title: "Front", level: 1, target: { kind: "page", index: 0 }, children: [] }, { title: "Back", level: 1, target: { kind: "page", index: 1 }, children: [] }]);
    expect(readVectorFile(small({ title: "T" }), LIMITS)).toMatchObject({ title: "T", generator: "VectorCraft test writer", version: 4, units: "Points" });
  });
});

describe("F-VEC-02 detection by content", () => {
  it("[F-VEC-02] detects a VectorCraft document by its JSON header or by gzip with the extension, whatever the name", async () => {
    // The engine's detect agrees with core's: content wins over the extension, gzip needs the extension
    const e = await engine();
    // Checks: whatever the name
    expect(await e.detect(small(), "anything.bin")).toEqual({ kind: "vector", format: "vectorcraft", encrypted: false });
    expect(await e.detect(small({ format: "drawcraft" }), "old.drawcraft")).toEqual({ kind: "vector", format: "vectorcraft", encrypted: false });
    const gz = gzipSync(small());
    expect(await e.detect(gz, "a.vectorcraft")).toEqual({ kind: "vector", format: "vectorcraft", encrypted: false });
    expect(await e.detect(gz, "a.bin")).toBeUndefined();
    expect(await e.detect(new TextEncoder().encode('{"format":"geojson"}'), "a.json")).toBeUndefined();
  });
});
