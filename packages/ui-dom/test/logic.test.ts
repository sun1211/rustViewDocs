import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { COLORS } from "@viewdocs/tokens";
import { hasMessage, messageKeys, t } from "../src/i18n.js";
import { applyThemeSource } from "./theme-helper.js";
import { themeVariables, resolveTheme } from "../src/theme.js";
import { commandForKey, type KeyContext, type KeyPress } from "../src/logic/keys.js";
import { clampIndex, pageInputText, parsePageInput } from "../src/logic/pager.js";
import { resolveCellLocation } from "../src/logic/goto.js";
import { describeErrorParams, formatBytes, formatRecentDate } from "../src/logic/format.js";
import { fitReferencePage, zoomForFit, zoomLabel } from "../src/logic/fit.js";
import { MAX_MORE_ITEMS, buildMoreItems, cycle } from "../src/logic/more-items.js";
import { anchoredScrollTop, computeViewportState, mountedPages, scrollTargetFor } from "../src/logic/viewport.js";
import { buildOffsets, indexAtOffset, visibleItems } from "../src/logic/virtual-list.js";
import { extendSelection, focusCell, moveCell, scrollToReveal, selectCell } from "../src/logic/sheet-selection.js";
import { layoutPages, GridMetrics } from "@viewdocs/core/features";
import { DEFAULT_VIEW_SETTINGS } from "@viewdocs/core/features";
import { commandsForPaged } from "../src/logic/screen-commands.js";
import { classNames } from "../src/logic/class-names.js";
import { flattenOutline } from "../src/components/sidebar.js";

/** Walks a folder for source files. */
function sourceFiles(dir: string, out: string[] = []): string[] {
  // Recurse into folders and keep only TypeScript sources
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) sourceFiles(p, out);
    else if (/\.(ts|tsx)$/.test(name)) out.push(p);
  }
  return out;
}

const key = (k: string, mods: Partial<KeyPress> = {}): KeyPress => ({ key: k, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...mods });
const ctx = (o: Partial<KeyContext> = {}): KeyContext => ({ kind: "word", searchOpen: false, typing: false, modal: false, ...o });

describe("i18n", () => {
  it("[F-UI-01] every message key used in the source exists in the English catalogs", () => {
    // Collect t("…") and t(`…`) literals from the UI sources (dynamic keys are listed by their prefix)
    const used = new Set<string>();
    for (const file of sourceFiles(join(import.meta.dirname, "../src"))) {
      const text = readFileSync(file, "utf8");
      for (const m of text.matchAll(/\bt\(\s*"((?:ui|viewer|error|warning)\.[a-z0-9.-]+)"/g)) used.add(m[1] ?? "");
    }
    const missing = [...used].filter((k) => !hasMessage(k));
    expect(missing).toEqual([]);
    expect(used.size).toBeGreaterThan(40);
    // Keys the UI builds dynamically are checked from their parts
    for (const k of ["ui.more.layout-continuous", "ui.more.layout-single", "ui.more.layout-facing", "ui.more.theme-light", "ui.more.theme-dark", "ui.more.paper-light", "ui.more.paper-dark", "ui.more.paper-sepia", "ui.status.mode-continuous", "ui.status.mode-single", "ui.status.mode-facing", "ui.goto.page", "ui.goto.slide", "ui.goto.cell", "ui.goto.cell-placeholder", "ui.page.previous", "ui.slide.next"]) expect(hasMessage(k), k).toBe(true);
    // Every warning code core can report has a message
    for (const code of ["image-skipped", "object-not-drawn", "chart-not-drawn", "part-missing", "sheet-skipped", "pages-truncated", "fonts-substituted", "effect-not-drawn", "feature-not-supported", "repaired", "font-not-loaded"]) expect(hasMessage(`warning.${code}`), code).toBe(true);
    expect(messageKeys().length).toBeGreaterThan(100);
  });

  it("[F-UI-01] fills placeholders and ICU plurals, and shows an unknown key instead of nothing", () => {
    expect(t("viewer.page-of", { page: 3, count: 24 })).toBe("Page 3 of 24");
    expect(t("warning.fonts-substituted", { count: 1 })).toBe("1 font was replaced with similar fonts.");
    expect(t("warning.fonts-substituted", { count: 3 })).toBe("3 fonts were replaced with similar fonts.");
    expect(t("ui.search.count", { current: 3, total: 17 })).toBe("3 of 17");
    // A missing parameter stays visible; an unknown key is returned as is (never a blank label)
    expect(t("ui.thumb.page")).toBe("Page {n}");
    expect(t("ui.no-such-key")).toBe("ui.no-such-key");
  });
});

describe("theme", () => {
  // Scenario: theme
  // Arrange the inputs, act, then assert on what a user or caller can observe
  // Scenario: theme
  it("[F-UI-02] the colour tokens equal the design system's own token export, for both themes", () => {
    // Scenario: the colour tokens equal the design system's own token export, for both themes
    // Arrange the inputs, act, then assert on what a user or caller can observe
    // The design HTML embeds its tokens as JSON; the tokens package must match it value for value
    const html = readFileSync(join(import.meta.dirname, "../../../docs/design/viewdocs-design-system.html"), "utf8");
    const json = JSON.parse(/<script id="tokens-json" type="application\/json">(.*?)<\/script>/s.exec(html)?.[1] ?? "{}") as { color: { tokens: { name: string; value: string | { light: string; dark: string } }[] } };
    expect(json.color.tokens.length).toBeGreaterThan(20);
    for (const token of json.color.tokens) {
      const light = typeof token.value === "string" ? token.value : token.value.light;
      const dark = typeof token.value === "string" ? token.value : token.value.dark;
      expect(COLORS.light[token.name as keyof typeof COLORS.light], `${token.name} light`).toBe(light);
      expect(COLORS.dark[token.name as keyof typeof COLORS.dark], `${token.name} dark`).toBe(dark);
    }
    expect(applyThemeSource()).toBe(true);
  });

  it("[F-UI-02] turns tokens into CSS variables and follows the system theme", () => {
    // Scenario: turns tokens into CSS variables and follows the system theme
    // Arrange the inputs, act, then assert on what a user or caller can observe
    // Scenario: turns tokens into CSS variables and follows the system theme
    const vars = themeVariables("dark");
    expect(vars["--accent"]).toBe("#7DA2FF");
    expect(vars["--topbar-h"]).toBe("52px");
    expect(vars["--control"]).toBe("40px");
    expect(vars["--space-4"]).toBe("16px");
    expect(vars["--radius-pill"]).toBe("999px");
    // Revision 2 of the design system: the new radius, shadow and colour roles reach the stylesheet as variables
    expect(vars["--radius-xl"]).toBe("28px");
    expect(vars["--shadow-card"]).toContain("#12141C0A");
    expect(vars["--action"]).toBe("#ECEEF5");
    expect(vars["--hue-rose"]).toBe("#F26BB2");
    // The gradient names hue tokens in the design's order and positions, so it follows the theme
    expect(vars["--brand-gradient"]).toBe("linear-gradient(110deg,var(--hue-rose) 0%,var(--hue-violet) 45%,var(--hue-sky) 100%)");
    expect(vars["--z-modal"]).toBe("50");
    expect(vars["--font-sans"]).toContain("Inter");
    // Nothing saved yet (first launch): the system decides
    expect(resolveTheme(undefined, true)).toBe("dark");
    expect(resolveTheme(undefined, false)).toBe("light");
    // A saved choice wins over the system, both ways
    expect(resolveTheme("light", true)).toBe("light");
    expect(resolveTheme("dark", false)).toBe("dark");
  });
});

describe("keyboard", () => {
  it("[F-UI-03] maps the design's shortcuts to commands", () => {
    // Scenario: maps the design's shortcuts to commands
    // Arrange the inputs, act, then assert on what a user or caller can observe
    // Scenario: maps the design's shortcuts to commands
    // Ctrl and Cmd are equivalent
    for (const mod of [{ ctrlKey: true }, { metaKey: true }]) {
      expect(commandForKey(key("f", mod), ctx())).toBe("search");
      expect(commandForKey(key("g", mod), ctx())).toBe("goto");
      expect(commandForKey(key("o", mod), ctx())).toBe("open");
      expect(commandForKey(key("=", mod), ctx())).toBe("zoom-in");
      expect(commandForKey(key("-", mod), ctx())).toBe("zoom-out");
      expect(commandForKey(key("0", mod), ctx())).toBe("zoom-actual");
      expect(commandForKey(key("1", mod), ctx())).toBe("fit-width");
      expect(commandForKey(key("2", mod), ctx())).toBe("fit-page");
    }
    expect(commandForKey(key("F4"), ctx())).toBe("toggle-sidebar");
    expect(commandForKey(key("F11"), ctx())).toBe("fullscreen");
    expect(commandForKey(key("PageDown"), ctx())).toBe("next-page");
    expect(commandForKey(key("PageUp"), ctx())).toBe("previous-page");
    expect(commandForKey(key("Home"), ctx())).toBe("first-page");
    expect(commandForKey(key("End"), ctx())).toBe("last-page");
    expect(commandForKey(key("Escape"), ctx())).toBe("escape");
  });

  it("[F-UI-14] tab keys: Ctrl/Cmd+W closes, Ctrl+Tab and Ctrl+PageDown/PageUp switch, Ctrl+T opens a file", () => {
    // Ctrl and Cmd are equivalent for every tab key
    for (const mod of [{ ctrlKey: true }, { metaKey: true }]) {
      expect(commandForKey(key("w", mod), ctx())).toBe("close-tab");
      expect(commandForKey(key("Tab", mod), ctx())).toBe("next-tab");
      expect(commandForKey(key("Tab", { ...mod, shiftKey: true }), ctx())).toBe("previous-tab");
      expect(commandForKey(key("PageDown", mod), ctx())).toBe("next-tab");
      expect(commandForKey(key("PageUp", mod), ctx())).toBe("previous-tab");
      expect(commandForKey(key("t", mod), ctx())).toBe("open");
    }
    // An open dialog still owns the keyboard
    expect(commandForKey(key("w", { ctrlKey: true }), ctx({ modal: true }))).toBeUndefined();
  });

  it("[F-UI-03] slides use arrows, N, G and F5; Word and Excel keep arrows for scrolling", () => {
    // Scenario: slides use arrows, N, G and F5; Word and Excel keep arrows for scrolling
    // Arrange the inputs, act, then assert on what a user or caller can observe
    expect(commandForKey(key("ArrowRight"), ctx({ kind: "slides" }))).toBe("next-page");
    expect(commandForKey(key("ArrowLeft"), ctx({ kind: "slides" }))).toBe("previous-page");
    expect(commandForKey(key("ArrowDown"), ctx({ kind: "word" }))).toBeUndefined();
    expect(commandForKey(key("n"), ctx({ kind: "slides" }))).toBe("toggle-notes");
    expect(commandForKey(key("g"), ctx({ kind: "slides" }))).toBe("toggle-grid");
    expect(commandForKey(key("F5"), ctx({ kind: "slides" }))).toBe("present");
    // Present exists only for PowerPoint; N and G mean nothing in Word
    expect(commandForKey(key("F5"), ctx({ kind: "word" }))).toBeUndefined();
    expect(commandForKey(key("n"), ctx({ kind: "word" }))).toBeUndefined();
  });

  it("[F-UI-03] Ctrl/Cmd+C copies the text selected in a field, and the cell range only when nothing is selected there", () => {
    // Scenario: the formula bar is a field; copying its selection must not be replaced by the grid's TSV copy
    expect(commandForKey(key("c", { ctrlKey: true }), ctx({ kind: "sheet", typing: true, fieldSelection: true }))).toBeUndefined();
    expect(commandForKey(key("c", { metaKey: true }), ctx({ kind: "sheet", typing: true, fieldSelection: true }))).toBeUndefined();
    // A caret without a selection (or focus outside a field) keeps the document copy
    expect(commandForKey(key("c", { ctrlKey: true }), ctx({ kind: "sheet", typing: true, fieldSelection: false }))).toBe("copy");
    expect(commandForKey(key("c", { ctrlKey: true }), ctx({ kind: "sheet" }))).toBe("copy");
    // The rule is only for copy: the other Ctrl shortcuts still work in a field with a selection
    expect(commandForKey(key("f", { ctrlKey: true }), ctx({ typing: true, fieldSelection: true }))).toBe("search");
  });

  it("[F-UI-03] typing in a field and open dialogs keep keys to themselves", () => {
    // Plain keys go to the field; Ctrl shortcuts still work; Escape still closes
    expect(commandForKey(key("n"), ctx({ kind: "slides", typing: true }))).toBeUndefined();
    expect(commandForKey(key("0"), ctx({ typing: true }))).toBeUndefined();
    expect(commandForKey(key("f", { ctrlKey: true }), ctx({ typing: true }))).toBe("search");
    expect(commandForKey(key("Escape"), ctx({ typing: true }))).toBe("escape");
    // A modal swallows everything except Escape
    expect(commandForKey(key("f", { ctrlKey: true }), ctx({ modal: true }))).toBeUndefined();
    expect(commandForKey(key("PageDown"), ctx({ modal: true }))).toBeUndefined();
    expect(commandForKey(key("Escape"), ctx({ modal: true }))).toBe("escape");
    // Enter steps through hits only while the search bar is open
    expect(commandForKey(key("Enter"), ctx({ searchOpen: true }))).toBe("search-next");
    expect(commandForKey(key("Enter", { shiftKey: true }), ctx({ searchOpen: true }))).toBe("search-previous");
    expect(commandForKey(key("Enter"), ctx())).toBeUndefined();
  });

  it("[F-UI-03] the paged command handler drives navigation, zoom, search and Escape in order", () => {
    const calls: string[] = [];
    const record = (name: string) => (...a: unknown[]) => { calls.push([name, ...a].join(":")); };
    const handler = (o: { searchOpen?: boolean; gotoOpen?: boolean } = {}) => commandsForPaged({
      paged: { count: 10, goTo: record("goTo") as (i: number) => void, zoomIn: record("zoomIn"), zoomOut: record("zoomOut"), setZoom: record("setZoom") as (z: number) => void, setFit: record("setFit") as (f: "width" | "page") => void },
      current: 4, searchOpen: o.searchOpen ?? false, gotoOpen: o.gotoOpen ?? false, openSearch: record("openSearch"), closeSearch: record("closeSearch"), openGoto: record("openGoto"), closeGoto: record("closeGoto"),
      toggleSidebar: record("sidebar"), search: { next: record("next"), previous: record("previous") }, fullscreen: record("fullscreen"), canFullscreen: false,
    });
    const run = handler();
    for (const c of ["next-page", "previous-page", "first-page", "last-page", "zoom-in", "zoom-out", "zoom-actual", "fit-width", "fit-page", "search", "goto", "fullscreen"] as const) run(c);
    // Full screen is ignored when the host cannot do it
    expect(calls).toEqual(["goTo:5", "goTo:3", "goTo:0", "goTo:9", "zoomIn", "zoomOut", "setZoom:1", "setFit:width", "setFit:page", "openSearch", "openGoto"]);
    // Escape closes go-to first, then search
    calls.length = 0;
    handler({ gotoOpen: true, searchOpen: true })("escape");
    handler({ searchOpen: true })("escape");
    expect(calls).toEqual(["closeGoto", "closeSearch"]);
  });
});

describe("pager, goto, format, fit", () => {
  // Scenario: pager, goto, format, fit
  // Arrange the inputs, act, then assert on what a user or caller can observe
  // Scenario: pager, goto, format, fit
  // Arrange the inputs, act, then assert on what a user or caller can observe
  it("[F-UI-04] parses page numbers only when they are plain digits inside the document", () => {
    // Scenario: parses page numbers only when they are plain digits inside the document
    // Arrange the inputs, act, then assert on what a user or caller can observe
    expect(parsePageInput("3", 10)).toBe(2);
    expect(parsePageInput(" 10 ", 10)).toBe(9);
    for (const bad of ["0", "11", "", "abc", "-2", "1e3", "3.5", "99999999"]) expect(parsePageInput(bad, 10), bad).toBeUndefined();
    expect(pageInputText(0)).toBe("1");
    expect(clampIndex(-5, 10)).toBe(0);
    expect(clampIndex(99, 10)).toBe(9);
    expect(clampIndex(3, 0)).toBe(0);
  });

  it("[F-UI-04] resolves cell references with and without a sheet name", () => {
    // Scenario: resolves cell references with and without a sheet name
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const sheets = ["Summary", "Budget 2026"];
    expect(resolveCellLocation("D25", sheets, 1)).toEqual({ sheet: 1, row: 24, col: 3 });
    expect(resolveCellLocation("Summary!B3", sheets, 1)).toEqual({ sheet: 0, row: 2, col: 1 });
    expect(resolveCellLocation("summary!a1", sheets, 1)).toEqual({ sheet: 0, row: 0, col: 0 });
    for (const bad of ["", "Nope!A1", "A", "1A", "A0", "hello world"]) expect(resolveCellLocation(bad, sheets, 0), bad).toBeUndefined();
  });

  it("[F-UI-04] formats sizes, dates and error parameters", () => {
    // Scenario: formats sizes, dates and error parameters
    // Arrange the inputs, act, then assert on what a user or caller can observe
    // Scenario: formats sizes, dates and error parameters
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(50 * 1024 * 1024)).toBe("50.0 MB");
    const now = new Date(2026, 10, 4, 15, 0).getTime();
    expect(formatRecentDate(new Date(2026, 10, 4, 9, 0).getTime(), now)).toBe("Today");
    expect(formatRecentDate(new Date(2026, 10, 3, 23, 0).getTime(), now)).toBe("Yesterday");
    expect(formatRecentDate(new Date(2026, 10, 1, 9, 0).getTime(), now)).toMatch(/^[A-Z][a-z]{2}$/);
    expect(formatRecentDate(new Date(2026, 8, 1, 9, 0).getTime(), now)).toBe("Sep 1");
    expect(describeErrorParams({ limit: "maxFileBytes", max: 52428800 })).toEqual({ limit: "maxFileBytes", max: "50.0 MB" });
    expect(describeErrorParams({ limit: "maxPages", max: 100 })).toEqual({ limit: "maxPages", max: 100 });
  });

  it("[F-UI-04] fit modes derive the zoom from the viewport and the user's zoom otherwise", () => {
    const letter = { w: 612, h: 792 };
    const wide = zoomForFit("width", 1, letter, { width: 1000, height: 600 });
    const fitPage = zoomForFit("page", 1, letter, { width: 1000, height: 600 });
    // Fit page is limited by the height, fit width by the width
    expect(wide).toBeGreaterThan(fitPage);
    expect(zoomForFit("none", 1.5, letter, { width: 1000, height: 600 })).toBe(1.5);
    // Nothing to fit to before the viewport is measured
    expect(zoomForFit("width", 1.25, letter, { width: 0, height: 0 })).toBe(1.25);
    expect(zoomForFit("width", 1, undefined, { width: 1000, height: 600 })).toBe(1);
    expect(zoomLabel("none", 1.256, { width: "Fit width", page: "Fit page" })).toBe("126%");
    expect(zoomLabel("page", 1, { width: "Fit width", page: "Fit page" })).toBe("Fit page");
    expect(classNames("a", false, undefined, "b")).toBe("a b");
    // Fit width looks at the widest page so a landscape section never makes the document scroll sideways
    const mixed = [{ w: 612, h: 792 }, { w: 612, h: 792 }, { w: 792, h: 612 }];
    expect(fitReferencePage("width", mixed, 0)).toEqual({ w: 792, h: 612 });
    expect(fitReferencePage("page", mixed, 1)).toEqual({ w: 612, h: 792 });
    expect(fitReferencePage("page", mixed, 99)).toEqual({ w: 792, h: 612 });
    expect(fitReferencePage("width", [], 0)).toBeUndefined();
  });

  it("[F-UI-04] in the two-page layout fit width and fit page fit a whole spread, not one page", () => {
    const pages = [{ w: 612, h: 792 }, { w: 612, h: 792 }, { w: 612, h: 792 }, { w: 792, h: 612 }];
    // Fit width: two slots of the widest page, whichever page is current
    expect(fitReferencePage("width", pages, 0, "facing")).toEqual({ w: 2 * 792, h: 612 });
    // Fit page: the spread being read (indexes: the cover 0 is alone, then 1-2, then the lone last page 3)
    expect(fitReferencePage("page", pages, 0, "facing")).toEqual({ w: 2 * 612, h: 792 });
    expect(fitReferencePage("page", pages, 1, "facing")).toEqual({ w: 2 * 612, h: 792 });
    expect(fitReferencePage("page", pages, 2, "facing")).toEqual({ w: 2 * 612, h: 792 });
    expect(fitReferencePage("page", pages, 3, "facing")).toEqual({ w: 2 * 792, h: 612 });
    // The window gets the spread's width: zoom is about half of the single-page zoom, and the laid-out spread (with its fixed
    // 16 px gap) fits the viewport exactly
    const viewport = { width: 1000, height: 700 };
    const single = zoomForFit("width", 1, fitReferencePage("width", pages, 0), viewport);
    const spread = zoomForFit("width", 1, fitReferencePage("width", pages, 0, "facing"), viewport, 16);
    expect(spread).toBeLessThan(single * 0.6);
    const laid = layoutPages(pages, { zoom: spread, gapCss: 16, viewportWidthCss: viewport.width, mode: "facing", current: 0 });
    expect(laid.widthCss).toBeLessThanOrEqual(viewport.width + 1);
  });
});

describe("More menu", () => {
  // Scenario: More menu
  // Arrange the inputs, act, then assert on what a user or caller can observe
  // Scenario: More menu
  const caps = { "sheet.recalc": "full" } as unknown as Parameters<typeof buildMoreItems>[0]["capabilities"];
  const base = { view: DEFAULT_VIEW_SETTINGS, capabilities: caps, notesOpen: false };

  it("[F-UI-05] never holds more than eight items and has the right ones per format", () => {
    // Scenario: never holds more than eight items and has the right ones per format
    // Arrange the inputs, act, then assert on what a user or caller can observe
    for (const kind of ["word", "sheet", "slides"] as const) expect(buildMoreItems({ ...base, kind }).length).toBeLessThanOrEqual(MAX_MORE_ITEMS);
    const ids = (kind: "word" | "sheet" | "slides") => buildMoreItems({ ...base, kind }).map((i) => i.id);
    expect(ids("word")).toEqual(["layout", "markup", "field-codes", "paper", "status", "theme", "properties", "shortcuts"]);
    expect(ids("sheet")).toEqual(["gridlines", "recalc", "status", "theme", "properties", "shortcuts"]);
    expect(ids("slides")).toEqual(["notes", "slide-grid", "status", "theme", "properties", "shortcuts"]);
  });

  it("[F-UI-05] offers recalculation only where the platform supports it, and cycles short lists", () => {
    // Scenario: offers recalculation only where the platform supports it, and cycles short lists
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const noRecalc = { "sheet.recalc": "none" } as unknown as Parameters<typeof buildMoreItems>[0]["capabilities"];
    expect(buildMoreItems({ ...base, kind: "sheet", capabilities: noRecalc }).some((i) => i.id === "recalc")).toBe(false);
    expect(buildMoreItems({ ...base, kind: "sheet", capabilities: undefined }).some((i) => i.id === "recalc")).toBe(false);
    expect(cycle(["a", "b", "c"], "c")).toBe("a");
    const layout = buildMoreItems({ ...base, kind: "word" })[0];
    expect(layout?.value).toBe("Continuous");
    expect(layout?.action).toEqual({ type: "layout", next: "single" });
    // Nothing that edits, saves, shares or exports is ever offered (design "Principles")
    const labels = (["word", "sheet", "slides"] as const).flatMap((kind) => buildMoreItems({ ...base, kind }).map((i) => i.label.toLowerCase())).join(" ");
    expect(labels).not.toMatch(/save|edit|share|export|download|print|comment/);
  });
});

describe("viewport and lists", () => {
  // Scenario: viewport and lists
  // Arrange the inputs, act, then assert on what a user or caller can observe
  // Scenario: viewport and lists
  // Arrange the inputs, act, then assert on what a user or caller can observe
  // Scenario: viewport and lists
  const sizes = Array.from({ length: 20 }, () => ({ w: 612, h: 792 }));
  const layout = layoutPages(sizes, { zoom: 1, gapCss: 16, viewportWidthCss: 1000, mode: "continuous" });

  it("[F-UI-06] mounts only the pages near the viewport and finds the page being read", () => {
    const state = computeViewportState(layout, 0, 800);
    expect(state.visible?.first).toBe(0);
    expect(state.current).toBe(0);
    const mounted = mountedPages(layout, state.visible);
    expect(mounted.length).toBeLessThan(8);
    expect(mounted[0]).toBe(0);
    // Far down: the early pages are no longer mounted
    const down = computeViewportState(layout, layout.heightCss - 900, 800);
    expect(mountedPages(layout, down.visible)).not.toContain(0);
    expect(down.current).toBe(19);
    // The single-page layout places one page, so only that one is mounted
    const single = layoutPages(sizes, { zoom: 1, gapCss: 16, viewportWidthCss: 1000, mode: "single", current: 7 });
    expect(mountedPages(single, { first: 0, last: 3 })).toEqual([]);
    expect(mountedPages(single, { first: 6, last: 8 })).toEqual([7]);
  });

  it("[F-UI-06] scroll targets and zoom anchoring keep the reader's place", () => {
    // Scenario: scroll targets and zoom anchoring keep the reader's place
    // Arrange the inputs, act, then assert on what a user or caller can observe
    expect(scrollTargetFor(layout, 0, 800, undefined)).toBe(0);
    const top = scrollTargetFor(layout, 3, 800, undefined) ?? 0;
    expect(top).toBeCloseTo((layout.pages[3]?.rect.y ?? 0) - 16);
    expect(scrollTargetFor(layout, 3, 900, 300)).toBeCloseTo((layout.pages[3]?.rect.y ?? 0) + 300 - 300);
    expect(scrollTargetFor(layout, 99, 800, undefined)).toBeUndefined();
    expect(anchoredScrollTop(500, 1000, 2000)).toBe(1000);
    expect(anchoredScrollTop(500, 0, 2000)).toBe(0);
  });

  it("[F-UI-06] finds list items by offset with binary search", () => {
    // Scenario: finds list items by offset with binary search
    // Arrange the inputs, act, then assert on what a user or caller can observe
    // Scenario: finds list items by offset with binary search
    const offsets = buildOffsets([100, 100, 200, 50], 10);
    expect(Array.from(offsets)).toEqual([0, 110, 220, 430, 490]);
    expect(indexAtOffset(offsets, 0)).toBe(0);
    expect(indexAtOffset(offsets, 109)).toBe(0);
    expect(indexAtOffset(offsets, 110)).toBe(1);
    expect(indexAtOffset(offsets, 10_000)).toBe(3);
    expect(visibleItems(offsets, 120, 50, 0)).toEqual({ first: 1, last: 1 });
    expect(visibleItems(offsets, 120, 50, 1)).toEqual({ first: 0, last: 2 });
    expect(visibleItems(new Float64Array(1), 0, 100, 2)).toEqual({ first: 0, last: -1 });
  });

  it("[F-UI-06] flattens the outline to the visible rows and tracks collapsed branches", () => {
    // Scenario: flattens the outline to the visible rows and tracks collapsed branches
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const tree = [
      { title: "A", level: 1, target: { kind: "page" as const, index: 0 }, children: [{ title: "A.1", level: 2, target: { kind: "page" as const, index: 1 }, children: [] }] },
      { title: "B", level: 1, target: { kind: "page" as const, index: 2 }, children: [] },
    ];
    expect(flattenOutline(tree, new Set()).map((r) => [r.title, r.level, r.expandable])).toEqual([["A", 1, true], ["A.1", 2, false], ["B", 1, false]]);
    expect(flattenOutline(tree, new Set(["0"])).map((r) => r.title)).toEqual(["A", "B"]);
  });
});

describe("sheet selection", () => {
  const geometry = { colWidthsCss: new Float32Array(0), rowHeightsCss: new Float32Array(0), defaultColWidthCss: 64, defaultRowHeightCss: 20, hiddenCols: [], hiddenRows: [], freeze: { rows: 1, cols: 0 }, merges: [], showGridlines: true, showHeadings: true, rightToLeft: false, zoom: 1, usedRows: 100, usedCols: 10 };

  it("[F-UI-07] moves within the used area and extends ranges from the anchor in any direction", () => {
    // Scenario: moves within the used area and extends ranges from the anchor in any direction
    // Arrange the inputs, act, then assert on what a user or caller can observe
    // Scenario: moves within the used area and extends ranges from the anchor in any direction
    expect(moveCell({ row: 0, col: 0 }, "ArrowUp", 10, 100, 10)).toEqual({ row: 0, col: 0 });
    expect(moveCell({ row: 0, col: 0 }, "ArrowLeft", 10, 100, 10)).toEqual({ row: 0, col: 0 });
    expect(moveCell({ row: 99, col: 9 }, "ArrowDown", 10, 100, 10)).toEqual({ row: 99, col: 9 });
    expect(moveCell({ row: 5, col: 2 }, "PageDown", 20, 100, 10)).toEqual({ row: 25, col: 2 });
    expect(moveCell({ row: 5, col: 2 }, "End", 20, 100, 10)).toEqual({ row: 5, col: 9 });
    expect(moveCell({ row: 5, col: 2 }, "Home", 20, 100, 10)).toEqual({ row: 5, col: 0 });
    const sel = extendSelection(selectCell({ row: 5, col: 5 }), { row: 2, col: 8 });
    expect(sel.range).toEqual({ firstRow: 2, lastRow: 5, firstCol: 5, lastCol: 8 });
    expect(sel.active).toEqual({ row: 5, col: 5 });
    // The free end of the range is the corner opposite the anchor, so Shift+arrows can grow it in both directions
    expect(focusCell(selectCell({ row: 2, col: 2 }))).toEqual({ row: 2, col: 2 });
    expect(focusCell(sel)).toEqual({ row: 2, col: 8 });
    const grown = extendSelection(sel, moveCell(focusCell(sel), "ArrowDown", 10, 100, 10));
    expect(grown.range).toEqual({ firstRow: 3, lastRow: 5, firstCol: 5, lastCol: 8 });
  });

  it("[F-UI-07] scrolls the least needed to reveal a cell and never scrolls the frozen block", () => {
    const m = new GridMetrics(geometry);
    const view = { width: 400, height: 220 };
    // A cell already inside the body does not move the view
    expect(scrollToReveal(m, { row: 3, col: 1 }, { x: 0, y: 0 }, view)).toEqual({ x: 0, y: 0 });
    // A cell far down scrolls just enough to end at the bottom edge
    const down = scrollToReveal(m, { row: 50, col: 0 }, { x: 0, y: 0 }, view);
    expect(down.y).toBeGreaterThan(0);
    expect(down.x).toBe(0);
    // The frozen header row (row 0) is always in view, so revealing it changes nothing
    expect(scrollToReveal(m, { row: 0, col: 0 }, { x: 0, y: 300 }, view)).toEqual({ x: 0, y: 300 });
  });
});
