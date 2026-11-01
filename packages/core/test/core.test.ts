import { describe, expect, it } from "vitest";
import {
  DocumentService, FakeDocumentEngineAlias, GridMetrics, LruCache, RecentFilesService, SearchService, SettingsService, SlideShow,
  classifyLink, colLabel, connectStores, createDocumentsStore, detect, layoutPages, listZipNames, normalizeQuery, parseA1, planRender,
  sceneToSvg, testing, toTsv, visibleRange, fitWidthZoom, LinkService, RenderService, SheetService,
} from "./api.js";

const { MemoryFileSource, MemoryKeyValueStore, FakeDocumentEngine, fakeWord, fakeSlides, fixedClock } = testing;
void FakeDocumentEngineAlias;

describe("detect", () => {
  it("routes OLE, RTF and unknown", () => {
    // Scenario: legacy files are OLE containers; the 8-byte signature alone must be recognised
    const ole = new Uint8Array(600); ole.set([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    // The extension supplies the kind, the content proves it is a legacy (not OOXML) file
    expect(detect(ole, "a.xls")).toMatchObject({ container: "ole", legacy: true, kind: "sheet" });
    // RTF is recognised from its "{\rtf" header regardless of extension
    expect(detect(new TextEncoder().encode("{\\rtf1 hi"), "a.rtf").container).toBe("rtf");
    // Random bytes are unknown content, not a crash
    expect(detect(new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8]), "a.bin").container).toBe("unknown");
  });
  it("treats a damaged zip as zip without a kind", () => {
    // "PK" header but no directory: still a zip container, with no kind detected
    expect(detect(new Uint8Array([0x50, 0x4b, 3, 4, 0, 0, 0, 0]), "a.docx")).toMatchObject({ container: "zip", kind: undefined });
    expect(listZipNames(new Uint8Array(10))).toBeUndefined();
  });
});

describe("links", () => {
  // Link policy table: only http(s)/mailto leave the app; scripts, files, data URLs and hidden-scheme tricks are blocked
  it.each([
    ["https://a.com/x", "external"], ["mailto:a@b.c", "external"], ["#top", "internal"],
    ["javascript:alert(1)", "blocked"], ["file:///etc/passwd", "blocked"], ["java\tscript:x", "blocked"], ["data:text/html,hi", "blocked"], ["relative/path", "blocked"],
  ])("%s -> %s", (u, t) => expect(classifyLink(u).type).toBe(t));
});

describe("paged-view", () => {
  // Ten identical 100x200 pages make the expected coordinates easy to verify by hand
  const sizes = Array.from({ length: 10 }, () => ({ w: 100, h: 200 }));
  it("continuous layout and visible range", () => {
    // Page 1 starts below page 0 (200) plus two gaps (10 + 10); pages centre in a 300 px viewport
    const l = layoutPages(sizes, { zoom: 1, gap: 10, viewportWidth: 300, mode: "continuous" });
    expect(l.pages[1]!.rect.y).toBe(220);
    expect(l.pages[0]!.rect.x).toBe(100);
    // Top of the document: only the first page is visible
    expect(visibleRange(l, 0, 100)).toEqual({ first: 0, last: 0 });
    // Scrolled into the middle: pages 0-2 intersect the 300 px viewport
    expect(visibleRange(l, 200, 300)).toEqual({ first: 0, last: 2 });
    // Scrolled beyond the end: nothing is visible
    expect(visibleRange(l, 99999, 100)).toBeUndefined();
  });
  it("facing mode puts the cover alone on the right", () => {
    // Facing layout: the cover sits alone to the right, then pages 1+2 share a row
    const l = layoutPages(sizes, { zoom: 1, gap: 10, viewportWidth: 400, mode: "facing" });
    expect(l.pages[0]!.rect.x).toBeGreaterThan(l.pages[1]!.rect.x);
    expect(l.pages[1]!.rect.y).toBe(l.pages[2]!.rect.y);
  });
  // Absurdly wide viewports are clamped to the maximum zoom of 8
  it("fit width clamps", () => expect(fitWidthZoom(100, 100000)).toBe(8));
});

describe("grid-view", () => {
  // Geometry: column 1 is hidden (zero width), row 0-1 are default height, A2:C2 is merged, one frozen row and column
  const geo = {
    colWidths: Float32Array.from([50, 0, 60]), rowHeights: Float32Array.from([20, 20]), defaultColW: 64, defaultRowH: 20,
    hiddenCols: [1], hiddenRows: [], freeze: { rows: 1, cols: 1 }, merges: [{ r0: 1, c0: 0, r1: 1, c1: 2 }],
    showGridlines: true, showHeadings: true, rtl: false, zoom: 1,
  };
  // Zero-size headers make viewport coordinates equal to sheet coordinates
  const m = new GridMetrics(geo, 0, 0);
  it("offsets, defaults beyond the data and hidden lines", () => {
    // Hidden column 1 adds nothing, so column 2 starts right after column 0 (50 px)
    expect(m.colX(2)).toBe(50);
    expect(m.colX(3)).toBe(110);
    // Beyond the explicit columns every column is the default 64 px wide
    expect(m.colX(10)).toBe(110 + 7 * 64);
    expect(m.rowY(5)).toBe(40 + 60);
  });
  it("hit test snaps to merge anchors", () => {
    // x = 90 lies in the merged range A2:C2, so the click snaps to its anchor cell (row 1, column 0)
    expect(m.hitTest({ scrollX: 0, scrollY: 0, width: 500, height: 500 }, 90, 25)).toEqual({ r: 1, c: 0 });
  });
  it("labels and A1", () => {
    // Boundaries of the base-26 labels: A, Z, AA, ZZ and the last Excel column XFD
    expect([0, 25, 26, 701, 16383].map(colLabel)).toEqual(["A", "Z", "AA", "ZZ", "XFD"]);
    expect(parseA1("$B$3")).toEqual({ r: 2, c: 1 });
    // Row numbers start at 1 and column letters stop at XFD: both bad addresses are rejected
    expect(parseA1("A0")).toBeUndefined();
    expect(parseA1("XFE1")).toBeUndefined();
  });
  it("copies as TSV", () => {
    // A tab inside a cell must not create an extra column when copied
    const cells = [{ r: 0, c: 0, text: "a", numeric: false, style: 0 }, { r: 1, c: 1, text: "b\tc", numeric: false, style: 0 }];
    expect(toTsv(cells, { r0: 0, c0: 0, r1: 1, c1: 1 })).toBe("a\t\n\tb c");
  });
});

describe("render-plan and cache", () => {
  it("plans visible first then nearest neighbours", () => {
    // Visible pages 4-5 with 5 already cached: render 4, then neighbours nearest-first (6, 3, 7, 2)
    expect(planRender({ total: 10, visible: { first: 4, last: 5 }, buffer: 2, isCached: (i) => i === 5 })).toEqual([4, 6, 3, 7, 2]);
  });
  it("evicts least recently used by bytes", () => {
    // Budget of 10 bytes holds two 4-byte entries
    const c = new LruCache<string>(10, (s) => s.length);
    // Touch "a" so "b" becomes the least recently used, then add "c": "b" must be evicted
    c.set("a", "xxxx"); c.set("b", "xxxx"); c.get("a"); c.set("c", "xxxx");
    expect([c.has("a"), c.has("b"), c.has("c")]).toEqual([true, false, true]);
    // A value larger than the whole budget is never cached
    c.set("big", "x".repeat(50));
    expect(c.has("big")).toBe(false);
  });
});

describe("scene-svg", () => {
  it("escapes text and rejects hostile attributes", () => {
    // Hostile scene: markup in text, an attribute-breaking colour, a path with an injected attribute and a non-image mime type
    const svg = sceneToSvg({ width: 10, height: 10, items: [
      { type: "text", x: 0, y: 0, text: "<script>&", font: { family: 'a"b', size: 10, bold: false, italic: false }, color: '"/><script>', width: 5 },
      { type: "path", d: "M0 0 L1 1\" onload=\"x", fill: "#fff" },
      { type: "image", x: 0, y: 0, w: 1, h: 1, mime: "text/html", bytes: new Uint8Array(3) },
    ] });
    // None of the injected markup may survive into the output
    expect(svg).not.toContain("<script>");
    expect(svg).not.toContain("onload");
    expect(svg).not.toContain("text/html");
    // Text is escaped, not dropped
    expect(svg).toContain("&lt;script&gt;&amp;");
  });
});

describe("search", () => {
  it("normalises and cancels stale queries", async () => {
    // Whitespace is collapsed and trimmed
    expect(normalizeQuery("  a   b ")).toBe("a b");
    const svc = new SearchService();
    const word = fakeWord();
    // Start two searches without awaiting the first: the second makes the first stale
    const first = svc.search(word, "hello");
    const second = svc.search(word, "hello");
    // The stale search must report nothing
    expect(await first).toBeUndefined();
    const s = (await second)!;
    expect(s.hits).toHaveLength(1);
    expect(s.next()?.index).toBe(0);
  });
});

describe("slide show", () => {
  it("skips hidden slides and steps through clicks", () => {
    // Slide 1 is hidden and slide 0 has two build clicks
    const show = new SlideShow(fakeSlides([1], { 0: 2 }));
    // Starts on slide 0 with its click count
    expect(show.start(0)).toEqual({ slide: 0, click: 0, clicks: 2 });
    // Second click on slide 0 (the first was asserted above)
    expect(show.next()).toEqual({ slide: 0, click: 1, clicks: 2 });
    show.next();
    // After the last click the show jumps to slide 2, skipping the hidden slide 1
    expect(show.next()).toEqual({ slide: 2, click: 0, clicks: 0 });
    // Going back from slide 2 lands on slide 0 fully built (both clicks done)
    expect(show.prev()).toEqual({ slide: 0, click: 2, clicks: 2 });
    // Jump to the last slide; one more next() ends the show
    show.goto(3);
    expect(show.next()).toBeUndefined();
    // Jumping to a hidden slide is an error
    expect(() => show.goto(1)).toThrow();
  });
});

describe("services", () => {
  // Helper: an in-memory file plus a fake engine behind a real DocumentService
  const setup = (name = "a.docx", bytes = new Uint8Array([0x50, 0x4b, 3, 4, 0, 0, 0, 0]), engine = new FakeDocumentEngine()) => {
    const files = new MemoryFileSource().add("f1", name, bytes);
    return { engine, svc: new DocumentService({ files, engine, clock: fixedClock() }) };
  };

  it("opens, tracks, reloads and closes documents; stores follow events", async () => {
    const { svc, engine } = setup();
    // The wiring layer mirrors service events into the store
    const store = createDocumentsStore();
    connectStores({ documents: svc }, { documents: store });
    const d = await svc.open("f1");
    expect(store.get().docs).toEqual([{ id: d.id, name: "a.docx", kind: "word", status: "open" }]);
    // Reload = close + open, so the new document gets a new id and the old handle is disposed
    const d2 = await svc.reload(d.id);
    expect(d2.id).not.toBe(d.id);
    // The first handle was released by the reload
    expect(engine.disposed).toBe(1);
    svc.close(d2.id);
    expect(store.get().docs).toHaveLength(0);
    expect(engine.disposed).toBe(2);
  });

  it("routes failures to the store with a safe message", async () => {
    // Unrecognisable bytes must fail with a typed error and a safe message in the store
    const { svc } = setup("x.bin", new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8, 9]));
    const store = createDocumentsStore();
    connectStores({ documents: svc }, { documents: store });
    await expect(svc.open("f1")).rejects.toMatchObject({ code: "UNSUPPORTED_FORMAT" });
    expect(store.get().lastError).toContain("not supported");
  });

  it("asks for the password and retries", async () => {
    // The fake engine demands a password: first NEEDS_PASSWORD, then WRONG_PASSWORD for "bad", success for "pw"
    let calls = 0;
    const engine = new FakeDocumentEngine((req) => {
      calls++;
      if (req.password !== "pw") throw Object.assign(new Error("x"), { code: calls === 1 ? "NEEDS_PASSWORD" : "WRONG_PASSWORD", name: "ViewDocsError" });
      return fakeWord();
    });
    // Real typed errors are required by the service, so wrap with the library classes.
    // The service only reacts to real typed errors, so build them with the library class
    const { ViewDocsError } = await import("./api.js");
    const eng = new FakeDocumentEngine((req) => {
      calls++;
      if (req.password !== "pw") throw new ViewDocsError(req.password === undefined ? "NEEDS_PASSWORD" : "WRONG_PASSWORD", "x");
      return fakeWord();
    });
    void engine;
    const files = new MemoryFileSource().add("f1", "a.docx", new Uint8Array([0x50, 0x4b, 3, 4, 0, 0, 0, 0]));
    const asked: boolean[] = [];
    // The user types a wrong password first, then the right one
    const answers = ["bad", "pw"];
    const svc = new DocumentService({ files, engine: eng, clock: fixedClock(), interaction: { askPassword: async (_n, retry) => { asked.push(retry); return answers.shift(); }, confirmExternalLink: async () => true } });
    const d = await svc.open("f1");
    expect(d.kind).toBe("word");
    // The dialog is told "retry" only on the second ask
    expect(asked).toEqual([false, true]);
  });

  it("enforces the file size limit before reading", async () => {
    // A file reporting 1 TB: the size check must fail before any read (read() throws if called)
    const files = { size: async () => 10 ** 12, read: async () => { throw new Error("must not read"); }, name: () => "big.docx" };
    const svc = new DocumentService({ files, engine: new FakeDocumentEngine(), clock: fixedClock() });
    await expect(svc.open("x")).rejects.toMatchObject({ code: "TOO_LARGE" });
  });

  it("caches scenes and bounds the cache", async () => {
    let renders = 0;
    // Count engine renders to prove the cache avoids repeat work
    const word = fakeWord(5);
    const orig = word.renderScene;
    word.renderScene = (i) => { renders++; return orig(i); };
    const r = new RenderService(1_000_000);
    // Two requests for the same page render only once
    await r.scene("d", word, 1); await r.scene("d", word, 1);
    expect(renders).toBe(1);
    // Prefetch renders pages 0 and 2 (1 is cached): three renders in total
    await r.prefetch("d", word, { first: 0, last: 1 }, 1);
    expect(renders).toBe(3);
    await expect(r.scene("d", word, 99)).rejects.toMatchObject({ code: "OUT_OF_RANGE" });
  });

  it("serves sheet windows by band", () => {
    // A fake sheet that records which row ranges the service asks the engine for
    const calls: number[][] = [];
    const sheet = { name: "S", used: { rows: 1000, cols: 3 }, geometry: () => ({ colWidths: new Float32Array(3), rowHeights: new Float32Array(1000), defaultColW: 64, defaultRowH: 20, hiddenCols: [], hiddenRows: [], merges: [], showGridlines: true, showHeadings: true, rtl: false, zoom: 1 }),
      window: (r0: number, r1: number) => { calls.push([r0, r1]); return Array.from({ length: r1 - r0 + 1 }, (_, i) => ({ r: r0 + i, c: 0, text: String(r0 + i), numeric: true, style: 0 })); },
      hyperlinks: () => [], comments: () => [], cellInfo: () => ({ raw: "", text: "" }), find: () => [] };
    const h = { kind: "sheet" as const, sheets: [{ name: "S", visible: "visible" as const }], styles: () => [], sheet: () => sheet, outline: () => [], plainText: () => "", info: () => ({ kind: "sheet" as const, warnings: [], missingFonts: [], dateSystem: 1900 as const }), dispose() {} };
    const svc = new SheetService();
    // First window loads band 0 (rows 0-63) and returns the 11 requested rows
    expect(svc.window("d", h, 0, { r0: 10, c0: 0, r1: 20, c1: 2 })).toHaveLength(11);
    // A second window inside the same band must not hit the engine again
    svc.window("d", h, 0, { r0: 12, c0: 0, r1: 14, c1: 2 });
    expect(calls).toEqual([[0, 63]]);
    expect(svc.copyRange("d", h, 0, { r0: 0, c0: 0, r1: 1, c1: 0 })).toBe("0\n1");
  });

  it("confirms external links and blocks bad schemes", async () => {
    // Records which URLs actually reached the OS launcher
    const opened: string[] = [];
    const svc = new LinkService({ launcher: { open: async (u) => { opened.push(u); } }, interaction: { askPassword: async () => undefined, confirmExternalLink: async (u) => u.includes("ok") } });
    // The user confirms: opened
    expect(await svc.activate("https://ok.com")).toEqual({ result: "opened" });
    expect(await svc.activate("https://no.com")).toEqual({ result: "declined" });
    // Blocked schemes never reach the confirmation dialog
    expect(await svc.activate("javascript:1")).toEqual({ result: "blocked" });
    expect(await svc.activate("#x")).toEqual({ result: "internal", anchor: "x" });
    expect(opened).toEqual(["https://ok.com"]);
  });

  it("persists recents and validates settings", async () => {
    const kv = new MemoryKeyValueStore();
    // List capped at two entries
    const rec = new RecentFilesService(kv, fixedClock(5), 2);
    // Re-adding "a" moves it to the top instead of duplicating it
    await rec.add("a", "1"); await rec.add("b", "2"); await rec.add("a", "1");
    expect((await rec.list()).map((r) => r.sourceId)).toEqual(["1", "2"]);
    // Adding a third entry drops the oldest
    await rec.add("c", "3");
    expect((await rec.list()).map((r) => r.sourceId)).toEqual(["3", "1"]);
    // Out-of-range zoom is clamped and unknown enum values fall back to defaults
    await kv.set("settings.v1", '{"zoom":999,"theme":"neon","layout":"facing"}');
    expect(await new SettingsService(kv).load()).toMatchObject({ zoom: 8, theme: "light", layout: "facing" });
    // Corrupt storage must never block startup: defaults are used
    await kv.set("settings.v1", "not json");
    expect((await new SettingsService(kv).load()).zoom).toBe(1);
  });
});
