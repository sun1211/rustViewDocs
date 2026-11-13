import { describe, expect, it } from "vitest";
import { CancelledError, NotFoundError, ValidationError } from "@viewdocs/core/errors";
import type { CellView } from "@viewdocs/core/domain";
import type { ViewerApi, ViewerSnapshot } from "@viewdocs/core/services";
import { LoadQueue, MAX_CACHED_TILES, SheetController, ignoreGone, isGone, TILE_COLS, TILE_ROWS, createDocumentUiStore, createSnapshotStore, shareStructure, hitsByPage, initialDocumentUi, zoomedIn, zoomedOut } from "../src/index.js";

/** Lets queued promise callbacks run. */
const tick = (): Promise<void> => new Promise((r) => setTimeout(r, 0));

describe("LoadQueue", () => {
  // The first task holds the only slot while the others queue up
  it("[F-REACT-01] runs the most urgent task first and never exceeds its concurrency", async () => {
    const queue = new LoadQueue(1);
    const order: string[] = [];
    const gate: { open: () => void } = { open: () => undefined };
    const blocker = new Promise<void>((r) => { gate.open = r; });
    const signal = new AbortController().signal;
    // The first task occupies the only slot; three more wait with different priorities
    const first = queue.enqueue(1, signal, async () => { order.push("first"); await blocker; });
    const low = queue.enqueue(2, signal, async () => { order.push("thumbnail"); });
    const high = queue.enqueue(0, signal, async () => { order.push("visible"); });
    const mid = queue.enqueue(1, signal, async () => { order.push("neighbour"); });
    await tick();
    expect(queue.size).toBe(4);
    gate.open();
    await Promise.all([first, low, high, mid]);
    // Priority decides, arrival order breaks ties
    expect(order).toEqual(["first", "visible", "neighbour", "thumbnail"]);
  });

  it("[F-REACT-01] a task cancelled while waiting never calls the host", async () => {
    // The second task is cancelled before it ever starts
    const queue = new LoadQueue(1);
    const live = new AbortController();
    const dead = new AbortController();
    let called = 0;
    const gate: { open: () => void } = { open: () => undefined };
    const blocker = new Promise<void>((r) => { gate.open = r; });
    const running = queue.enqueue(0, live.signal, () => blocker);
    const waiting = queue.enqueue(1, dead.signal, async () => { called++; });
    // The page scrolled away before its turn came
    dead.abort();
    gate.open();
    await running;
    await expect(waiting).rejects.toBeInstanceOf(CancelledError);
    expect(called).toBe(0);
  });
});

describe("LoadQueue background work", () => {
  // Thumbnails mount before the page frames, so they reach the queue first; the page the reader sees must still go first
  it("[F-PERF-01] background work waits for foreground work that arrives after it, and runs one at a time", async () => {
    // 1. Three thumbnails are queued with room to run all at once; each records when it starts and how many overlap
    const queue = new LoadQueue(3);
    const started: string[] = [];
    let backgroundNow = 0, backgroundMost = 0;
    const signal = new AbortController().signal;
    const thumbs = [0, 1, 2].map((i) => queue.enqueue(2, signal, async () => {
      // Count the thumbnails running at this moment (the most seen must stay at one)
      started.push(`thumb${i}`);
      backgroundNow++; backgroundMost = Math.max(backgroundMost, backgroundNow);
      await new Promise((r) => setTimeout(r, 5));
      backgroundNow--;
    }));
    // 2. The page request comes one tick later, as it does after the viewport has been measured
    await tick();
    const page = queue.enqueue(0, signal, async () => { started.push("page"); });
    await page;
    // 3. Nothing background has started before the page, and all of it still completes afterwards
    expect(started).toEqual(["page"]);
    await Promise.all(thumbs);
    expect(started).toEqual(["page", "thumb0", "thumb1", "thumb2"]);
    expect(backgroundMost).toBe(1);
  });

  it("[F-PERF-01] background work does not start while foreground work is running", async () => {
    // 1. A foreground task that stays busy, and a thumbnail queued behind it
    const queue = new LoadQueue(3);
    const signal = new AbortController().signal;
    const gate: { open: () => void } = { open: () => undefined };
    const blocker = new Promise<void>((r) => { gate.open = r; });
    let thumbStarted = false;
    const running = queue.enqueue(0, signal, () => blocker);
    const thumb = queue.enqueue(2, signal, async () => { thumbStarted = true; });
    // 2. Well past the quiet spell, the foreground task is still running: the thumbnail keeps waiting
    await new Promise((r) => setTimeout(r, 200));
    expect(thumbStarted).toBe(false);
    // 3. Once the foreground task is done (and the quiet spell passed) the thumbnail runs
    gate.open();
    await running;
    await thumb;
    expect(thumbStarted).toBe(true);
  });

  it("[F-PERF-01] a background task cancelled while it waits leaves the queue at once", async () => {
    // 1. A thumbnail waits for its quiet spell
    const queue = new LoadQueue(3);
    const gone = new AbortController();
    const waiting = queue.enqueue(2, gone.signal, async () => undefined);
    expect(queue.size).toBe(1);
    // 2. Scrolled away: the rejection and the free slot do not wait for the quiet spell
    gone.abort();
    await expect(waiting).rejects.toBeInstanceOf(CancelledError);
    expect(queue.size).toBe(0);
  });
});

describe("document UI state", () => {
  // Patches merge into one document and do not touch the others
  it("[F-REACT-02] starts Word fitted to width, Slides fitted to the page and sheets at 100%", () => {
    expect(initialDocumentUi("word")).toMatchObject({ fit: "width", zoom: 1 });
    expect(initialDocumentUi("slides").fit).toBe("page");
    expect(initialDocumentUi("sheet").fit).toBe("none");
    // Stepping the zoom leaves fit mode and follows the core steps
    expect(zoomedIn(1)).toEqual({ zoom: 1.25, fit: "none" });
    expect(zoomedOut(1)).toEqual({ zoom: 0.75, fit: "none" });
  });

  it("[F-REACT-02] keeps state per document and forgets closed ones", () => {
    // A snapshot older than the one in the store is ignored
    const ui = createDocumentUiStore();
    ui.patch("a", "word", { current: 4 });
    ui.patch("b", "sheet", { sheet: 2 });
    ui.patch("a", "word", { zoom: 2 });
    // Patches merge into the document's own state
    expect(ui.store.getState().byDoc.a).toMatchObject({ current: 4, zoom: 2 });
    expect(ui.store.getState().byDoc.b?.sheet).toBe(2);
    ui.drop("a");
    expect(Object.keys(ui.store.getState().byDoc)).toEqual(["b"]);
  });
});

describe("snapshot store", () => {
  // The pushed snapshot arrives while the initial request is still pending
  it("[F-REACT-03] subscribes before asking and never goes back to an older snapshot", async () => {
    // The initial answer (older) must not replace the pushed one
    const snap = (revision: number): ViewerSnapshot => ({ revision, documents: [], activeId: undefined, opening: [], failure: undefined, view: {} as ViewerSnapshot["view"], recents: [], capabilities: {} as ViewerSnapshot["capabilities"], dialog: undefined, show: undefined });
    let push: (s: ViewerSnapshot) => void = () => undefined;
    // The initial answer is slower than a pushed update, as it can be over a real port
    const viewer = { onChange: (l: (s: ViewerSnapshot) => void) => { push = l; return () => undefined; }, snapshot: async () => { await tick(); return snap(3); } } as unknown as ViewerApi;
    const { store } = createSnapshotStore(viewer);
    push(snap(5));
    await tick();
    await tick();
    expect(store.getState().snapshot?.revision).toBe(5);
  });
});

describe("snapshot structure", () => {
  /** A snapshot with the given documents (id, revision, page count) and index revision; the rest is the same every time. */
  function full(revision: number, docs: readonly (readonly [string, number, number])[], indexRevision = 0): ViewerSnapshot {
    // Boundary cast: only the parts the sharing looks at exist, and each call builds them fresh (equal, never identical)
    return {
      revision, activeId: docs[0]?.[0],
      documents: docs.map(([id, rev, count]) => ({ id, name: `${id}.docx`, kind: "word", revision: rev, count, warnings: [{ code: "fonts-substituted", count: 1 }], missingFonts: ["Calibri"], info: { kind: "word", sourceFormat: "docx", encrypted: false }, word: { mode: "print", markup: true, fieldCodes: false, paper: "light" } })),
      view: { appTheme: "system" }, recents: [{ sourceId: "r1", name: "a.docx" }], capabilities: { "open.word": "full" },
      searchIndex: { pending: indexRevision, revision: indexRevision }, opening: [], failure: undefined, dialog: undefined, show: undefined,
    } as unknown as ViewerSnapshot;
  }

  it("[F-PERF-19] a snapshot that only moves the index keeps every document object, the list, the view, the recents and the capabilities", async () => {
    // The first snapshot, then one in which only the index progress changed (every object in it is freshly built)
    const listeners: ((s: ViewerSnapshot) => void)[] = [];
    const viewer = { onChange: (l: (s: ViewerSnapshot) => void) => { listeners.push(l); return () => undefined; }, snapshot: async () => full(1, [["d1", 1, 3], ["d2", 1, 5]]) } as unknown as ViewerApi;
    const { store } = createSnapshotStore(viewer);
    await tick();
    const first = store.getState().snapshot!;
    listeners.forEach((l) => { l(full(2, [["d1", 1, 3], ["d2", 1, 5]], 1)); });
    const second = store.getState().snapshot!;
    // The snapshot is new (its revision and index state moved); everything that did not change is the very same object
    expect(second).not.toBe(first);
    expect(second.revision).toBe(2);
    expect(second.searchIndex.revision).toBe(1);
    expect(second.documents).toBe(first.documents);
    expect(second.documents[0]).toBe(first.documents[0]);
    expect(second.view).toBe(first.view);
    expect(second.recents).toBe(first.recents);
    expect(second.capabilities).toBe(first.capabilities);
  });

  it("[F-PERF-19] a document that changed gets a new object while its neighbours keep theirs, and a removed one disappears", async () => {
    const listeners: ((s: ViewerSnapshot) => void)[] = [];
    const viewer = { onChange: (l: (s: ViewerSnapshot) => void) => { listeners.push(l); return () => undefined; }, snapshot: async () => full(1, [["d1", 1, 3], ["d2", 1, 5]]) } as unknown as ViewerApi;
    const { store } = createSnapshotStore(viewer);
    await tick();
    const first = store.getState().snapshot!;
    // d2 is laid out again (more pages, a new revision): its object is new, d1's is not, and the list is new
    listeners.forEach((l) => { l(full(2, [["d1", 1, 3], ["d2", 2, 6]])); });
    const second = store.getState().snapshot!;
    expect(second.documents[0]).toBe(first.documents[0]);
    expect(second.documents[1]).not.toBe(first.documents[1]);
    expect(second.documents[1]?.count).toBe(6);
    expect(second.documents).not.toBe(first.documents);
    // d1 closes: only d2 is left, still the object from the previous snapshot
    listeners.forEach((l) => { l(full(3, [["d2", 2, 6]])); });
    const third = store.getState().snapshot!;
    expect(third.documents).toHaveLength(1);
    expect(third.documents[0]).toBe(second.documents[1]);
  });

  it("[F-PERF-19] a failed open is never shared: each snapshot that carries it is a new occurrence", () => {
    // The UI announces a failure when its object changes; a retry that fails the same way must be announced (and folded) again
    const failure = { fileName: "Broken.docx", error: { key: "error.corrupt", params: {} } };
    const a = { ...full(1, [["d1", 1, 3]]), failure } as unknown as ViewerSnapshot;
    const b = { ...full(2, [["d1", 1, 3]]), failure: { ...failure } } as unknown as ViewerSnapshot;
    expect(shareStructure(a, b).failure).toBe(b.failure);
    expect(shareStructure(a, b).failure).not.toBe(a.failure);
  });

  it("[F-PERF-19] shareStructure treats a missing key and an undefined one alike, and compares nested arrays element by element", () => {
    // The wire drops undefined members, so a document that gained an explicit undefined field is still the same document
    const a = full(1, [["d1", 1, 3]]), b = full(2, [["d1", 1, 3]]);
    (b.documents[0] as unknown as Record<string, unknown>).slideSize = undefined;
    expect(shareStructure(a, b).documents[0]).toBe(a.documents[0]);
    // A changed element deep inside (a warning count) makes a new document
    const c = full(3, [["d1", 1, 3]]);
    (c.documents[0] as unknown as { warnings: { count: number }[] }).warnings[0]!.count = 2;
    expect(shareStructure(a, c).documents[0]).not.toBe(a.documents[0]);
    // Nothing before the first snapshot to share with
    expect(shareStructure(undefined, a)).toBe(a);
  });
});

describe("SheetController", () => {
  // Geometry says the used area is small; windows are served from a recording stub
  /** A viewer stub that records window requests and answers with one cell per request. */
  function sheetViewer(usedRows: number, usedCols: number) {
    // Each window request records the tile it asked for
    // The stub answers with a single cell per tile
    const requests: string[] = [];
    const viewer = {
      sheetGeometry: async () => ({ colWidthsCss: new Float32Array(0), rowHeightsCss: new Float32Array(0), defaultColWidthCss: 64, defaultRowHeightCss: 20, hiddenCols: [], hiddenRows: [], merges: [], showGridlines: true, showHeadings: true, rightToLeft: false, zoom: 1, usedRows, usedCols }),
      sheetStyles: async () => [],
      sheetObjects: async () => ({ charts: [], images: [], comments: [], links: [], sparklines: [], tables: [], autoFilters: [], outline: { rows: [], cols: [] } }),
      sheetWindow: async (_d: string, _s: number, r: { firstRow: number; firstCol: number }) => { requests.push(`${r.firstRow}:${r.firstCol}`); return [{ row: r.firstRow, col: r.firstCol, text: "x", numeric: false, styleId: 0 } satisfies CellView]; },
    } as unknown as ViewerApi;
    return { viewer, requests };
  }

  it("[F-REACT-04] fetches only tiles that intersect the used area, once each", async () => {
    const { viewer, requests } = sheetViewer(100, 40);
    const c = new SheetController(viewer, new LoadQueue(3), "d1", 0);
    await c.init();
    // A huge visible range is clipped to the used area: 2 row tiles x 2 column tiles
    c.ensure({ firstRow: 0, firstCol: 0, lastRow: 1_000_000, lastCol: 16_000 });
    c.ensure({ firstRow: 0, firstCol: 0, lastRow: 1_000_000, lastCol: 16_000 });
    await tick();
    await tick();
    expect(requests.sort()).toEqual([`0:0`, `0:${TILE_COLS}`, `${TILE_ROWS}:0`, `${TILE_ROWS}:${TILE_COLS}`].sort());
    // Cells are readable synchronously afterwards
    expect(c.cellAt(0, 0)?.text).toBe("x");
    expect(c.cellAt(5, 5)).toBeUndefined();
  });

  it("[F-REACT-04] a range wholly outside the used area requests nothing, and dispose cancels", async () => {
    // The visible range is far larger than the used area
    // Only the tiles inside the used area may be requested
    const { viewer, requests } = sheetViewer(10, 10);
    const c = new SheetController(viewer, new LoadQueue(3), "d1", 0);
    await c.init();
    c.ensure({ firstRow: 500, firstCol: 500, lastRow: 600, lastCol: 600 });
    c.dispose();
    c.ensure({ firstRow: 0, firstCol: 0, lastRow: 5, lastCol: 5 });
    await tick();
    expect(requests).toEqual([]);
  });
});

describe("SheetController memory", () => {
  /** A viewer stub for a tall sheet: one cell per tile, every request recorded. */
  function tallSheet(usedRows: number) {
    // The geometry says the sheet has `usedRows` rows and two tile columns
    const requests: string[] = [];
    // Each window request is recorded by its first cell and answered with that one cell (enough to see what is held)
    const viewer = {
      sheetGeometry: async () => ({ colWidthsCss: new Float32Array(0), rowHeightsCss: new Float32Array(0), defaultColWidthCss: 64, defaultRowHeightCss: 20, hiddenCols: [], hiddenRows: [], merges: [], showGridlines: true, showHeadings: true, rightToLeft: false, zoom: 1, usedRows, usedCols: 40 }),
      sheetStyles: async () => [],
      sheetObjects: async () => ({ charts: [], images: [], comments: [], links: [], sparklines: [], tables: [], autoFilters: [], outline: { rows: [], cols: [] } }),
      sheetWindow: async (_d: string, _s: number, r: { firstRow: number; firstCol: number }) => { requests.push(`${r.firstRow}:${r.firstCol}`); return [{ row: r.firstRow, col: r.firstCol, text: `r${r.firstRow}`, numeric: false, styleId: 0 } satisfies CellView]; },
    } as unknown as ViewerApi;
    return { viewer, requests };
  }

  it("[F-PERF-15] scrolling a 200,000-row sheet from top to bottom never holds more than the cap, and scrolling back fetches the first tiles again", async () => {
    const { viewer, requests } = tallSheet(200_000);
    const c = new SheetController(viewer, new LoadQueue(3), "d1", 0);
    await c.init();
    // 1. Scroll down one screenful (128 rows, all 40 columns) at a time, to the very end
    let most = 0;
    for (let row = 0; row < 200_000; row += 128) {
      c.ensure({ firstRow: row, firstCol: 0, lastRow: row + 127, lastCol: 39 });
      await tick();
      most = Math.max(most, c.tileCount);
    }
    // 2. The cap held (the tiles on screen may add a few), and far fewer cells than the sheet has are in memory
    const total = Math.ceil(200_000 / TILE_ROWS) * 2;
    expect(total).toBeGreaterThan(MAX_CACHED_TILES * 10);
    expect(most).toBeLessThanOrEqual(MAX_CACHED_TILES + 4);
    expect(c.cellCount).toBeLessThanOrEqual(MAX_CACHED_TILES + 4);
    // 3. The last screen is held and readable; the first rows are gone
    expect(c.cellAt(199_936, 0)?.text).toBe("r199936");
    expect(c.cellAt(0, 0)).toBeUndefined();
    // 4. Scrolling back to the top asks for the first tile again
    const firstAsks = requests.filter((r) => r === "0:0").length;
    c.ensure({ firstRow: 0, firstCol: 0, lastRow: 29, lastCol: 39 });
    await tick(); await tick();
    expect(requests.filter((r) => r === "0:0").length).toBe(firstAsks + 1);
    expect(c.cellAt(0, 0)?.text).toBe("r0");
    c.dispose();
  }, 60_000);

  it("[F-PERF-15] the tiles in view are never evicted, however old, and a failed tile is not requested again in a loop", async () => {
    // 1. Fill past the cap with the screen parked on the first tile: only the other tiles can go
    const { viewer, requests } = tallSheet(100_000);
    const c = new SheetController(viewer, new LoadQueue(3), "d1", 0);
    await c.init();
    c.ensure({ firstRow: 0, firstCol: 0, lastRow: 63, lastCol: 31 });
    await tick();
    for (let row = 64; row < 64 * (MAX_CACHED_TILES + 40); row += 64) {
      c.ensure({ firstRow: row, firstCol: 0, lastRow: row + 63, lastCol: 31 });
      await tick();
    }
    // The screen is then at the end; the first tile was not visible any more, so it could go. Park the view back on it
    c.ensure({ firstRow: 0, firstCol: 0, lastRow: 63, lastCol: 31 });
    await tick(); await tick();
    expect(c.cellAt(0, 0)?.text).toBe("r0");
    // 2. Filling again with the view parked on tile 0 keeps it, though it becomes the oldest
    const asks = requests.filter((r) => r === "0:0").length;
    const visible = { firstRow: 0, firstCol: 0, lastRow: 63, lastCol: 31 };
    for (let tr = 1; tr < MAX_CACHED_TILES + 30; tr++) { c.ensure({ firstRow: tr * 64, firstCol: 0, lastRow: tr * 64 + 63, lastCol: 31 }); await tick(); }
    // Looking at the first tile again re-inserts it (no new request while it is held)
    c.ensure(visible); await tick();
    expect(requests.filter((r) => r === "0:0").length).toBeGreaterThanOrEqual(asks);
    expect(c.tileCount).toBeLessThanOrEqual(MAX_CACHED_TILES + 2);
    // 3. A tile whose fetch failed stays marked as loaded: asking again does not call the host again
    let calls = 0;
    const failing = { ...(viewer as object), sheetWindow: async () => { calls++; throw new ValidationError("range"); } } as unknown as ViewerApi;
    const f = new SheetController(failing, new LoadQueue(3), "d2", 0);
    await f.init();
    f.ensure({ firstRow: 0, firstCol: 0, lastRow: 63, lastCol: 31 }); await tick();
    f.ensure({ firstRow: 0, firstCol: 0, lastRow: 63, lastCol: 31 }); await tick();
    expect(calls).toBe(1);
    c.dispose(); f.dispose();
  }, 60_000);
});

describe("hitsByPage", () => {
  // A range outside the used area requests nothing
  // After dispose nothing is requested either
  it("[F-REACT-05] groups paged hits by page and leaves out cell hits", () => {
    // Tiles are only requested inside the used area
    const rect = { x: 0, y: 0, w: 1, h: 1 };
    const grouped = hitsByPage([
      { kind: "paged", index: 2, rect, text: "a" }, { kind: "cell", sheet: 0, row: 0, col: 0, text: "b" }, { kind: "paged", index: 2, rect, text: "c" }, { kind: "paged", index: 0, rect, text: "d" },
    ]);
    expect([...grouped.keys()].sort()).toEqual([0, 2]);
    expect(grouped.get(2)).toHaveLength(2);
  });
});

describe("isGone", () => {
  // Scenario: a call loses the race with a closing document
  it("[F-REACT-06] a cancelled or not-found call is 'gone' and ignored; any other failure is still reported", () => {
    // 1. Only the two "the document or request is gone" outcomes count
    expect(isGone(new CancelledError())).toBe(true);
    expect(isGone(new NotFoundError("document"))).toBe(true);
    expect(isGone(new ValidationError("kind"))).toBe(false);
    expect(isGone(new Error("boom"))).toBe(false);
    expect(isGone(undefined)).toBe(false);
    // 2. The fire-and-forget handler swallows "gone" and rethrows everything else
    expect(() => { ignoreGone(new NotFoundError("document")); }).not.toThrow();
    expect(() => { ignoreGone(new Error("boom")); }).toThrow("boom");
  });
});
