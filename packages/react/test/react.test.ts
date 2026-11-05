import { describe, expect, it } from "vitest";
import { CancelledError, NotFoundError, ValidationError } from "@viewdocs/core/errors";
import type { CellView } from "@viewdocs/core/domain";
import type { ViewerApi, ViewerSnapshot } from "@viewdocs/core/services";
import { LoadQueue, SheetController, ignoreGone, isGone, TILE_COLS, TILE_ROWS, createDocumentUiStore, createSnapshotStore, hitsByPage, initialDocumentUi, zoomedIn, zoomedOut } from "../src/index.js";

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
