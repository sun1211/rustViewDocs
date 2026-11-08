// The vector kind through core (ADR 0022): detection, format matrix, opening, rendering, tiles, paper, selection, search, recents.
// The engine is the scripted fake; the real VectorCraft engine is tested in packages/engine-ts.
import { describe, expect, it } from "vitest";
import { DOCUMENT_KINDS, type PdfView } from "../../src/domain/index.js";
import { detectKind, extensionsFor, formatForExtension } from "../../src/formats/index.js";
import { isTextPaged, pageCountOf, pageSizeOf } from "../../src/features/paged-view/handles.js";
import { createViewer } from "../../src/services/create-viewer.js";
import type { ViewerService } from "../../src/services/viewer-service.js";
import { SETTINGS_KEY, decodeSettings } from "../../src/services/settings-service.js";
import { FakeClipboard, FakeClock, FakeDocumentEngine, FakeLinkLauncher, MemoryFileSource, MemoryKeyValueStore, TEST_LIMITS, fakeVector, fakeWord } from "../../src/testing/fakes.js";

const enc = new TextEncoder();
const VECTOR_BYTES = enc.encode('{\n  "format": "vectorcraft",\n  "version": 4,\n  "generator": "VectorCraft 0.21.0",\n  "document": { "version": 1, "artboards": [], "layers": [] }\n}\n');

/** A viewer over fakes whose engine returns a vector handle for `.vectorcraft` names (and a Word handle otherwise). */
async function setup(views: PdfView[] = []) {
  // The fake engine picks the handle kind from the file name, as the real one does from the content
  const files = new MemoryFileSource();
  const store = new MemoryKeyValueStore();
  const engine = new FakeDocumentEngine((req) => (req.name.endsWith(".vectorcraft") ? fakeVector(2, views) : fakeWord()));
  let n = 0;
  const viewer = await createViewer({ engine, files, store, clock: new FakeClock(), clipboard: new FakeClipboard(), launcher: new FakeLinkLauncher(), limits: TEST_LIMITS, platform: { "open.word": "full" }, fontPack: [], newId: () => `d${++n}` });
  return { viewer, files, store, art: files.add("p", "poster.vectorcraft", VECTOR_BYTES) };
}
/** The snapshot after the coalesced publish of the current tick. */
async function latest(viewer: ViewerService) { await Promise.resolve(); return viewer.snapshot(); }

describe("vector kind in core", () => {
  it("[F-VEC-02] knows the vector kind, its extensions and its content signature", () => {
    // The kind list, the format matrix rows (both names of the format), the picker extensions and detection by content
    expect(DOCUMENT_KINDS).toContain("vector");
    expect(formatForExtension("Poster.VectorCraft")).toMatchObject({ kind: "vector", format: "vectorcraft", openable: true, legacy: false, password: false });
    // The old name of the format still opens
    expect(formatForExtension("old.drawcraft")).toMatchObject({ kind: "vector", format: "vectorcraft", openable: true });
    expect(extensionsFor(["vector"])).toEqual(["vectorcraft", "drawcraft"]);
    // Content wins over the extension: a JSON header naming the format is a vector document under any name
    expect(detectKind(VECTOR_BYTES, "x.bin")).toMatchObject({ container: "json", kind: "vector", format: "vectorcraft", extensionMismatch: false });
    expect(detectKind(VECTOR_BYTES, "x.docx")).toMatchObject({ kind: "vector", extensionMismatch: true });
    // The legacy format name and a byte-order mark are accepted too
    const legacy = enc.encode('﻿{ "format": "drawcraft", "version": 1, "document": {} }');
    expect(detectKind(legacy, "a.json").kind).toBe("vector");
    // Other JSON is not a vector document; neither is text that merely mentions the format later than the header window
    expect(detectKind(enc.encode('{ "format": "geojson" }'), "a.json").kind).toBeUndefined();
    const late = enc.encode(`{ "pad": "${"x".repeat(5000)}", "format": "vectorcraft" }`);
    expect(detectKind(late, "a.json").kind).toBeUndefined();
  });

  it("[F-VEC-02] sends gzip data to the vector kind only when the extension says so", () => {
    // A compressed document starts 1f 8b; the JSON is inside, so only the extension can route it
    const gz = new Uint8Array([0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255, 1, 2, 3]);
    expect(detectKind(gz, "a.vectorcraft")).toMatchObject({ container: "gzip", kind: "vector", format: "vectorcraft" });
    expect(detectKind(gz, "a.drawcraft").kind).toBe("vector");
    // Any other name leaves the data unknown
    expect(detectKind(gz, "a.bin").kind).toBeUndefined();
    // A file named for VectorCraft that looks like JSON but has no readable header is routed to the reader (which reports it as damaged)
    expect(detectKind(enc.encode("{ truncated"), "a.vectorcraft")).toMatchObject({ container: "json", kind: "vector" });
    expect(detectKind(enc.encode("{ truncated"), "a.bin").kind).toBeUndefined();
    expect(detectKind(new Uint8Array([1, 2, 3, 4]), "a.vectorcraft").kind).toBeUndefined();
  });

  it("[F-VEC-01] opens a vector document into the viewer snapshot with its artboard count and paper", async () => {
    // The snapshot describes the document by kind: artboards for the count, `pdf` for the paper-only view
    const { viewer, art } = await setup();
    await viewer.openFiles([art]);
    const s = await latest(viewer);
    expect(s.documents).toHaveLength(1);
    expect(s.documents[0]).toMatchObject({ kind: "vector", count: 2, pdf: { paper: "light" } });
    // A vector document has no Word view (markup, field codes); the recents entry keeps the kind for its icon
    expect(s.documents[0]?.word).toBeUndefined();
    expect(s.recents[0]).toMatchObject({ name: "poster.vectorcraft", kind: "vector" });
  });

  it("[F-VEC-19] renders artboards and tiles, and caches the page bitmaps", async () => {
    // Artboard and tile renders go through the same paged path as Word and PDF; a repeated render is a cache hit
    const { viewer, art } = await setup();
    // Checks: tiles
    await viewer.openFiles([art]);
    expect(await viewer.pageSizes("d1")).toEqual([{ w: 800, h: 800 }, { w: 800, h: 800 }]);
    const a = await viewer.renderPage("d1", 0, 1);
    expect([a.width, a.height]).toEqual([800, 800]);
    expect(await viewer.renderPage("d1", 0, 1)).toBe(a);
    const tile = await viewer.renderTile("d1", 1, 2, { x: 0, y: 0, w: 100, h: 50 });
    expect([tile.width, tile.height]).toEqual([200, 100]);
    await expect(viewer.renderPage("d1", 2, 1)).rejects.toMatchObject({ kind: "validation" });
  });

  it("[F-VEC-19] sends only the paper to the engine and drops cached pixels when it changes", async () => {
    // The first view comes from the saved preference; a paper change is applied to the handle and invalidates the cache
    const views: PdfView[] = [];
    const { viewer, art } = await setup(views);
    await viewer.openFiles([art]);
    expect(views.at(-1)).toEqual({ paper: "light" });
    const before = await viewer.renderPage("d1", 0, 1);
    await viewer.setWordView("d1", { paper: "sepia" });
    expect(views.at(-1)).toEqual({ paper: "sepia" });
    expect((await latest(viewer)).documents[0]?.pdf).toEqual({ paper: "sepia" });
    // Same request, new pixels: compared by identity (a deep comparison of a 2.5 MB bitmap is slow)
    expect((await viewer.renderPage("d1", 0, 1)) === before).toBe(false);
  });

  it("[F-VEC-17] selects, copies and searches vector text through the shared page services", async () => {
    // Selection rectangles and copied text come from the handle; search hits and the artboard outline are plain data
    const { viewer, art } = await setup();
    await viewer.openFiles([art]);
    const rects = await viewer.selectText("d1", { page: 0, run: 0, offset: 1 }, { page: 0, run: 0, offset: 4 });
    expect(rects).toEqual([{ page: 0, rect: { x: 40, y: 40, w: 18, h: 14 } }]);
    expect(await viewer.copySelection("d1")).toBe(true);
    // Search runs through the engine's find; the outline lists the artboards
    const outcome = await viewer.search("d1", "board", {});
    expect(outcome.hits).toEqual([{ kind: "paged", index: 1, rect: { x: 40, y: 40, w: 30, h: 14 }, text: "board" }]);
    expect(await viewer.outline("d1")).toMatchObject([{ title: "Artboard 1", target: { kind: "page", index: 0 } }, { title: "Artboard 2", target: { kind: "page", index: 1 } }]);
    expect((await viewer.pageContent("d1", 0)).links).toHaveLength(0);
  });

  it("[F-VEC-18] helpers read page counts and sizes of every paged handle", () => {
    // The shared helpers keep the kind branching in one place; a vector handle is a text-paged one
    const h = fakeVector(3);
    expect(pageCountOf(h)).toBe(3);
    expect(pageSizeOf(h, 1)).toEqual({ w: 800, h: 800 });
    expect(isTextPaged(h)).toBe(true);
    expect(pageCountOf(fakeWord(4))).toBe(4);
  });

  it("[F-VEC-21] keeps vector recents when settings are saved and read back", async () => {
    // The persisted recents schema accepts the new kind (old files with other kinds still decode)
    const { viewer, store, art } = await setup();
    await viewer.openFiles([art]);
    // The recents list is persisted as JSON; reading it back must keep the kind
    const raw = store.get(SETTINGS_KEY);
    expect(raw).toBeDefined();
    expect(decodeSettings(raw!).recents[0]?.kind).toBe("vector");
  });
});
