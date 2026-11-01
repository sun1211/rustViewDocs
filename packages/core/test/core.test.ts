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
    const ole = new Uint8Array(600); ole.set([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    expect(detect(ole, "a.xls")).toMatchObject({ container: "ole", legacy: true, kind: "sheet" });
    expect(detect(new TextEncoder().encode("{\\rtf1 hi"), "a.rtf").container).toBe("rtf");
    expect(detect(new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8]), "a.bin").container).toBe("unknown");
  });
  it("treats a damaged zip as zip without a kind", () => {
    expect(detect(new Uint8Array([0x50, 0x4b, 3, 4, 0, 0, 0, 0]), "a.docx")).toMatchObject({ container: "zip", kind: undefined });
    expect(listZipNames(new Uint8Array(10))).toBeUndefined();
  });
});

describe("links", () => {
  it.each([
    ["https://a.com/x", "external"], ["mailto:a@b.c", "external"], ["#top", "internal"],
    ["javascript:alert(1)", "blocked"], ["file:///etc/passwd", "blocked"], ["java\tscript:x", "blocked"], ["data:text/html,hi", "blocked"], ["relative/path", "blocked"],
  ])("%s -> %s", (u, t) => expect(classifyLink(u).type).toBe(t));
});

describe("paged-view", () => {
  const sizes = Array.from({ length: 10 }, () => ({ w: 100, h: 200 }));
  it("continuous layout and visible range", () => {
    const l = layoutPages(sizes, { zoom: 1, gap: 10, viewportWidth: 300, mode: "continuous" });
    expect(l.pages[1]!.rect.y).toBe(220);
    expect(l.pages[0]!.rect.x).toBe(100);
    expect(visibleRange(l, 0, 100)).toEqual({ first: 0, last: 0 });
    expect(visibleRange(l, 200, 300)).toEqual({ first: 0, last: 2 });
    expect(visibleRange(l, 99999, 100)).toBeUndefined();
  });
  it("facing mode puts the cover alone on the right", () => {
    const l = layoutPages(sizes, { zoom: 1, gap: 10, viewportWidth: 400, mode: "facing" });
    expect(l.pages[0]!.rect.x).toBeGreaterThan(l.pages[1]!.rect.x);
    expect(l.pages[1]!.rect.y).toBe(l.pages[2]!.rect.y);
  });
  it("fit width clamps", () => expect(fitWidthZoom(100, 100000)).toBe(8));
});

describe("grid-view", () => {
  const geo = {
    colWidths: Float32Array.from([50, 0, 60]), rowHeights: Float32Array.from([20, 20]), defaultColW: 64, defaultRowH: 20,
    hiddenCols: [1], hiddenRows: [], freeze: { rows: 1, cols: 1 }, merges: [{ r0: 1, c0: 0, r1: 1, c1: 2 }],
    showGridlines: true, showHeadings: true, rtl: false, zoom: 1,
  };
  const m = new GridMetrics(geo, 0, 0);
  it("offsets, defaults beyond the data and hidden lines", () => {
    expect(m.colX(2)).toBe(50);
    expect(m.colX(3)).toBe(110);
    expect(m.colX(10)).toBe(110 + 7 * 64);
    expect(m.rowY(5)).toBe(40 + 60);
  });
  it("hit test snaps to merge anchors", () => {
    expect(m.hitTest({ scrollX: 0, scrollY: 0, width: 500, height: 500 }, 90, 25)).toEqual({ r: 1, c: 0 });
  });
  it("labels and A1", () => {
    expect([0, 25, 26, 701, 16383].map(colLabel)).toEqual(["A", "Z", "AA", "ZZ", "XFD"]);
    expect(parseA1("$B$3")).toEqual({ r: 2, c: 1 });
    expect(parseA1("A0")).toBeUndefined();
    expect(parseA1("XFE1")).toBeUndefined();
  });
  it("copies as TSV", () => {
    const cells = [{ r: 0, c: 0, text: "a", numeric: false, style: 0 }, { r: 1, c: 1, text: "b\tc", numeric: false, style: 0 }];
    expect(toTsv(cells, { r0: 0, c0: 0, r1: 1, c1: 1 })).toBe("a\t\n\tb c");
  });
});

describe("render-plan and cache", () => {
  it("plans visible first then nearest neighbours", () => {
    expect(planRender({ total: 10, visible: { first: 4, last: 5 }, buffer: 2, isCached: (i) => i === 5 })).toEqual([4, 6, 3, 7, 2]);
  });
  it("evicts least recently used by bytes", () => {
    const c = new LruCache<string>(10, (s) => s.length);
    c.set("a", "xxxx"); c.set("b", "xxxx"); c.get("a"); c.set("c", "xxxx");
    expect([c.has("a"), c.has("b"), c.has("c")]).toEqual([true, false, true]);
    c.set("big", "x".repeat(50));
    expect(c.has("big")).toBe(false);
  });
});

describe("scene-svg", () => {
  it("escapes text and rejects hostile attributes", () => {
    const svg = sceneToSvg({ width: 10, height: 10, items: [
      { type: "text", x: 0, y: 0, text: "<script>&", font: { family: 'a"b', size: 10, bold: false, italic: false }, color: '"/><script>', width: 5 },
      { type: "path", d: "M0 0 L1 1\" onload=\"x", fill: "#fff" },
      { type: "image", x: 0, y: 0, w: 1, h: 1, mime: "text/html", bytes: new Uint8Array(3) },
    ] });
    expect(svg).not.toContain("<script>");
    expect(svg).not.toContain("onload");
    expect(svg).not.toContain("text/html");
    expect(svg).toContain("&lt;script&gt;&amp;");
  });
});

describe("search", () => {
  it("normalises and cancels stale queries", async () => {
    expect(normalizeQuery("  a   b ")).toBe("a b");
    const svc = new SearchService();
    const word = fakeWord();
    const first = svc.search(word, "hello");
    const second = svc.search(word, "hello");
    expect(await first).toBeUndefined();
    const s = (await second)!;
    expect(s.hits).toHaveLength(1);
    expect(s.next()?.index).toBe(0);
  });
});

describe("slide show", () => {
  it("skips hidden slides and steps through clicks", () => {
    const show = new SlideShow(fakeSlides([1], { 0: 2 }));
    expect(show.start(0)).toEqual({ slide: 0, click: 0, clicks: 2 });
    expect(show.next()).toEqual({ slide: 0, click: 1, clicks: 2 });
    show.next();
    expect(show.next()).toEqual({ slide: 2, click: 0, clicks: 0 });
    expect(show.prev()).toEqual({ slide: 0, click: 2, clicks: 2 });
    show.goto(3);
    expect(show.next()).toBeUndefined();
    expect(() => show.goto(1)).toThrow();
  });
});

describe("services", () => {
  const setup = (name = "a.docx", bytes = new Uint8Array([0x50, 0x4b, 3, 4, 0, 0, 0, 0]), engine = new FakeDocumentEngine()) => {
    const files = new MemoryFileSource().add("f1", name, bytes);
    return { engine, svc: new DocumentService({ files, engine, clock: fixedClock() }) };
  };

  it("opens, tracks, reloads and closes documents; stores follow events", async () => {
    const { svc, engine } = setup();
    const store = createDocumentsStore();
    connectStores({ documents: svc }, { documents: store });
    const d = await svc.open("f1");
    expect(store.get().docs).toEqual([{ id: d.id, name: "a.docx", kind: "word", status: "open" }]);
    const d2 = await svc.reload(d.id);
    expect(d2.id).not.toBe(d.id);
    expect(engine.disposed).toBe(1);
    svc.close(d2.id);
    expect(store.get().docs).toHaveLength(0);
    expect(engine.disposed).toBe(2);
  });

  it("routes failures to the store with a safe message", async () => {
    const { svc } = setup("x.bin", new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8, 9]));
    const store = createDocumentsStore();
    connectStores({ documents: svc }, { documents: store });
    await expect(svc.open("f1")).rejects.toMatchObject({ code: "UNSUPPORTED_FORMAT" });
    expect(store.get().lastError).toContain("not supported");
  });

  it("asks for the password and retries", async () => {
    let calls = 0;
    const engine = new FakeDocumentEngine((req) => {
      calls++;
      if (req.password !== "pw") throw Object.assign(new Error("x"), { code: calls === 1 ? "NEEDS_PASSWORD" : "WRONG_PASSWORD", name: "ViewDocsError" });
      return fakeWord();
    });
    // Real typed errors are required by the service, so wrap with the library classes.
    const { ViewDocsError } = await import("./api.js");
    const eng = new FakeDocumentEngine((req) => {
      calls++;
      if (req.password !== "pw") throw new ViewDocsError(req.password === undefined ? "NEEDS_PASSWORD" : "WRONG_PASSWORD", "x");
      return fakeWord();
    });
    void engine;
    const files = new MemoryFileSource().add("f1", "a.docx", new Uint8Array([0x50, 0x4b, 3, 4, 0, 0, 0, 0]));
    const asked: boolean[] = [];
    const answers = ["bad", "pw"];
    const svc = new DocumentService({ files, engine: eng, clock: fixedClock(), interaction: { askPassword: async (_n, retry) => { asked.push(retry); return answers.shift(); }, confirmExternalLink: async () => true } });
    const d = await svc.open("f1");
    expect(d.kind).toBe("word");
    expect(asked).toEqual([false, true]);
  });

  it("enforces the file size limit before reading", async () => {
    const files = { size: async () => 10 ** 12, read: async () => { throw new Error("must not read"); }, name: () => "big.docx" };
    const svc = new DocumentService({ files, engine: new FakeDocumentEngine(), clock: fixedClock() });
    await expect(svc.open("x")).rejects.toMatchObject({ code: "TOO_LARGE" });
  });

  it("caches scenes and bounds the cache", async () => {
    let renders = 0;
    const word = fakeWord(5);
    const orig = word.renderScene;
    word.renderScene = (i) => { renders++; return orig(i); };
    const r = new RenderService(1_000_000);
    await r.scene("d", word, 1); await r.scene("d", word, 1);
    expect(renders).toBe(1);
    await r.prefetch("d", word, { first: 0, last: 1 }, 1);
    expect(renders).toBe(3);
    await expect(r.scene("d", word, 99)).rejects.toMatchObject({ code: "OUT_OF_RANGE" });
  });

  it("serves sheet windows by band", () => {
    const calls: number[][] = [];
    const sheet = { name: "S", used: { rows: 1000, cols: 3 }, geometry: () => ({ colWidths: new Float32Array(3), rowHeights: new Float32Array(1000), defaultColW: 64, defaultRowH: 20, hiddenCols: [], hiddenRows: [], merges: [], showGridlines: true, showHeadings: true, rtl: false, zoom: 1 }),
      window: (r0: number, r1: number) => { calls.push([r0, r1]); return Array.from({ length: r1 - r0 + 1 }, (_, i) => ({ r: r0 + i, c: 0, text: String(r0 + i), numeric: true, style: 0 })); },
      hyperlinks: () => [], comments: () => [], cellInfo: () => ({ raw: "", text: "" }), find: () => [] };
    const h = { kind: "sheet" as const, sheets: [{ name: "S", visible: "visible" as const }], styles: () => [], sheet: () => sheet, outline: () => [], plainText: () => "", info: () => ({ kind: "sheet" as const, warnings: [], missingFonts: [], dateSystem: 1900 as const }), dispose() {} };
    const svc = new SheetService();
    expect(svc.window("d", h, 0, { r0: 10, c0: 0, r1: 20, c1: 2 })).toHaveLength(11);
    svc.window("d", h, 0, { r0: 12, c0: 0, r1: 14, c1: 2 });
    expect(calls).toEqual([[0, 63]]);
    expect(svc.copyRange("d", h, 0, { r0: 0, c0: 0, r1: 1, c1: 0 })).toBe("0\n1");
  });

  it("confirms external links and blocks bad schemes", async () => {
    const opened: string[] = [];
    const svc = new LinkService({ launcher: { open: async (u) => { opened.push(u); } }, interaction: { askPassword: async () => undefined, confirmExternalLink: async (u) => u.includes("ok") } });
    expect(await svc.activate("https://ok.com")).toEqual({ result: "opened" });
    expect(await svc.activate("https://no.com")).toEqual({ result: "declined" });
    expect(await svc.activate("javascript:1")).toEqual({ result: "blocked" });
    expect(await svc.activate("#x")).toEqual({ result: "internal", anchor: "x" });
    expect(opened).toEqual(["https://ok.com"]);
  });

  it("persists recents and validates settings", async () => {
    const kv = new MemoryKeyValueStore();
    const rec = new RecentFilesService(kv, fixedClock(5), 2);
    await rec.add("a", "1"); await rec.add("b", "2"); await rec.add("a", "1");
    expect((await rec.list()).map((r) => r.sourceId)).toEqual(["1", "2"]);
    await rec.add("c", "3");
    expect((await rec.list()).map((r) => r.sourceId)).toEqual(["3", "1"]);
    await kv.set("settings.v1", '{"zoom":999,"theme":"neon","layout":"facing"}');
    expect(await new SettingsService(kv).load()).toMatchObject({ zoom: 8, theme: "light", layout: "facing" });
    await kv.set("settings.v1", "not json");
    expect((await new SettingsService(kv).load()).zoom).toBe(1);
  });
});
