// The design kind through core (ADR 0023): detection, format matrix, opening, rendering, tiles, paper, selection, search, recents.
// The engine is the scripted fake; the real FigCraft engine is tested in packages/engine-ts.
import { describe, expect, it } from "vitest";
import { strToU8, zipSync } from "fflate";
import { DOCUMENT_KINDS, type PdfView } from "../../src/domain/index.js";
import { detectKind, extensionsFor, formatForExtension } from "../../src/formats/index.js";
import { isTextPaged, pageCountOf, pageSizeOf } from "../../src/features/paged-view/handles.js";
import { createViewer } from "../../src/services/create-viewer.js";
import type { ViewerService } from "../../src/services/viewer-service.js";
import { SETTINGS_KEY, decodeSettings } from "../../src/services/settings-service.js";
import { FakeClipboard, FakeClock, FakeDocumentEngine, FakeLinkLauncher, MemoryFileSource, MemoryKeyValueStore, TEST_LIMITS, fakeDesign, fakeWord } from "../../src/testing/fakes.js";

const enc = new TextEncoder();
const JSON_BYTES = enc.encode('{\n  "format": "figcraft",\n  "version": 1,\n  "name": "Ridgeline",\n  "pages": [],\n  "nodes": {}\n}\n');
const ZIP_BYTES = zipSync({ "document.json": strToU8("{}"), "thumbnail.png": new Uint8Array([1, 2, 3]) });

/** A viewer over fakes whose engine returns a design handle for `.figcraft` names (and a Word handle otherwise). */
async function setup(views: PdfView[] = []) {
  // The fake engine picks the handle kind from the file name, as the real one does from the content
  const files = new MemoryFileSource();
  const store = new MemoryKeyValueStore();
  const engine = new FakeDocumentEngine((req) => (req.name.endsWith(".figcraft") ? fakeDesign(2, views) : fakeWord()));
  let n = 0;
  const viewer = await createViewer({ engine, files, store, clock: new FakeClock(), clipboard: new FakeClipboard(), launcher: new FakeLinkLauncher(), limits: TEST_LIMITS, platform: { "open.word": "full" }, fontPack: [], newId: () => `d${++n}` });
  return { viewer, files, store, app: files.add("p", "ridgeline.figcraft", JSON_BYTES) };
}
/** The snapshot after the coalesced publish of the current tick. */
async function latest(viewer: ViewerService) { await Promise.resolve(); return viewer.snapshot(); }

describe("design kind in core", () => {
  it("[F-FIG-02] knows the design kind, its extension and its content signatures", () => {
    // The kind list, the format matrix row, the picker extensions; a zip with document.json and a JSON header are designs, whatever the name
    expect(DOCUMENT_KINDS).toContain("design");
    expect(formatForExtension("App.FigCraft")).toMatchObject({ kind: "design", format: "figcraft", openable: true, legacy: false, password: false });
    // FigCraft files and, since ADR 0024, Figma files
    expect(extensionsFor(["design"])).toEqual(["figcraft", "fig"]);
    expect(detectKind(ZIP_BYTES, "x.bin")).toMatchObject({ container: "zip", kind: "design", format: "figcraft", extensionMismatch: false });
    expect(detectKind(JSON_BYTES, "x.bin")).toMatchObject({ container: "json", kind: "design", format: "figcraft" });
    expect(detectKind(JSON_BYTES, "x.docx")).toMatchObject({ kind: "design", extensionMismatch: true });
    // A zip of another kind is not a design; a JSON that names another format is not one either
    expect(detectKind(zipSync({ "other.txt": strToU8("x") }), "a.bin").kind).toBeUndefined();
    expect(detectKind(enc.encode('{ "format": "geojson" }'), "a.json").kind).toBeUndefined();
  });

  it("[F-FIG-02] routes damaged files named for FigCraft to the reader, which reports them", () => {
    // Truncated JSON and a broken zip with the extension are damaged designs; the same bytes under another name stay unknown
    expect(detectKind(enc.encode("{ truncated"), "a.figcraft")).toMatchObject({ container: "json", kind: "design" });
    expect(detectKind(new Uint8Array([0x50, 0x4b, 3, 4, 1, 2]), "a.figcraft")).toMatchObject({ container: "zip", kind: "design" });
    expect(detectKind(enc.encode("{ truncated"), "a.bin").kind).toBeUndefined();
  });

  it("[F-FIG-01] opens a design into the viewer snapshot with its screen count and paper", async () => {
    // The snapshot describes the document by kind: screens for the count, `pdf` for the paper-only view
    const { viewer, app } = await setup();
    await viewer.openFiles([app]);
    const s = await latest(viewer);
    expect(s.documents[0]).toMatchObject({ kind: "design", count: 2, pdf: { paper: "light" } });
    expect(s.documents[0]?.word).toBeUndefined();
    expect(s.recents[0]).toMatchObject({ name: "ridgeline.figcraft", kind: "design" });
  });

  it("[F-FIG-15] renders screens and tiles, caches bitmaps, and sends only the paper to the engine", async () => {
    // Screen and tile renders go through the shared paged path; a paper change reaches the handle and drops the cache
    const views: PdfView[] = [];
    // Checks: tiles
    const { viewer, app } = await setup(views);
    await viewer.openFiles([app]);
    expect(await viewer.pageSizes("d1")).toEqual([{ w: 390, h: 844 }, { w: 390, h: 844 }]);
    const a = await viewer.renderPage("d1", 0, 1);
    expect([a.width, a.height]).toEqual([390, 844]);
    expect(await viewer.renderPage("d1", 0, 1)).toBe(a);
    const tile = await viewer.renderTile("d1", 1, 2, { x: 0, y: 0, w: 100, h: 50 });
    expect([tile.width, tile.height]).toEqual([200, 100]);
    await expect(viewer.renderPage("d1", 2, 1)).rejects.toMatchObject({ kind: "validation" });
    expect(views.at(-1)).toEqual({ paper: "light" });
    await viewer.setWordView("d1", { paper: "sepia" });
    expect(views.at(-1)).toEqual({ paper: "sepia" });
    expect((await latest(viewer)).documents[0]?.pdf).toEqual({ paper: "sepia" });
    expect((await viewer.renderPage("d1", 0, 1)) === a).toBe(false);
  });

  it("[F-FIG-13] selects, copies and searches design text through the shared page services, and lists the outline", async () => {
    // Selection rectangles and copied text come from the handle; the outline has document pages with their screens
    const { viewer, app } = await setup();
    // Checks: copies
    await viewer.openFiles([app]);
    expect(await viewer.selectText("d1", { page: 0, run: 0, offset: 1 }, { page: 0, run: 0, offset: 4 })).toEqual([{ page: 0, rect: { x: 24, y: 40, w: 24, h: 18 } }]);
    expect(await viewer.copySelection("d1")).toBe(true);
    expect((await viewer.search("d1", "screen", {})).hits).toEqual([{ kind: "paged", index: 1, rect: { x: 24, y: 40, w: 48, h: 18 }, text: "screen" }]);
    expect(await viewer.outline("d1")).toMatchObject([{ title: "Page 1", children: [{ title: "Home", target: { kind: "page", index: 0 } }, { title: "Detail", target: { kind: "page", index: 1 } }] }]);
    expect((await viewer.pageContent("d1", 0)).links).toHaveLength(0);
  });

  it("[F-FIG-14] helpers read page counts and sizes of every paged handle", () => {
    // The shared helpers keep the kind branching in one place; a design handle is a text-paged one
    const h = fakeDesign(3);
    expect(pageCountOf(h)).toBe(3);
    expect(pageSizeOf(h, 1)).toEqual({ w: 390, h: 844 });
    expect(isTextPaged(h)).toBe(true);
  });

  it("[F-FIG-17] keeps design recents when settings are saved and read back", async () => {
    // The persisted recents schema accepts the new kind
    const { viewer, store, app } = await setup();
    await viewer.openFiles([app]);
    const raw = store.get(SETTINGS_KEY);
    expect(raw).toBeDefined();
    expect(decodeSettings(raw!).recents[0]?.kind).toBe("design");
  });
});
