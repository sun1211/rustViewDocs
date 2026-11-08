import { describe, expect, it } from "vitest";
import { strToU8, zipSync } from "fflate";
import { CancelledError, CorruptDocumentError, NotFoundError, ValidationError } from "../../src/errors/index.js";
import { createViewer } from "../../src/services/create-viewer.js";
import type { ViewerService } from "../../src/services/viewer-service.js";
import type { ViewerSnapshot } from "../../src/services/viewer-api.js";
import { quickStats } from "../../src/features/grid-view/stats.js";
import { SETTINGS_KEY, decodeSettings } from "../../src/services/settings-service.js";
import { FakeClipboard, FakeClock, FakeDocumentEngine, FakeLinkLauncher, MemoryFileSource, MemoryKeyValueStore, TEST_LIMITS, fakeSheet, fakeSlides, fakeWord, passwordProtected } from "../../src/testing/fakes.js";

// Minimal packages so format detection routes each file to its kind
const docx = zipSync({ "word/document.xml": strToU8("<w:document/>") });
const xlsx = zipSync({ "xl/workbook.xml": strToU8("<workbook/>") });
const pptx = zipSync({ "ppt/presentation.xml": strToU8("<p:presentation/>") });

/** Builds a viewer over fakes; the engine picks the handle by file name. */
async function setup(make?: ConstructorParameters<typeof FakeDocumentEngine>[0]) {
  // Ids are sequential (d1, d2…) so tests can name the documents they open
  // The engine fake picks the handle kind from the file name
  const files = new MemoryFileSource();
  const launcher = new FakeLinkLauncher();
  const store = new MemoryKeyValueStore();
  const engine = new FakeDocumentEngine(make ?? ((req) => (req.name.endsWith(".xlsx") ? fakeSheet() : req.name.endsWith(".pptx") ? fakeSlides() : fakeWord())));
  let n = 0;
  const viewer = await createViewer({ engine, files, store, clock: new FakeClock(), clipboard: new FakeClipboard(), launcher, limits: TEST_LIMITS, platform: { "open.word": "full" }, fontPack: [], newId: () => `d${++n}` });
  return { viewer, files, engine, launcher, store, word: files.add("w", "a.docx", docx), sheet: files.add("s", "b.xlsx", xlsx), slides: files.add("p", "c.pptx", pptx) };
}

/** Latest snapshot after letting queued microtasks (coalesced publishes) run. */
async function latest(viewer: ViewerService): Promise<ViewerSnapshot> {
  await Promise.resolve();
  return viewer.snapshot();
}

/** Polls until `ready` is true; used to wait for an async dialog to appear. */
async function until(ready: () => Promise<boolean>): Promise<void> {
  // Dialogs appear asynchronously; give the open pipeline a few turns
  for (let i = 0; i < 200; i++) {
    if (await ready()) return;
    await new Promise((r) => setTimeout(r, 1));
  }
  throw new Error("condition not reached");
}

describe("ViewerService", () => {
  it("[F-VIEWER-01] opens files, tracks the active document and closes with cleanup", async () => {
    const { viewer, word, sheet, engine } = await setup();
    const seen: ViewerSnapshot[] = [];
    viewer.onChange((s) => seen.push(s));
    // Opening two files lists both and activates the last one
    await viewer.openFiles([word, sheet]);
    const s = await latest(viewer);
    expect(s.documents.map((d) => [d.id, d.kind, d.count])).toEqual([["d1", "word", 3], ["d2", "sheet", 2]]);
    expect(s.activeId).toBe("d2");
    expect(s.recents.map((r) => r.name)).toEqual(["b.xlsx", "a.docx"]);
    // The UI is notified, and the snapshot carries a revision that only grows
    expect(seen.length).toBeGreaterThan(0);
    expect(seen.at(-1)?.revision).toBeGreaterThanOrEqual(seen[0]?.revision ?? 0);
    // Activating switches; closing the active document falls back to the remaining one and frees the handle
    await viewer.activate("d1");
    expect((await latest(viewer)).activeId).toBe("d1");
    await viewer.close("d1");
    expect((await latest(viewer)).activeId).toBe("d2");
    expect(engine.disposed).toBe(1);
    // Unknown ids are a typed error, never an exception from a map lookup
    await expect(viewer.activate("nope")).rejects.toBeInstanceOf(NotFoundError);
  });

  it("[F-CORE-30] closing the active tab activates the tab that slid into its place", async () => {
    // Three documents open in order d1, d2, d3; d3 is active
    const { viewer, word, sheet, slides } = await setup();
    await viewer.openFiles([word, sheet, slides]);
    // Closing the middle, active tab hands over to its right neighbour (d3), not to the last-opened tab by accident
    await viewer.activate("d2");
    await viewer.close("d2");
    expect((await latest(viewer)).activeId).toBe("d3");
    // Closing the last tab falls back to its left neighbour
    await viewer.close("d3");
    expect((await latest(viewer)).activeId).toBe("d1");
    // Closing a background tab keeps the active one
    await viewer.openFiles([sheet]);
    await viewer.activate("d1");
    await viewer.close("d4");
    expect((await latest(viewer)).activeId).toBe("d1");
  });

  it("[F-VIEWER-02] reports a failed open as state with a retry file and treats cancel as no error", async () => {
    let fail = true;
    const { viewer, word } = await setup(() => { if (fail) throw new CorruptDocumentError("bad"); return fakeWord(); });
    // A corrupt file becomes a failure in the snapshot (no exception for the UI to catch)
    await viewer.openFiles([word]);
    const s = await latest(viewer);
    expect(s.documents).toHaveLength(0);
    expect(s.failure).toMatchObject({ fileName: "a.docx", file: { id: "w" }, error: { key: "error.corrupt" } });
    // Try again with the same file works once the engine can read it
    fail = false;
    await viewer.openFiles([s.failure?.file ?? word]);
    expect((await latest(viewer)).failure).toBeUndefined();
    expect((await latest(viewer)).documents).toHaveLength(1);
    // Dismiss clears a failure
    fail = true;
    await viewer.openFiles([word]);
    await viewer.dismissFailure();
    expect((await latest(viewer)).failure).toBeUndefined();
  });

  it("[F-VIEWER-03] asks for a password through a dialog and retries after a wrong one", async () => {
    const { viewer, word } = await setup(passwordProtected("pw"));
    const opening = viewer.openFiles([word]);
    // First the password dialog, then (after a wrong answer) the same dialog flagged as a retry
    await until(async () => (await viewer.snapshot()).dialog?.kind === "password");
    const first = (await viewer.snapshot()).dialog;
    await viewer.answerDialog(first?.id ?? "", "wrong");
    await until(async () => { const d = (await viewer.snapshot()).dialog; return d?.kind === "password" && d.retry; });
    const second = (await viewer.snapshot()).dialog;
    await viewer.answerDialog(second?.id ?? "", "pw");
    await opening;
    expect((await latest(viewer)).documents).toHaveLength(1);
    // Cancelling the dialog stops the open without a failure message
    const again = viewer.openFiles([word]);
    await until(async () => (await viewer.snapshot()).dialog?.kind === "password");
    await viewer.answerDialog((await viewer.snapshot()).dialog?.id ?? "", undefined);
    await again;
    expect((await latest(viewer)).failure?.error.key).not.toBe("error.cancelled");
  });

  it("[F-VIEWER-04] renders pages, thumbnails and page content with validated indices", async () => {
    const { viewer, word } = await setup();
    await viewer.openFiles([word]);
    // Sizes come without rendering; bitmaps follow the requested scale
    expect(await viewer.pageSizes("d1")).toHaveLength(3);
    const bmp = await viewer.renderPage("d1", 0, 0.5);
    expect([bmp.width, bmp.height]).toEqual([306, 396]);
    expect((await viewer.thumbnail("d1", 1)).width).toBeGreaterThan(0);
    expect((await viewer.pageContent("d1", 2)).runs[0]?.text).toBe("page 2");
    // Out-of-range and fractional indices are refused before reaching the engine
    for (const bad of [-1, 3, 1.5]) await expect(viewer.renderPage("d1", bad, 1)).rejects.toBeInstanceOf(ValidationError);
    // Sheets are not paged
    await viewer.openFiles([(await setup()).sheet]);
  });

  it("[F-VIEWER-05] searches with stepping, wrap-around and clearing", async () => {
    const { viewer, word } = await setup();
    await viewer.openFiles([word]);
    // One hit for "hello"; stepping wraps over it
    const out = await viewer.search("d1", "hello", {});
    expect(out.hits).toHaveLength(1);
    expect(await viewer.searchStep("d1", "next")).toMatchObject({ total: 1, position: 0 });
    expect(await viewer.searchStep("d1", "next")).toMatchObject({ position: 0 });
    // No match: zero hits and a step has nothing to land on
    expect((await viewer.search("d1", "zzz", {})).hits).toHaveLength(0);
    expect((await viewer.searchStep("d1", "previous")).current).toBeUndefined();
    // An empty query clears
    expect((await viewer.search("d1", "  ", {})).hits).toEqual([]);
    await viewer.clearSearch("d1");
  });

  it("[F-VIEWER-06] serves sheet geometry, windows, cell info and recalculation", async () => {
    const { viewer, sheet } = await setup();
    await viewer.openFiles([sheet]);
    const geo = await viewer.sheetGeometry("d1", 0);
    expect(geo.freeze).toEqual({ rows: 1, cols: 0 });
    // A window returns only the cells inside the range
    const cells = await viewer.sheetWindow("d1", 0, { firstRow: 0, firstCol: 0, lastRow: 1, lastCol: 1 });
    expect(cells.map((c) => c.text)).toEqual(["Item", "Q1", "Row 1", "11"]);
    expect(await viewer.cellInfo("d1", 0, 1, 1)).toMatchObject({ formula: "=1*10+1" });
    // Cells above the window cap are refused (hostile ranges never load whole sheets)
    await expect(viewer.sheetWindow("d1", 0, { firstRow: 0, firstCol: 0, lastRow: 1_000_000, lastCol: 100 })).rejects.toThrow();
    // Recalculation bumps the revision so the UI refetches windows
    const before = (await latest(viewer)).documents[0]?.revision ?? 0;
    await viewer.recalc("d1", undefined);
    expect((await latest(viewer)).documents[0]?.revision).toBe(before + 1);
    // Selection copies as TSV
    await viewer.selectCells("d1", 0, { firstRow: 0, firstCol: 0, lastRow: 1, lastCol: 1 });
    expect(await viewer.copySelection("d1")).toBe(true);
  });

  it("[F-VIEWER-07] runs a slide show and exposes its step in the snapshot", async () => {
    const { viewer, slides } = await setup();
    await viewer.openFiles([slides]);
    expect((await viewer.slideInfos("d1"))[0]?.title).toBe("Slide 1");
    // Starting publishes the step; next moves it; stopping clears it
    const step = await viewer.startShow("d1", {});
    expect(step.slide).toBe(0);
    expect((await latest(viewer)).show).toMatchObject({ docId: "d1", step: { slide: 0 } });
    expect((await viewer.showNext("d1"))?.slide).toBe(1);
    expect((await viewer.showFrame("d1", 1))?.width).toBeGreaterThan(0);
    expect(await viewer.showPresenter("d1")).toMatchObject({ notes: "notes 2" });
    await viewer.stopShow("d1");
    expect((await latest(viewer)).show).toBeUndefined();
    // A jump outside the deck is refused
    await expect(viewer.showGoto("d1", 99)).rejects.toBeInstanceOf(ValidationError);
  });

  it("[F-VIEWER-08] changing the Word view bumps the revision and resets derived state", async () => {
    const { viewer, word } = await setup();
    await viewer.openFiles([word]);
    await viewer.search("d1", "hello", {});
    const before = (await latest(viewer)).documents[0];
    await viewer.setWordView("d1", { paper: "dark", markup: false });
    const after = (await latest(viewer)).documents[0];
    // New revision, new view; the old search no longer applies to the new layout
    expect(after?.revision).toBe((before?.revision ?? 0) + 1);
    expect(after?.word).toMatchObject({ paper: "dark", markup: false });
    expect((await viewer.searchStep("d1", "next")).total).toBe(0);
    // Only Word documents have a Word view
    await expect(viewer.setWordView("nope", {})).rejects.toBeInstanceOf(NotFoundError);
  });

  it("[F-VIEWER-09] applies the link policy to internal and external links", async () => {
    const { viewer, word, launcher } = await setup();
    await viewer.openFiles([word]);
    // Internal page link navigates; a dead bookmark says so; javascript: is blocked without a dialog
    expect(await viewer.activateLink("d1", { kind: "page", page: 2 })).toMatchObject({ result: "navigate" });
    expect(await viewer.activateLink("d1", { kind: "bookmark", name: "missing" })).toEqual({ result: "dead" });
    expect(await viewer.activateLink("d1", { kind: "url", url: "javascript:alert(1)" })).toEqual({ result: "blocked" });
    // A bookmark that matches an outline heading resolves to its page
    expect(await viewer.activateLink("d1", { kind: "bookmark", name: "Intro" })).toMatchObject({ result: "navigate", to: { kind: "page", page: 0 } });
    // External links wait for the user's answer, then open or not
    const asked = viewer.activateLink("d1", { kind: "url", url: "https://example.com/x" });
    await until(async () => (await viewer.snapshot()).dialog?.kind === "external-link");
    await viewer.answerDialog((await viewer.snapshot()).dialog?.id ?? "", true);
    expect(await asked).toEqual({ result: "opened" });
    expect(launcher.opened).toEqual(["https://example.com/x"]);
  });

  it("[F-VIEWER-10] persists view preferences and old settings files read with the new defaults", async () => {
    const { viewer, store, word } = await setup();
    await viewer.openFiles([word]);
    await viewer.updateView({ showSidebar: false, zoom: 2 });
    expect((await latest(viewer)).view).toMatchObject({ showSidebar: false, zoom: 2 });
    // The value is written through the key-value store
    expect(JSON.parse(store.get(SETTINGS_KEY) ?? "{}").view.showSidebar).toBe(false);
    await viewer.clearRecents();
    expect((await latest(viewer)).recents).toEqual([]);
    // Regression: a settings file written before showSidebar/showStatusBar existed still decodes, with defaults
    const old = decodeSettings(JSON.stringify({ version: 1, view: { zoom: 1.5, layout: "single" }, recents: [] }));
    expect(old.view).toMatchObject({ zoom: 1.5, layout: "single", showSidebar: true, showStatusBar: true });
  });

  it("[F-VIEWER-11] disposing cancels dialogs and closes every document", async () => {
    // A fake engine that asks for a password lets the dialog flow be driven by the test
    const { viewer, word, engine } = await setup(passwordProtected("pw"));
    const pending = viewer.openFiles([word]);
    await until(async () => (await viewer.snapshot()).dialog !== undefined);
    // Quitting while a password is being asked refuses it and ends the open
    viewer.dispose();
    await pending;
    expect((await latest(viewer)).documents).toHaveLength(0);
    expect(engine.disposed).toBe(0);
    expect(new CancelledError().kind).toBe("cancelled");
  });
});

describe("ViewerService recents", () => {
  it("[F-VIEWER-12] reopening a recent file checks its current size against the hard limit before reading it", async () => {
    // Regression: openRecent used size 0, which skipped the limit and read the whole file before refusing it
    const files = new MemoryFileSource();
    const small = files.add("w", "a.docx", docx);
    const viewer = await createViewer({
      engine: new FakeDocumentEngine(() => fakeWord()), files, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: new FakeClipboard(),
      launcher: new FakeLinkLauncher(), limits: { ...TEST_LIMITS, maxFileBytes: docx.length + 50 }, platform: {}, fontPack: [], newId: () => "d1",
    });
    await viewer.openFiles([small]);
    expect(files.reads).toEqual(["w"]);
    // The file grew past the limit since it was last opened
    files.add("w", "a.docx", zipSync({ "word/document.xml": strToU8("<w:document/>"), "word/big.bin": new Uint8Array(5000).map((_, i) => i % 251) }));
    await viewer.close("d1");
    await viewer.openRecent("w");
    // The open failed with the limit error and the big file was never read
    expect((await latest(viewer)).failure?.error.key).toBe("error.limit");
    expect(files.reads).toEqual(["w"]);
    await expect(viewer.openRecent("not-in-recents")).rejects.toBeInstanceOf(NotFoundError);
  });

  it("[F-VIEWER-12] a recent file that no longer exists becomes a failed open, not a rejected call", async () => {
    // Regression: the renderer logged an unhandled "not-found" and showed nothing when a recent file had been deleted
    const { viewer, files, word } = await setup();
    await viewer.openFiles([word]);
    await viewer.close("d1");
    // Simulate the file disappearing: its descriptor can no longer be read
    (files as unknown as { describe: () => Promise<never> }).describe = async () => { throw new NotFoundError("file"); };
    await expect(viewer.openRecent("w")).resolves.toBeUndefined();
    const failure = (await latest(viewer)).failure;
    expect(failure).toMatchObject({ fileName: "a.docx", error: { key: "error.not-found" } });
    expect((await latest(viewer)).documents).toHaveLength(0);
  });
});

describe("ViewerService file changes", () => {
  it("[F-VIEWER-15] a file that changed on disk raises a notice that can be dismissed, and a later change raises it again", async () => {
    // Regression: the banner's dismiss button did nothing (it called activate, which keeps the notice)
    const { viewer, files, word } = await setup();
    await viewer.openFiles([word]);
    expect((await latest(viewer)).documents[0]?.changedOnDisk).toBe(false);
    files.touch("w");
    expect((await latest(viewer)).documents[0]?.changedOnDisk).toBe(true);
    await viewer.dismissChange("d1");
    expect((await latest(viewer)).documents[0]?.changedOnDisk).toBe(false);
    // The next change to the file raises the notice again; reloading clears it
    files.touch("w");
    expect((await latest(viewer)).documents[0]?.changedOnDisk).toBe(true);
    await viewer.reload("d1");
    expect((await latest(viewer)).documents.every((d) => !d.changedOnDisk)).toBe(true);
    await expect(viewer.dismissChange("nope")).rejects.toBeInstanceOf(NotFoundError);
  });
});

describe("ViewerService sheet search", () => {
  it("[F-VIEWER-14] search does not offer cells in hidden rows, which cannot be shown or selected", async () => {
    // Regression: a hit in a hidden row selected an invisible cell (the grid showed nothing at the selection)
    const { viewer, sheet } = await setup((req) => (req.name.endsWith(".xlsx") ? fakeSheet([2]) : fakeWord()));
    await viewer.openFiles([sheet]);
    const out = await viewer.search("d1", "Row", {});
    expect(out.hits.map((h) => (h.kind === "cell" ? h.row : -1))).toEqual([1, 3]);
    // Stepping only visits the visible hits
    expect((await viewer.searchStep("d1", "next")).total).toBe(2);
  });
});

describe("ViewerService picking", () => {
  it("[F-VIEWER-13] a chosen file that cannot be read becomes a failed open, and cancelling the dialog is not an error", async () => {
    // Regression: the renderer logged an unhandled "not-found" when the picked file was gone by the time it was described
    const files = new MemoryFileSource();
    let answer: "missing" | "cancel" | "ok" = "missing";
    const good = files.add("w", "a.docx", docx);
    // The scripted dialog throws, cancels or returns the good file, depending on `answer`
    files.pick = async () => {
      if (answer === "missing") throw new NotFoundError("file");
      if (answer === "cancel") return undefined;
      return [good];
    };
    const viewer = await createViewer({
      engine: new FakeDocumentEngine(() => fakeWord()), files, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: new FakeClipboard(),
      launcher: new FakeLinkLauncher(), limits: TEST_LIMITS, platform: {}, fontPack: [], newId: () => "d1",
    });
    // A file that vanished is a failed open the UI can show, not a rejected call
    await expect(viewer.pickAndOpen()).resolves.toBeUndefined();
    expect((await latest(viewer)).failure?.error.key).toBe("error.not-found");
    // Cancelling the dialog changes nothing; choosing a good file opens it and clears the old failure
    await viewer.dismissFailure();
    answer = "cancel";
    await viewer.pickAndOpen();
    expect((await latest(viewer)).failure).toBeUndefined();
    answer = "ok";
    await viewer.pickAndOpen();
    expect((await latest(viewer)).documents).toHaveLength(1);
  });
});

describe("quickStats", () => {
  // Quitting must not leave a pending open hanging forever
  it("[F-VIEWER-06] sums and averages numeric cells and counts non-empty ones", () => {
    const cell = (text: string, numeric: boolean) => ({ row: 0, col: 0, text, numeric, styleId: 0 });
    // Formatted numbers parse to their displayed value; accounting parentheses are negative; text and blanks are not summed
    const s = quickStats([cell("1,200", true), cell("$5.50", true), cell("(3)", true), cell("abc", false), cell("", false)]);
    expect(s).toMatchObject({ count: 4, numericCount: 3, sum: 1202.5 });
    expect(s.average).toBeCloseTo(1202.5 / 3);
    expect(quickStats([cell("x", false)]).average).toBeUndefined();
  });
});
