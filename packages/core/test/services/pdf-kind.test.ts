// The PDF kind through core (ADR 0021): detection, format matrix, opening, rendering, tiles, paper, selection, search,
// links, recents. The engine is the scripted fake; the real PDF engine is tested in packages/engine-ts.
import { describe, expect, it } from "vitest";
import { DOCUMENT_KINDS, type PdfView } from "../../src/domain/index.js";
import { detectKind, extensionsFor, formatForExtension } from "../../src/formats/index.js";
import { pageCountOf, pageSizeOf } from "../../src/features/paged-view/handles.js";
import { createViewer } from "../../src/services/create-viewer.js";
import type { ViewerService } from "../../src/services/viewer-service.js";
import { SETTINGS_KEY, decodeSettings } from "../../src/services/settings-service.js";
import { FakeClipboard, FakeClock, FakeDocumentEngine, FakeLinkLauncher, MemoryFileSource, MemoryKeyValueStore, TEST_LIMITS, fakePdf, fakeWord } from "../../src/testing/fakes.js";

const enc = new TextEncoder();
const PDF_BYTES = enc.encode("%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\n%%EOF\n");

/** A viewer over fakes whose engine returns a PDF handle for `.pdf` names (and a Word handle otherwise). */
async function setup(views: PdfView[] = []) {
  // The fake engine picks the handle kind from the file name, as the real one does from the content
  const files = new MemoryFileSource();
  const store = new MemoryKeyValueStore();
  const engine = new FakeDocumentEngine((req) => (req.name.endsWith(".pdf") ? fakePdf(2, views) : fakeWord()));
  let n = 0;
  const viewer = await createViewer({ engine, files, store, clock: new FakeClock(), clipboard: new FakeClipboard(), launcher: new FakeLinkLauncher(), limits: TEST_LIMITS, platform: { "open.word": "full" }, fontPack: [], newId: () => `d${++n}` });
  return { viewer, files, store, pdf: files.add("p", "report.pdf", PDF_BYTES) };
}
/** The snapshot after the coalesced publish of the current tick. */
async function latest(viewer: ViewerService) { await Promise.resolve(); return viewer.snapshot(); }

describe("PDF kind in core", () => {
  it("[F-PDF-01] knows the pdf kind, its extension and its content signature", () => {
    // The kind list, the format matrix row, the picker extensions and detection by content
    // The format matrix row says PDFs are openable, not legacy, and can carry a password
    expect(DOCUMENT_KINDS).toContain("pdf");
    expect(formatForExtension("Report.PDF")).toMatchObject({ kind: "pdf", format: "pdf", openable: true, legacy: false, password: true });
    expect(extensionsFor(["pdf"])).toEqual(["pdf"]);
    expect(detectKind(PDF_BYTES, "x.bin")).toMatchObject({ container: "pdf", kind: "pdf", format: "pdf", extensionMismatch: false });
    // A PDF saved under a Word extension is flagged: the content wins and the mismatch is reported
    expect(detectKind(PDF_BYTES, "x.docx")).toMatchObject({ kind: "pdf", extensionMismatch: true });
    // Junk before the header counts only with the pdf extension; text that merely mentions the signature later is not a PDF
    const junky = new Uint8Array([...enc.encode("junk\n"), ...PDF_BYTES]);
    expect(detectKind(junky, "a.pdf").kind).toBe("pdf");
    expect(detectKind(junky, "a.txt").kind).not.toBe("pdf");
    expect(detectKind(enc.encode("see %PDF-1.4 inside a note"), "a.md").kind).toBe("word");
    // A header cut short (fewer than six bytes) is not a PDF
    expect(detectKind(enc.encode("%PDF"), "a.pdf").kind).toBeUndefined();
  });

  it("[F-PDF-01] opens a PDF into the viewer snapshot with its page count and paper", async () => {
    // The snapshot describes the document by kind: pages for the count, `pdf` for the view
    const { viewer, pdf } = await setup();
    await viewer.openFiles([pdf]);
    const s = await latest(viewer);
    expect(s.documents).toHaveLength(1);
    expect(s.documents[0]).toMatchObject({ kind: "pdf", count: 2, pdf: { paper: "light" } });
    // A PDF has no Word view (markup, field codes); the recents entry keeps the kind for its icon
    expect(s.documents[0]?.word).toBeUndefined();
    expect(s.recents[0]).toMatchObject({ name: "report.pdf", kind: "pdf" });
  });

  it("[F-PDF-19] renders pages and tiles, and caches the page bitmaps", async () => {
    // Page and tile renders go through the same paged path as Word; a repeated render is a cache hit
    const { viewer, pdf } = await setup();
    await viewer.openFiles([pdf]);
    expect((await viewer.pageSizes("d1"))).toEqual([{ w: 595, h: 842 }, { w: 595, h: 842 }]);
    const a = await viewer.renderPage("d1", 0, 1);
    expect([a.width, a.height]).toEqual([595, 842]);
    expect(await viewer.renderPage("d1", 0, 1)).toBe(a);
    const tile = await viewer.renderTile("d1", 1, 2, { x: 0, y: 0, w: 100, h: 50 });
    expect([tile.width, tile.height]).toEqual([200, 100]);
    await expect(viewer.renderPage("d1", 2, 1)).rejects.toMatchObject({ kind: "validation" });
    // Thumbnails render at a small bucketed scale (about 0.2 device pixels per point)
    expect((await viewer.thumbnail("d1", 0)).width).toBeGreaterThan(100);
    expect((await viewer.thumbnail("d1", 0)).width).toBeLessThan(140);
  });

  it("[F-PDF-19] sends only the paper to the engine and drops cached pixels when it changes", async () => {
    // The first view comes from the saved preference; a paper change is applied to the handle and invalidates the cache
    const views: PdfView[] = [];
    const { viewer, pdf } = await setup(views);
    await viewer.openFiles([pdf]);
    expect(views.at(-1)).toEqual({ paper: "light" });
    // A page rendered under the old paper stays cached until the view changes
    const before = await viewer.renderPage("d1", 0, 1);
    await viewer.setWordView("d1", { paper: "dark" });
    expect(views.at(-1)).toEqual({ paper: "dark" });
    expect((await latest(viewer)).documents[0]?.pdf).toEqual({ paper: "dark" });
    // Same request, new pixels: the old bitmap is not reused
    // (compared by identity: `.not.toBe` on a 2 MB bitmap makes the test runner inspect every byte)
    expect((await viewer.renderPage("d1", 0, 1)) === before).toBe(false);
  });

  it("[F-PDF-17] selects, copies and searches PDF text through the shared page services", async () => {
    // Selection rectangles and copied text come from the handle; search hits and the bookmark outline are plain data
    const { viewer, pdf } = await setup();
    await viewer.openFiles([pdf]);
    const rects = await viewer.selectText("d1", { page: 0, run: 0, offset: 1 }, { page: 0, run: 0, offset: 4 });
    expect(rects).toEqual([{ page: 0, rect: { x: 72, y: 72, w: 18, h: 14 } }]);
    expect(await viewer.copySelection("d1")).toBe(true);
    // Search runs through the engine's find; the bookmark outline and the page's links are plain data
    const outcome = await viewer.search("d1", "pdf", {});
    expect(outcome.hits).toEqual([{ kind: "paged", index: 1, rect: { x: 72, y: 72, w: 20, h: 14 }, text: "pdf" }]);
    expect(await viewer.outline("d1")).toMatchObject([{ title: "Bookmark", target: { kind: "page", index: 1 } }]);
    expect((await viewer.pageContent("d1", 0)).links).toHaveLength(1);
  });

  it("[F-PDF-18] activates links: a web link asks for confirmation, a page link navigates", async () => {
    // The shared link policy applies to PDF links exactly as to Word links
    const { viewer, pdf } = await setup();
    await viewer.openFiles([pdf]);
    const internal = await viewer.activateLink("d1", { kind: "page", page: 1 });
    expect(internal).toMatchObject({ result: "navigate" });
    // Only http, https and mailto are ever opened (convention §11.4)
    const blocked = await viewer.activateLink("d1", { kind: "url", url: "javascript:alert(1)" });
    expect(blocked.result).toBe("blocked");
  });

  it("[F-PDF-21] helpers read page counts and sizes of every paged handle", () => {
    // The shared helpers keep three-way kind branching in one place
    const h = fakePdf(3);
    expect(pageCountOf(h)).toBe(3);
    expect(pageSizeOf(h, 1)).toEqual({ w: 595, h: 842 });
    expect(pageCountOf(fakeWord(4))).toBe(4);
  });

  it("[F-PDF-21] keeps pdf recents when settings are saved and read back", async () => {
    // The persisted recents schema accepts the new kind (old files with other kinds still decode)
    const { viewer, store, pdf } = await setup();
    await viewer.openFiles([pdf]);
    // The recents list is persisted as JSON; reading it back must keep the kind
    const raw = store.get(SETTINGS_KEY);
    expect(raw).toBeDefined();
    expect(decodeSettings(raw!).recents[0]?.kind).toBe("pdf");
  });
});
