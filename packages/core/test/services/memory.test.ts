// Memory budgets and giving memory back (performance round 3, N-9 and N-7): the host's bitmap cache follows the platform profile,
// and `releaseMemory` empties what can be rebuilt while open documents keep rendering the same pixels.
import { describe, expect, it } from "vitest";
import { strToU8, zipSync } from "fflate";
import { limitsFor, renderBudgetFor, type LimitsProfile } from "../../src/formats/limits.js";
import { createViewer } from "../../src/services/create-viewer.js";
import { FakeClipboard, FakeClock, FakeDocumentEngine, FakeLinkLauncher, MemoryFileSource, MemoryKeyValueStore, fakeSheet, fakeSlides, fakeWord } from "../../src/testing/fakes.js";

// Minimal packages so format detection routes each file to its kind
const docx = zipSync({ "word/document.xml": strToU8("<w:document/>") });
const xlsx = zipSync({ "xl/workbook.xml": strToU8("<workbook/>") });
const MIB = 1024 * 1024;

/** A viewer over fakes for a platform profile; `renders` and `windows` count what reached the engine. */
async function setup(profile: LimitsProfile | undefined, budget?: number) {
  // The counters are what the tests observe: engine renders and engine sheet reads
  const counts = { renders: 0, windows: 0 };
  // Word pages and sheet windows are counted where the engine would be asked for them
  const engine = new FakeDocumentEngine((req) => {
    if (req.name.endsWith(".xlsx")) { const h = fakeSheet(); return { ...h, window: (sheet, range) => { counts.windows++; return h.window(sheet, range); } }; }
    const h = fakeWord();
    return { ...h, render: async (r) => { counts.renders++; return h.render(r); } };
  });
  const files = new MemoryFileSource();
  let n = 0;
  // The profile (and budget) are passed only when the test gives them, so the defaults are what is under test
  const viewer = await createViewer({
    engine, files, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: new FakeClipboard(), launcher: new FakeLinkLauncher(),
    limits: limitsFor(profile ?? "desktop"), platform: { "open.word": "full" }, fontPack: [], newId: () => `d${++n}`,
    ...(profile ? { profile } : {}), ...(budget !== undefined ? { renderBudgetBytes: budget } : {}),
  });
  return { viewer, engine, counts, word: files.add("w", "a.docx", docx), sheet: files.add("s", "b.xlsx", xlsx) };
}

/** Renders page 0 at eight slightly different scales (eight cache keys) so the cache is pushed past its budget. */
async function fill(viewer: Awaited<ReturnType<typeof setup>>["viewer"], base: number): Promise<void> {
  // Each distinct scale is its own bitmap in the host cache
  for (let i = 0; i < 8; i++) await viewer.renderPage("d1", 0, base + i * 0.05);
}

describe("host bitmap cache budget", () => {
  it("[F-PERF-12] follows the platform profile: 64 MiB on desktop, 32 on web, 16 on mobile", () => {
    // Decision D-7: the UI keeps the pages on screen, so the host's copy only serves what the UI evicted
    expect([renderBudgetFor("desktop"), renderBudgetFor("web"), renderBudgetFor("mobile")]).toEqual([64 * MIB, 32 * MIB, 16 * MIB]);
  });

  it("[F-PERF-12] createViewer uses the profile's budget when the host passes none, and the host's own when it does", async () => {
    // Desktop pages at scale 3 are about 17 MB: eight of them are over every budget, so the cache must have evicted
    const desktop = await setup(undefined);
    await desktop.viewer.openFiles([desktop.word]);
    await fill(desktop.viewer, 3);
    expect(desktop.viewer.cacheStats().renderBytes).toBeGreaterThan(0);
    expect(desktop.viewer.cacheStats().renderBytes).toBeLessThanOrEqual(64 * MIB);
    // Mobile: pages at scale 2 are about 8 MB; the cache holds at most two of them
    const mobile = await setup("mobile");
    await mobile.viewer.openFiles([mobile.word]);
    await fill(mobile.viewer, 2);
    expect(mobile.viewer.cacheStats().renderBytes).toBeGreaterThan(0);
    expect(mobile.viewer.cacheStats().renderBytes).toBeLessThanOrEqual(16 * MIB);
    // An explicit budget wins over the profile's: a 1 MiB budget cannot hold a 17 MB page at all
    const tiny = await setup("desktop", 1 * MIB);
    await tiny.viewer.openFiles([tiny.word]);
    await tiny.viewer.renderPage("d1", 0, 3);
    expect(tiny.viewer.cacheStats().renderBytes).toBe(0);
  });
});

describe("releasing memory", () => {
  it("[F-PERF-14] releaseMemory empties the host's render cache and asks the engine, and open documents render the same bytes afterwards", async () => {
    const { viewer, engine, counts, word } = await setup(undefined);
    await viewer.openFiles([word]);
    // 1. Render a page and a thumbnail: both are cached (a second ask costs the engine nothing)
    const before = await viewer.renderPage("d1", 0, 0.5);
    await viewer.thumbnail("d1", 1);
    const rendersBefore = counts.renders;
    await viewer.renderPage("d1", 0, 0.5);
    expect(counts.renders).toBe(rendersBefore);
    expect(viewer.cacheStats().renderBytes).toBeGreaterThan(0);
    // 2. Release: nothing is cached, the engine was asked once, the document is still open
    await viewer.releaseMemory("background");
    expect(viewer.cacheStats().renderBytes).toBe(0);
    expect(engine.released).toBe(1);
    expect((await viewer.snapshot()).documents.map((d) => d.id)).toEqual(["d1"]);
    // 3. The page is drawn again, with the very same pixels
    const after = await viewer.renderPage("d1", 0, 0.5);
    expect(counts.renders).toBe(rendersBefore + 1);
    expect(after.rgba).toEqual(before.rgba);
  });

  it("[F-PERF-14] 'suspend' also forgets the cell bands of sheets, 'background' does not; the search index stays in both", async () => {
    const { viewer, counts, word, sheet } = await setup(undefined);
    await viewer.openFiles([word, sheet]);
    // 1. Index the documents, and remember the index revision
    await viewer.prepareSearch();
    for (let i = 0; i < 400 && (await viewer.snapshot()).searchIndex.pending > 0; i++) await new Promise((r) => setTimeout(r, 1));
    const index = (await viewer.snapshot()).searchIndex;
    // 2. A window is read once, then served from the bands
    const range = { firstRow: 0, firstCol: 0, lastRow: 3, lastCol: 2 };
    const first = await viewer.sheetWindow("d2", 0, range);
    const reads = counts.windows;
    await viewer.sheetWindow("d2", 0, range);
    expect(counts.windows).toBe(reads);
    // 3. 'background' keeps the bands: still no engine read
    await viewer.releaseMemory("background");
    await viewer.sheetWindow("d2", 0, range);
    expect(counts.windows).toBe(reads);
    // 4. 'suspend' drops them: the window is read again, with the same cells
    await viewer.releaseMemory("suspend");
    const again = await viewer.sheetWindow("d2", 0, range);
    expect(counts.windows).toBe(reads + 1);
    expect(again).toEqual(first);
    // 5. The search index was never touched
    expect((await viewer.snapshot()).searchIndex).toEqual(index);
  });
});

describe("warnings found after layout", () => {
  /** A Word handle that learns it cut the pages off only once a page size is asked for (layout happens then). */
  function lateTruncating() {
    // Before layout the handle has no warning; after the first `pageSize` it reports pages-truncated, like the real Word handle
    let laidOut = false;
    const base = fakeWord();
    return { ...base, pageSize: (i: number) => { laidOut = true; return base.pageSize(i); }, get warnings() { return laidOut ? [{ code: "pages-truncated" as const, count: 1 }] : []; } };
  }

  /** A viewer over fakes whose Word handles are `make()`; returns what the snapshots said. */
  async function open(make: () => ReturnType<typeof fakeWord> | ReturnType<typeof fakeSlides>) {
    // 1. Real services over fakes; every snapshot's late-warning count is recorded as it is published
    const files = new MemoryFileSource();
    const engine = new FakeDocumentEngine(() => make());
    let n = 0;
    const viewer = await createViewer({ engine, files, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: new FakeClipboard(), launcher: new FakeLinkLauncher(), limits: limitsFor("desktop"), platform: { "open.word": "full", "open.slides": "full" }, fontPack: [], newId: () => `d${++n}` });
    const seen: number[] = [];
    viewer.onChange((s) => { seen.push(s.documents[0]?.lateWarnings?.length ?? 0); });
    // 2. Open one document and let the first snapshot go out
    await viewer.openFiles([files.add("w", "a.docx", docx)]);
    await Promise.resolve();
    return { viewer, seen };
  }

  it("[F-VIEWER-16] a warning that layout adds reaches the snapshot as a late warning, once, after the sizes are asked for", async () => {
    const { viewer, seen } = await open(lateTruncating);
    // 1. Right after the open nothing is late: the dialog listed what there was, and the handle has not laid out
    const first = (await viewer.snapshot()).documents[0]!;
    expect(first.warnings).toEqual([]);
    expect(first.lateWarnings).toBeUndefined();
    // 2. Asking for the page sizes lays the document out: the snapshot now lists the warning, as late, and one snapshot was published for it
    const before = seen.length;
    await viewer.pageSizes("d1");
    await Promise.resolve();
    const second = (await viewer.snapshot()).documents[0]!;
    expect(second.warnings).toEqual([{ code: "pages-truncated", count: 1 }]);
    expect(second.lateWarnings).toEqual([{ code: "pages-truncated", count: 1 }]);
    expect(seen.length).toBe(before + 1);
    // 3. Asking again changes nothing and publishes nothing
    await viewer.pageSizes("d1");
    await Promise.resolve();
    expect(seen.length).toBe(before + 1);
    expect((await viewer.snapshot()).documents[0]?.lateWarnings).toHaveLength(1);
  });

  it("[F-VIEWER-16] a warning the open dialog already listed is not late, and a document with none stays quiet", async () => {
    // 1. The handle reports pages-truncated from the start: the dialog showed it, so nothing is late
    const early = await open(() => ({ ...fakeWord(), warnings: [{ code: "pages-truncated" as const, count: 1 }] }));
    await early.viewer.pageSizes("d1");
    const snap = (await early.viewer.snapshot()).documents[0]!;
    expect(snap.warnings).toEqual([{ code: "pages-truncated", count: 1 }]);
    expect(snap.lateWarnings).toBeUndefined();
    // 2. No warnings at all: sizes do not publish anything
    const quiet = await open(() => fakeWord());
    const before = quiet.seen.length;
    await quiet.viewer.pageSizes("d1");
    await Promise.resolve();
    expect(quiet.seen.length).toBe(before);
  });

  it("[F-VIEWER-16] decks have no late warnings: a deck that learns of its substituted fonts as it is drawn gets no notice", async () => {
    // 1. A deck whose handle starts without warnings and reports substituted fonts after its first slide is drawn (as the real one does)
    let drawn = false;
    const slides = await open(() => ({ ...fakeSlides(), get warnings() { return drawn ? [{ code: "fonts-substituted" as const, count: 2 }] : []; } }));
    await slides.viewer.pageSizes("d1");
    drawn = true;
    await Promise.resolve();
    // 2. The snapshot keeps the list the open dialog had, and carries nothing late; asking for the sizes again publishes nothing
    const before = slides.seen.length;
    await slides.viewer.pageSizes("d1");
    await Promise.resolve();
    const snap = (await slides.viewer.snapshot()).documents[0]!;
    expect(snap.warnings).toEqual([]);
    expect(snap.lateWarnings).toBeUndefined();
    expect(slides.seen.length).toBe(before);
  });

  it("[F-VIEWER-16] a sheet that cannot be read when it is first shown reaches the snapshot as a late warning, once per sheet", async () => {
    // 1. A workbook whose dialog listed one skipped sheet (a chart sheet) and whose handle skips one more each time a damaged sheet is shown
    let skipped = 1;
    const base = fakeSheet();
    const files = new MemoryFileSource();
    const sheets = [...base.sheets, { name: "Old", visibility: "visible" as const }];
    const engine = new FakeDocumentEngine(() => ({ ...base, sheets, geometry: (i: number) => { if (i > 0) skipped = 1 + i; return base.geometry(i); }, get warnings() { return [{ code: "sheet-skipped" as const, count: skipped }]; } }));
    let n = 0;
    const viewer = await createViewer({ engine, files, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: new FakeClipboard(), launcher: new FakeLinkLauncher(), limits: limitsFor("desktop"), platform: { "open.sheet": "full" }, fontPack: [], newId: () => `d${++n}` });
    const seen: number[] = [];
    viewer.onChange((s) => { seen.push(s.documents[0]?.lateWarnings?.[0]?.count ?? 0); });
    await viewer.openFiles([files.add("s", "b.xlsx", xlsx)]);
    await Promise.resolve();
    // 2. The first sheet reads fine: nothing is late and nothing extra is published
    const before = seen.length;
    await viewer.sheetGeometry("d1", 0);
    await Promise.resolve();
    expect(seen.length).toBe(before);
    expect((await viewer.snapshot()).documents[0]?.lateWarnings).toBeUndefined();
    // 3. The second sheet cannot be read: the live list counts it, the late warning names it, and one snapshot says so
    await viewer.sheetGeometry("d1", 1);
    await Promise.resolve();
    const doc = (await viewer.snapshot()).documents[0]!;
    expect(doc.warnings).toEqual([{ code: "sheet-skipped", count: 2 }]);
    expect(doc.lateWarnings).toEqual([{ code: "sheet-skipped", count: 1 }]);
    expect(seen.length).toBe(before + 1);
    // 4. Showing it again changes nothing; a third damaged sheet is news again
    await viewer.sheetGeometry("d1", 1);
    await Promise.resolve();
    expect(seen.length).toBe(before + 1);
    await viewer.sheetGeometry("d1", 2);
    await Promise.resolve();
    expect((await viewer.snapshot()).documents[0]?.lateWarnings).toEqual([{ code: "sheet-skipped", count: 2 }]);
    expect(seen.length).toBe(before + 2);
  });
});

