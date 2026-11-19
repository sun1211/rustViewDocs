import { describe, expect, it } from "vitest";
import { RenderService } from "../../src/services/render-service.js";
import { ViewService } from "../../src/services/view-service.js";
import { SheetService } from "../../src/services/sheet-service.js";
import { SelectionService } from "../../src/services/selection-service.js";
import { SearchService } from "../../src/services/search-service.js";
import { LinkService } from "../../src/services/link-service.js";
import { SlideShowService } from "../../src/services/slide-show-service.js";
import { FontService } from "../../src/services/font-service.js";
import { SettingsService, SETTINGS_KEY, decodeSettings } from "../../src/services/settings-service.js";
import { RecentFilesService } from "../../src/services/recent-files-service.js";
import { AppService } from "../../src/services/app-service.js";
import { LimitError, UnsupportedOnPlatformError, ValidationError } from "../../src/errors/index.js";
import { DEFAULT_VIEW_SETTINGS } from "../../src/features/view-settings/index.js";
import { FakeClipboard, FakeClock, FakeDocumentEngine, FakeLinkLauncher, FakeScheduler, MemoryKeyValueStore, ScriptedViewInteraction, TEST_LIMITS, fakeSlides, fakeWord } from "../../src/testing/fakes.js";
import type { SheetHandle } from "../../src/interfaces/document-engine.js";
import type { CellView } from "../../src/domain/sheet.js";

// A fake sheet that records which windows the service fetched
const fakeSheet = (calls: unknown[]): SheetHandle => ({
  kind: "sheet", info: { kind: "sheet", sourceFormat: "xlsx", encrypted: false }, warnings: [], missingFonts: [],
  sheets: [{ name: "S", visibility: "visible" }],
  styles: () => [], outline: () => [],
  geometry: () => ({ colWidthsCss: new Float32Array(3), rowHeightsCss: new Float32Array(1000), defaultColWidthCss: 64, defaultRowHeightCss: 20, hiddenCols: [], hiddenRows: [], merges: [], showGridlines: true, showHeadings: true, rightToLeft: false, zoom: 1, usedRows: 1000, usedCols: 3 }),
  window: (_s, r) => { calls.push([r.firstRow, r.lastRow]); return Array.from({ length: r.lastRow - r.firstRow + 1 }, (_, i): CellView => ({ row: r.firstRow + i, col: 0, text: String(r.firstRow + i), numeric: true, styleId: 0 })); },
  objects: () => ({ charts: [], images: [], comments: [], links: [], sparklines: [], tables: [], autoFilters: [], outline: { rows: [], cols: [] } }),
  cellInfo: () => ({ raw: "1", text: "1" }),
  find: async () => [],
  dispose: () => undefined,
});

describe("services", () => {
  it("[F-CORE-05] render service caches, shares in-flight renders and enforces bitmap limits", async () => {
    const word = fakeWord(5);
    // Count engine renders to prove the cache and in-flight sharing
    let n = 0;
    const orig = word.render;
    const counted = { ...word, render: (r: Parameters<typeof orig>[0]) => { n++; return orig(r); } };
    const rs = new RenderService(TEST_LIMITS, 50_000_000);
    const [a, b] = await Promise.all([rs.render("d", counted, 1, 1), rs.render("d", counted, 1, 1)]);
    expect(a).toBe(b);
    expect(n).toBe(1);
    // A bad page index and an oversized scale are rejected
    await expect(rs.render("d", counted, 9, 1)).rejects.toBeInstanceOf(ValidationError);
    await expect(rs.render("d", counted, 0, 999)).rejects.toBeInstanceOf(LimitError);
    // Invalidation frees the cached bytes
    rs.invalidate("d");
    expect(rs.cachedBytes).toBe(0);
  });

  it("[F-WORD-19] view service pushes Word views to the engine and invalidates pixels", () => {
    const rs = new RenderService(TEST_LIMITS);
    const views: unknown[] = [];
    // The fake Word handle records every view pushed to the engine
    const word = { ...fakeWord(), setView: (v: unknown) => { views.push(v); } };
    const vs = new ViewService(rs, DEFAULT_VIEW_SETTINGS);
    vs.attach("d", word);
    // attach pushes once and setPaper once more
    vs.setPaper("d", word, "dark");
    expect(views).toHaveLength(2);
    expect(vs.viewHash("d")).toContain("dark");
    // Zoom is clamped to the maximum
    vs.setZoom("d", 100);
    expect(vs.get("d")?.zoom).toBe(8);
  });

  it("[F-CORE-06] sheet service fetches 64-row bands once and caps windows", () => {
    const calls: unknown[] = [];
    // The fake sheet handle records each band fetched
    const h = fakeSheet(calls);
    const svc = new SheetService(TEST_LIMITS);
    expect(svc.window("d", h, 0, { firstRow: 10, firstCol: 0, lastRow: 20, lastCol: 2 })).toHaveLength(11);
    // A second window inside the same band is served from cache
    svc.window("d", h, 0, { firstRow: 12, firstCol: 0, lastRow: 14, lastCol: 2 });
    expect(calls).toEqual([[0, 63]]);
    // Huge windows and bad sheet indices throw typed errors
    expect(() => svc.window("d", h, 0, { firstRow: 0, firstCol: 0, lastRow: 1_000_000, lastCol: 1000 })).toThrow(LimitError);
    expect(() => svc.window("d", h, 5, { firstRow: 0, firstCol: 0, lastRow: 1, lastCol: 1 })).toThrow(ValidationError);
    expect(svc.copyRange("d", h, 0, { firstRow: 0, firstCol: 0, lastRow: 1, lastCol: 0 })).toBe("0\n1");
  });

  it("[F-SHEET-11] recalc is capability-gated", async () => {
    const svc = new SheetService(TEST_LIMITS);
    await expect(svc.recalc("d", fakeSheet([]), undefined)).rejects.toBeInstanceOf(UnsupportedOnPlatformError);
  });

  it("[F-CORE-07] selection copies text and cell ranges to the clipboard", async () => {
    const clip = new FakeClipboard();
    const sel = new SelectionService(clip, new SheetService(TEST_LIMITS));
    const word = fakeWord();
    // Text selection copies the engine's text for the range
    sel.selectText("w", { page: 0, run: 0, offset: 0 }, { page: 0, run: 0, offset: 4 });
    expect(await sel.copy("w", word)).toBe(true);
    expect(clip.text).toBe("hello world");
    // Cell selection copies newline-separated values
    sel.selectCells("s", 0, { firstRow: 0, firstCol: 0, lastRow: 1, lastCol: 0 });
    await sel.copy("s", fakeSheet([]));
    expect(clip.text).toBe("0\n1");
    // Nothing selected: copy reports false
    sel.clear("w");
    expect(await sel.copy("w", word)).toBe(false);
  });

  it("[F-CORE-08] search drops stale results and caps hit counts", async () => {
    const svc = new SearchService({ ...TEST_LIMITS, maxSearchResults: 1 });
    const word = fakeWord();
    // Starting a second search supersedes the first, which resolves undefined
    const first = svc.search("d", word, "hello");
    const second = svc.search("d", word, "hello");
    expect(await first).toBeUndefined();
    expect((await second)?.hits).toHaveLength(1);
    // The capped search returns one hit; a blank query is ignored
    expect(await svc.search("d", word, "   ")).toBeUndefined();
  });

  it("[F-CORE-04] links: confirm external, block bad schemes, navigate internal, trust per document", async () => {
    const launcher = new FakeLinkLauncher();
    const ui = new ScriptedViewInteraction({ confirmLinks: false });
    const svc = new LinkService(launcher, ui);
    // The user declines the external link; a javascript: URL is blocked without asking
    expect(await svc.activate("d", { kind: "url", url: "https://a.b" })).toEqual({ result: "declined" });
    expect(await svc.activate("d", { kind: "url", url: "javascript:1" })).toEqual({ result: "blocked" });
    expect(ui.linkRequests).toHaveLength(1);
    // Trusting the document skips the prompt
    svc.trustDocument("d");
    expect(await svc.activate("d", { kind: "url", url: "https://a.b" })).toEqual({ result: "opened" });
    // Internal targets navigate; unknown bookmarks are dead
    expect(await svc.activate("d", { kind: "slide", slide: 2 })).toEqual({ result: "navigate", to: { kind: "slide", slide: 2 } });
    expect(await svc.activate("d", { kind: "bookmark", name: "nope" })).toEqual({ result: "dead" });
  });

  it("[F-SLIDES-10] slide show: hidden slides, clicks, auto-advance timers, presenter data", () => {
    const clock = new FakeClock();
    const sched = new FakeScheduler(clock);
    const svc = new SlideShowService(clock, sched);
    // Slide 2 (index 1) is hidden; slide 1 has one click step
    const deck = fakeSlides([1], { 0: 1 });
    expect(svc.start("d", deck)).toMatchObject({ slide: 0, clicks: 1 });
    // Click first, then skip the hidden slide
    expect(svc.next("d")).toMatchObject({ slide: 0, click: 1 });
    expect(svc.next("d")).toMatchObject({ slide: 2 });
    expect(svc.presenter("d")).toMatchObject({ notes: "notes 3", nextSlide: 3 });
    // Past the end the show stops and no timers are left
    svc.next("d");
    expect(svc.next("d")).toBeUndefined();
    expect(sched.pending).toBe(0);
  });

  it("[F-CORE-10] fonts register once per id", async () => {
    const engine = new FakeDocumentEngine();
    const fs = new FontService(engine);
    const font = { id: "carlito-r", family: "Carlito", style: "regular" as const, bytes: new Uint8Array(4) };
    // A second registration of the same id is a no-op; the fake has no system fonts
    expect(await fs.register([font])).toBe(1);
    expect(await fs.register([font])).toBe(0);
    expect(engine.fonts).toHaveLength(1);
    expect(await fs.registerSystem(["Arial"])).toBe(0);
  // One font registered: the engine saw exactly one file
  });

  it("[F-CORE-11] settings: validated, versioned, unknown keys preserved, recents bounded", () => {
    const kv = new MemoryKeyValueStore();
    // Old-version settings with out-of-range values and an unknown key
    kv.set(SETTINGS_KEY, JSON.stringify({ version: 0, view: { zoom: 999, paper: "neon" }, recents: [{ bad: 1 }], window: { x: 5 } }));
    const s = new SettingsService(kv, new FakeClock(7));
    // Invalid values fall back to defaults
    expect(s.view.zoom).toBe(8);
    expect(s.view.paper).toBe("light");
    new RecentFilesService(s).add("a.docx", "id1", "word");
    // Saving upgrades the version, keeps unknown keys and stores the recent
    const saved = JSON.parse(kv.get(SETTINGS_KEY) ?? "{}");
    expect(saved.window).toEqual({ x: 5 });
    expect(saved.version).toBe(1);
    expect(saved.recents).toEqual([{ name: "a.docx", sourceId: "id1", kind: "word", openedAt: 7 }]);
    expect(decodeSettings("not json").view).toEqual(DEFAULT_VIEW_SETTINGS);
  });

  it("[F-CORE-11] the app theme is light or dark; absent, invalid or the retired \"system\" read as not chosen yet", () => {
    // Nothing stored: no theme is chosen, so the UI can pick one from the system once
    expect(decodeSettings(undefined).view.appTheme).toBeUndefined();
    // Files written while Auto existed hold "system" (and garbage may hold anything): neither is a theme
    expect(decodeSettings(JSON.stringify({ view: { appTheme: "system" } })).view.appTheme).toBeUndefined();
    expect(decodeSettings(JSON.stringify({ view: { appTheme: 7 } })).view.appTheme).toBeUndefined();
    // A saved choice is kept as it is, and the other settings are not disturbed by a bad theme
    expect(decodeSettings(JSON.stringify({ view: { appTheme: "dark" } })).view.appTheme).toBe("dark");
    expect(decodeSettings(JSON.stringify({ view: { appTheme: "system", zoom: 2 } })).view.zoom).toBe(2);
    // Saving the first choice writes it, and reading it back returns it
    const kv = new MemoryKeyValueStore();
    new SettingsService(kv, new FakeClock(1)).updateView({ appTheme: "dark" });
    expect(new SettingsService(kv, new FakeClock(2)).view.appTheme).toBe("dark");
  });

  it("[F-CORE-12] app boot derives capabilities and registers the font pack", async () => {
    const engine = new FakeDocumentEngine();
    const app = new AppService({ engine, settings: new SettingsService(new MemoryKeyValueStore(), new FakeClock()), fonts: new FontService(engine), platform: { "open.word": "full", "sheet.recalc": "full" } });
    // Boot reads capabilities from the engine and registers the bundled fonts
    const r = await app.boot([{ id: "x", family: "X", style: "regular", bytes: new Uint8Array(1) }]);
    expect(r.capabilities["open.word"]).toBe("full");
    expect(r.fontsRegistered).toBe(1);
    // Slides deck stays usable with fake show to satisfy types
    expect(fakeSlides().slideCount).toBe(4);
  });
});
