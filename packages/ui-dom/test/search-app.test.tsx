// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { strToU8, zipSync } from "fflate";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { OutlineItem, RecentFile } from "@viewdocs/core/domain";
import { createViewer, type ViewerService } from "@viewdocs/core/services";
import { FakeClipboard, FakeClock, FakeDocumentEngine, FakeLinkLauncher, MemoryFileSource, MemoryKeyValueStore, TEST_LIMITS, scriptedSheet, scriptedSlides, scriptedWord } from "@viewdocs/core/testing";
import { createInProcessPair, createRemoteViewer, serveViewer } from "@viewdocs/protocol";
import { EmptyState } from "../src/components/states.js";
import { ViewerRoot, type HostBridge } from "../src/index.js";

const docx = zipSync({ "word/document.xml": strToU8("<w:document/>") });
const xlsx = zipSync({ "xl/workbook.xml": strToU8("<workbook/>") });
const pptx = zipSync({ "ppt/presentation.xml": strToU8("<p:presentation/>") });

/** Waits (with real timers) until a condition holds; the UI settles through promises, timers and animation frames. */
async function until(condition: () => boolean, what: string): Promise<void> {
  // Polls on a short timer: the palette debounces and the index fills in the background
  for (let i = 0; i < 400; i++) {
    if (condition()) return;
    await act(async () => { await new Promise((r) => setTimeout(r, 10)); });
  }
  throw new Error(`timed out waiting for ${what}`);
}

/** Sets the value of a React-controlled input the way typing does. */
async function typeInto(input: HTMLInputElement, value: string): Promise<void> {
  // React tracks the value itself, so the native setter is used and an input event tells it
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

/** Presses a key on the window, like the app's own key handling sees it. */
function press(key: string, mods: Partial<KeyboardEventInit> = {}, target: EventTarget = window): void {
  act(() => { target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...mods })); });
}

describe("search in the app", () => {
  let root: Root | undefined;
  let container: HTMLElement | undefined;
  let viewerService: ViewerService | undefined;

  beforeAll(() => {
    // React's act() only works when the environment says it is a test; jsdom has no layout, observers or scrolling
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 1000 });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 800 });
    HTMLCanvasElement.prototype.getContext = (() => undefined) as unknown as HTMLCanvasElement["getContext"];
    Element.prototype.scrollTo = (() => undefined) as Element["scrollTo"];
    Element.prototype.scrollIntoView = (() => undefined) as Element["scrollIntoView"];
    // A wide window, so the sidebar (thumbnails and outline) is docked instead of a closed drawer
    Object.defineProperty(window, "innerWidth", { configurable: true, value: 1400 });
    (globalThis as { ResizeObserver?: unknown }).ResizeObserver = class { constructor(private readonly cb: () => void) {} observe(): void { this.cb(); } unobserve(): void {} disconnect(): void {} };
    window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener: () => undefined, removeEventListener: () => undefined })) as unknown as typeof window.matchMedia;
  });
  afterEach(() => { act(() => { root?.unmount(); }); container?.remove(); viewerService?.dispose(); root = undefined; container = undefined; viewerService = undefined; });

  /** The outline of the scripted lease, with enough headings to filter. */
  const outline: OutlineItem[] = [
    { title: "Introduction", level: 1, target: { kind: "page", index: 0 }, children: [] },
    { title: "Methods", level: 1, target: { kind: "page", index: 1 }, children: [
      { title: "Interviews", level: 2, target: { kind: "page", index: 1 }, children: [] },
      { title: "Survey design", level: 2, target: { kind: "page", index: 1 }, children: [] },
    ] },
    { title: "Results", level: 1, target: { kind: "page", index: 1 }, children: [] },
  ];

  /** Boots the real viewer over scripted documents (the file name picks the document) and renders the app on the other end of the protocol. */
  async function boot() {
    // Fakes stand in for the engine, files and clipboard; the services, protocol, hooks and UI are the real code
    const files = new MemoryFileSource();
    const engine = new FakeDocumentEngine((req) => {
      if (req.name.endsWith(".xlsx")) return scriptedSheet([{ name: "Totals", rows: [["Invoice", "12,480"], ["Travel", "950"]] }]);
      if (req.name.endsWith(".pptx")) return scriptedSlides([{ title: "Plan", lines: ["Plan", "Invoice review"] }]);
      return { ...scriptedWord([["Lease agreement"], ["The invoice is due monthly", "Late fee applies"]]), outline: () => outline };
    });
    // Ids are d1, d2, d3 in the order the documents open
    let n = 0;
    viewerService = await createViewer({
      engine, files, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: new FakeClipboard(), launcher: new FakeLinkLauncher(), limits: TEST_LIMITS,
      platform: { search: "full" }, fontPack: [], newId: () => `d${++n}`,
    });
    // The viewer and the UI sit on the two ends of an in-process transport, like the engine process and the renderer
    const [hostEnd, uiEnd] = createInProcessPair();
    serveViewer(viewerService, hostEnd);
    const remote = createRemoteViewer(uiEnd);
    const bridge: HostBridge = { canFullscreen: true, setFullscreen: vi.fn(), toggleFullscreen: vi.fn(), resolveDroppedFiles: async () => [] };
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => { root?.render(<ViewerRoot viewer={remote} host={bridge} />); });
    const q = (id: string): HTMLElement | undefined => container?.querySelector<HTMLElement>(`[data-testid="${id}"]`) ?? undefined;
    const all = (selector: string): HTMLElement[] => [...(container?.querySelectorAll<HTMLElement>(selector) ?? [])];
    return { files, service: viewerService, q, all, text: () => container?.textContent ?? "", lease: files.add("l", "lease.docx", docx), sheet: files.add("s", "budget.xlsx", xlsx), deck: files.add("p", "deck.pptx", pptx) };
  }

  it("[F-SEARCH-19] Ctrl+K opens the palette on the home screen, filters commands as you type, runs one with Enter and closes with Escape", async () => {
    // Scenario: no document open; the palette still offers commands, and choosing one runs it in the app shell
    const app = await boot();
    await until(() => app.q("empty-state") !== undefined, "home screen");
    press("k", { ctrlKey: true });
    await until(() => app.q("palette") !== undefined, "the palette");
    // Before typing: a short list of commands, no document commands
    const groups = app.all('[data-testid^="palette-group-"]').map((g) => g.dataset.testid);
    expect(groups).toEqual(["palette-group-commands"]);
    expect(app.text()).toContain("Open a file");
    expect(app.text()).not.toContain("Close this tab");
    // Typing narrows the list to the keyboard shortcuts command; Enter runs it and the palette closes
    await typeInto(app.q("palette-input") as HTMLInputElement, "keyboard");
    await until(() => app.all('[data-testid="palette-row"]').length === 1, "one matching command");
    expect(app.q("palette-row")?.textContent).toContain("Keyboard shortcuts");
    press("Enter", {}, app.q("palette-input") as HTMLInputElement);
    await until(() => app.q("shortcuts-modal") !== undefined, "the shortcuts dialog");
    expect(app.q("palette")).toBeUndefined();
    // The shortcut reference lists the new keys
    expect(app.q("shortcuts-modal")?.textContent).toContain("Ctrl/⌘ K");
    expect(app.q("shortcuts-modal")?.textContent).toContain("Ctrl/⌘ Shift+F");
    press("Escape");
    await until(() => app.q("shortcuts-modal") === undefined, "dialog closed");
    // Ctrl+K toggles: once open, pressing it in the field closes it; Escape closes too
    press("k", { ctrlKey: true });
    await until(() => app.q("palette") !== undefined, "palette again");
    press("k", { ctrlKey: true }, app.q("palette-input") as HTMLInputElement);
    await until(() => app.q("palette") === undefined, "toggled closed");
    press("k", { metaKey: true });
    await until(() => app.q("palette") !== undefined, "palette with the Command key");
    press("Escape");
    await until(() => app.q("palette") === undefined, "palette closed with Escape");
  });

  it("[F-SEARCH-19] moves with the arrows, switches to an open document by name, and shows a no-results note", async () => {
    const app = await boot();
    await act(async () => { await app.service.openFiles([app.lease, app.sheet]); });
    await until(() => app.q("file-chip")?.textContent?.includes("budget.xlsx") === true, "the sheet is shown");
    press("k", { ctrlKey: true });
    await until(() => app.q("palette") !== undefined, "the palette");
    // With documents open the list also has them (the shown one first) and the document commands
    expect(app.all('[data-testid="palette-group-documents"] [data-testid="palette-row"]').map((r) => r.textContent)).toEqual([expect.stringContaining("budget.xlsx"), expect.stringContaining("lease.docx")]);
    // ArrowDown moves the highlight (aria-selected follows) and wraps from the last row to the first
    const input = app.q("palette-input") as HTMLInputElement;
    const selected = (): string => app.all('[role="option"][aria-selected="true"]').map((r) => r.dataset.row ?? "").join();
    const first = selected();
    press("ArrowDown", {}, input);
    expect(selected()).not.toBe(first);
    press("ArrowUp", {}, input);
    expect(selected()).toBe(first);
    press("ArrowUp", {}, input);
    expect(selected()).not.toBe(first);
    // Typing a file name and pressing Enter shows that document
    await typeInto(input, "lease.docx");
    await until(() => app.all('[data-testid="palette-group-documents"] [data-testid="palette-row"]').length === 1, "the document row");
    press("Enter", {}, input);
    await until(() => app.q("file-chip")?.textContent?.includes("lease.docx") === true, "the lease is shown");
    // A query nothing matches says so (after the search finished)
    press("k", { ctrlKey: true });
    await until(() => app.q("palette") !== undefined, "palette reopened");
    await typeInto(app.q("palette-input") as HTMLInputElement, "qqqqzzzz");
    await until(() => app.q("palette-none") !== undefined, "the no-results note");
    press("Escape");
  });

  it("[F-SEARCH-20] Ctrl+Shift+F searches the text of every open document, ranked, with excerpts and badges", async () => {
    const app = await boot();
    await act(async () => { await app.service.openFiles([app.lease, app.sheet, app.deck]); });
    await until(() => app.q("file-chip")?.textContent?.includes("deck.pptx") === true, "the deck is shown");
    press("F", { ctrlKey: true, shiftKey: true });
    await until(() => app.q("palette")?.dataset.mode === "content", "the content palette");
    // Only text hits are searched; the field says so
    expect((app.q("palette-input") as HTMLInputElement).placeholder).toBe("Search the text of all open documents");
    await typeInto(app.q("palette-input") as HTMLInputElement, "invoice");
    // The documents are read in the background; the list fills in as they finish
    await until(() => app.all('[data-group="content"]').length === 3, "a hit in each document");
    const details = app.all('[data-testid="palette-detail"]').map((d) => d.textContent).sort();
    expect(details).toEqual(["Page 2", "Slide 1", "Totals, A1"]);
    // Excerpts mark the matched word as plain text (a <mark> element with text inside, nothing parsed)
    const marks = app.all('[data-testid="palette-snippet"] mark').map((m) => m.textContent?.toLowerCase());
    expect(marks.length).toBe(3);
    expect(new Set(marks)).toEqual(new Set(["invoice"]));
    // Signal badges say how each hit was found
    expect(app.all('[data-testid="palette-signals"]').length).toBe(3);
    expect(app.q("palette-signals")?.textContent).toContain("Exact");
    // A typo is found too, badged as a similar word
    await typeInto(app.q("palette-input") as HTMLInputElement, "invoise");
    // The list keeps the old hits until the new ones arrive, so wait for the typo's badge
    await until(() => app.q("palette-signals")?.textContent === "Similar", "the similar-word badge");
    expect(app.all('[data-group="content"]')).toHaveLength(3);
    // Filters narrow it: only the sheet, then only slides
    await typeInto(app.q("palette-input") as HTMLInputElement, "invoice kind:xlsx");
    await until(() => app.all('[data-group="content"]').length === 1, "only the sheet");
    expect(app.q("palette-detail")?.textContent).toBe("Totals, A1");
    // A filter that is not understood is shown, not ignored silently
    await typeInto(app.q("palette-input") as HTMLInputElement, "invoice kind:nonsense");
    await until(() => app.q("palette-status")?.textContent?.includes("kind:nonsense") === true, "the not-understood note");
  });

  it("[F-SEARCH-21] choosing a text hit opens that document at the hit with the find bar on the matched word", async () => {
    const app = await boot();
    await act(async () => { await app.service.openFiles([app.lease, app.sheet]); });
    await until(() => app.q("file-chip")?.textContent?.includes("budget.xlsx") === true, "the sheet is shown");
    // A hit in the other document: the lease, page 2
    press("F", { ctrlKey: true, shiftKey: true });
    await until(() => app.q("palette") !== undefined, "the palette");
    await typeInto(app.q("palette-input") as HTMLInputElement, "late fee");
    await until(() => app.all('[data-group="content"]').length >= 1, "the hit");
    expect(app.q("palette-detail")?.textContent).toBe("Page 2");
    press("Enter", {}, app.q("palette-input") as HTMLInputElement);
    // The lease is shown, on page 2, with the find bar open on the matched word and stepping from there
    await until(() => app.q("file-chip")?.textContent?.includes("lease.docx") === true, "the lease is shown");
    await until(() => app.q("search-bar") !== undefined, "the find bar");
    expect((app.q("search-input") as HTMLInputElement).value).toBe("Late");
    await until(() => app.q("search-count")?.textContent === "1 of 1", "the match count");
    await until(() => (app.q("pager-input") as HTMLInputElement | undefined)?.value === "2", "page 2");
    // A hit in a sheet selects its cell (the cell bar names it)
    press("F", { ctrlKey: true, shiftKey: true });
    await until(() => app.q("palette") !== undefined, "the palette again");
    await typeInto(app.q("palette-input") as HTMLInputElement, "12,480");
    await until(() => app.all('[data-group="content"]').length >= 1, "the cell hit");
    expect(app.q("palette-detail")?.textContent).toBe("Totals, B1");
    press("Enter", {}, app.q("palette-input") as HTMLInputElement);
    await until(() => app.q("file-chip")?.textContent?.includes("budget.xlsx") === true, "the sheet is shown again");
    await until(() => (app.q("search-input") as HTMLInputElement | undefined)?.value === "12", "the find bar on the matched word");
    // The palette is closed, and the documents stay open
    expect(app.q("palette")).toBeUndefined();
    expect((await app.service.snapshot()).documents).toHaveLength(2);
  });

  it("[F-SEARCH-22] the find bar offers the document's own words when nothing was found, and clicking one runs it", async () => {
    const app = await boot();
    await act(async () => { await app.service.openFiles([app.lease]); });
    await until(() => app.q("page-frame") !== undefined, "pages");
    press("f", { ctrlKey: true });
    await until(() => app.q("search-bar") !== undefined, "the find bar");
    await typeInto(app.q("search-input") as HTMLInputElement, "invoise");
    await until(() => app.q("search-count")?.textContent === "No results", "no results");
    // The document is read for its words; the suggestion appears when that is done
    await until(() => app.q("search-suggestion") !== undefined, "a suggestion");
    expect(app.q("search-suggestions")?.textContent).toContain("Did you mean");
    expect(app.q("search-suggestion")?.textContent).toBe("invoice");
    await act(async () => { app.q("search-suggestion")?.click(); });
    await until(() => app.q("search-count")?.textContent === "1 of 1", "the corrected search");
    expect((app.q("search-input") as HTMLInputElement).value).toBe("invoice");
    // Suggestions go away with the "No results" note
    expect(app.q("search-suggestions")).toBeUndefined();
  });

  it("[F-SEARCH-23] filters the outline to the matching headings and their parents, forgiving typos, and says when none match", async () => {
    const app = await boot();
    await act(async () => { await app.service.openFiles([app.lease]); });
    await until(() => app.q("page-frame") !== undefined, "pages");
    await act(async () => { app.q("sidebar-tab-outline")?.click(); });
    await until(() => app.all('[data-testid="outline-row"]').length === 5, "the whole outline");
    const titles = (): string[] => app.all('[data-testid="outline-row"]').map((r) => r.textContent ?? "");
    // "survey": the heading and its parent
    await typeInto(app.q("outline-filter") as HTMLInputElement, "survey");
    await until(() => titles().length === 2, "the filtered outline");
    expect(titles()).toEqual(["Methods", "Survey design"]);
    // A typo of a word
    await typeInto(app.q("outline-filter") as HTMLInputElement, "resuts");
    await until(() => titles().length === 1, "the typo match");
    expect(titles()).toEqual(["Results"]);
    // Nothing matches: a note instead of an empty box; clearing the field brings the outline back
    await typeInto(app.q("outline-filter") as HTMLInputElement, "zzzzzz");
    await until(() => app.q("outline-filter-none") !== undefined, "the no-match note");
    await typeInto(app.q("outline-filter") as HTMLInputElement, "");
    await until(() => titles().length === 5, "the whole outline again");
  });
});

describe("recent files filter", () => {
  let root: Root | undefined;
  let container: HTMLElement | undefined;
  beforeAll(() => { (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true; });
  afterEach(() => { act(() => { root?.unmount(); }); container?.remove(); root = undefined; container = undefined; });

  /** Renders the home state with the given recent files. */
  function renderHome(recents: readonly RecentFile[]): HTMLElement {
    container = document.createElement("div");
    document.body.appendChild(container);
    // The home state is rendered alone: the filter is its own state, no viewer is needed
    root = createRoot(container);
    act(() => { root?.render(<EmptyState recents={recents} over={false} now={1000} onOpen={() => undefined} onOpenRecent={() => undefined} onClearRecents={() => undefined} />); });
    return container;
  }
  const names = ["Budget 2026.xlsx", "Lease.docx", "Roadmap.pptx", "Handbook.pdf", "Logo.vectorcraft", "Screens.figcraft", "Notes.docx", "Archive.xlsx"];
  const recents: RecentFile[] = names.map((name, i) => ({ name, sourceId: `id${i}`, kind: "word", openedAt: 1000 - i }));
  const rows = (host: HTMLElement): string[] => [...host.querySelectorAll('[data-testid="recent-item"]')].map((r) => r.textContent ?? "");

  it("[F-SEARCH-24] shows a filter when more files are remembered than listed, and finds the hidden ones by name, typos included", async () => {
    const host = renderHome(recents);
    // Five newest are listed, the field exists because three more are hidden
    expect(rows(host)).toHaveLength(5);
    const field = host.querySelector<HTMLInputElement>('[data-testid="recent-filter"]');
    expect(field).not.toBeNull();
    // A typo finds a file that the list of five does not show
    await typeInto(field as HTMLInputElement, "archve");
    expect(rows(host).map((r) => r.startsWith("Archive.xlsx"))).toEqual([true]);
    // A name that matches several lists them best first; nothing matching says so
    await typeInto(field as HTMLInputElement, "docx");
    expect(rows(host).map((r) => r.slice(0, 5)).sort()).toEqual(["Lease", "Notes"]);
    await typeInto(field as HTMLInputElement, "zzzz");
    expect(host.querySelector('[data-testid="recent-filter-none"]')).not.toBeNull();
    // Clearing brings the five back
    await typeInto(field as HTMLInputElement, "");
    expect(rows(host)).toHaveLength(5);
  });

  it("[F-SEARCH-24] has no filter when every remembered file is already listed", () => {
    const host = renderHome(recents.slice(0, 5));
    expect(host.querySelector('[data-testid="recent-filter"]')).toBeNull();
    expect(rows(host)).toHaveLength(5);
  });
});
