// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { strToU8, zipSync } from "fflate";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { createViewer, type ViewerService } from "@viewdocs/core/services";
import { FakeClipboard, FakeClock, FakeDocumentEngine, FakeLinkLauncher, MemoryFileSource, MemoryKeyValueStore, TEST_LIMITS, fakeSheet, fakeSlides, fakeWord, passwordProtected } from "@viewdocs/core/testing";
import { CorruptDocumentError } from "@viewdocs/core/errors";
import { createInProcessPair, createRemoteViewer, serveViewer } from "@viewdocs/protocol";
import { ViewerRoot, type HostBridge } from "../src/index.js";

const docx = zipSync({ "word/document.xml": strToU8("<w:document/>") });
const xlsx = zipSync({ "xl/workbook.xml": strToU8("<workbook/>") });
const pptx = zipSync({ "ppt/presentation.xml": strToU8("<p:presentation/>") });

/** Waits (with real timers) until a condition holds; the UI updates through promises and animation frames. */
async function until(condition: () => boolean, what: string): Promise<void> {
  // Polls on a short timer: the UI settles through promises and animation frames, not synchronously
  for (let i = 0; i < 300; i++) {
    if (condition()) return;
    await act(async () => { await new Promise((r) => setTimeout(r, 10)); });
  }
  throw new Error(`timed out waiting for ${what}`);
}

describe("ViewerApp over the protocol", () => {
  // Scenario: ViewerApp over the protocol
  // Arrange the inputs, act, then assert on what a user or caller can observe
  // Scenario: ViewerApp over the protocol
  // Arrange the inputs, act, then assert on what a user or caller can observe
  // Scenario: ViewerApp over the protocol
  // Arrange the inputs, act, then assert on what a user or caller can observe
  let root: Root | undefined;
  let container: HTMLElement | undefined;
  let viewerService: ViewerService | undefined;

  beforeAll(() => {
    // React's act() only works when the environment says it is a test
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    // jsdom has no layout: give elements a size, and stub the observers and media queries the UI uses
    Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 1000 });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 800 });
    HTMLCanvasElement.prototype.getContext = (() => undefined) as unknown as HTMLCanvasElement["getContext"];
    Element.prototype.scrollTo = (() => undefined) as Element["scrollTo"];
    (globalThis as { ResizeObserver?: unknown }).ResizeObserver = class { constructor(private readonly cb: () => void) {} observe(): void { this.cb(); } unobserve(): void {} disconnect(): void {} };
    window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener: () => undefined, removeEventListener: () => undefined })) as unknown as typeof window.matchMedia;
  });
  afterEach(() => { act(() => { root?.unmount(); }); container?.remove(); viewerService?.dispose(); root = undefined; container = undefined; viewerService = undefined; stubSystemScheme(false); });

  /** Boots a real core viewer over fakes, serves it over an in-process transport, and renders the app on the other end. */
  async function boot(make?: ConstructorParameters<typeof FakeDocumentEngine>[0], host?: Partial<HostBridge>, savedSettings?: string) {
    // The viewer and the UI sit on the two ends of an in-process transport, like the renderer and the engine process
    // Fakes stand in for the engine, files and clipboard; everything else is the real core and protocol code
    // The viewer and the UI sit on the two ends of an in-process transport, like the renderer and the engine process
    const files = new MemoryFileSource();
    const engine = new FakeDocumentEngine(make ?? ((req) => (req.name.endsWith(".xlsx") ? fakeSheet() : req.name.endsWith(".pptx") ? fakeSlides() : fakeWord())));
    let n = 0;
    // An earlier session's settings document, when a test needs one
    const store = new MemoryKeyValueStore();
    if (savedSettings !== undefined) store.set("settings.json", savedSettings);
    viewerService = await createViewer({ engine, files, store, clock: new FakeClock(), clipboard: new FakeClipboard(), launcher: new FakeLinkLauncher(), limits: TEST_LIMITS, platform: { "sheet.recalc": "full" }, fontPack: [], newId: () => `d${++n}` });
    const [hostEnd, uiEnd] = createInProcessPair();
    serveViewer(viewerService, hostEnd);
    const remote = createRemoteViewer(uiEnd);
    const bridge: HostBridge = { canFullscreen: true, setFullscreen: vi.fn(), toggleFullscreen: vi.fn(), resolveDroppedFiles: async () => [], ...host };
    container = document.createElement("div");
    container.id = "root";
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => { root?.render(<ViewerRoot viewer={remote} host={bridge} />); });
    return { files, service: viewerService, remote, bridge, q: (id: string) => container?.querySelector(`[data-testid="${id}"]`) ?? undefined, text: () => container?.textContent ?? "" };
  }

  it("[F-UI-12] starts on the home screen and shows a Word document with its pager, status bar and page frames", async () => {
    // Scenario: starts on the home screen and shows a Word document with its pager, status bar and page frames
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const app = await boot();
    await until(() => app.q("empty-state") !== undefined, "home screen");
    expect(app.text()).toContain("Drop a file here");
    const file = app.files.add("w", "Contract.docx", docx);
    await act(async () => { await app.service.openFiles([file]); });
    await until(() => app.q("file-chip") !== undefined, "document screen");
    expect(app.q("file-chip")?.textContent).toContain("Contract.docx");
    expect(app.q("file-chip")?.textContent).toContain("View only");
    await until(() => app.q("page-frame") !== undefined, "page frames");
    expect((app.q("pager-input") as HTMLInputElement).value).toBe("1");
    expect(app.q("status-left")?.textContent).toBe("Page 1 of 3");
    expect(app.text()).toContain("/ 3");
    // Window title and theme follow the snapshot (the host sets the title through its bridge)
    expect(document.documentElement.dataset.theme).toBe("light");
  });

  it("[F-UI-12] Ctrl+F opens the search bar and a query finds the match", async () => {
    // Scenario: Ctrl+F opens the search bar and a query finds the match
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const app = await boot();
    const file = app.files.add("w", "a.docx", docx);
    await act(async () => { await app.service.openFiles([file]); });
    await until(() => app.q("page-frame") !== undefined, "pages");
    act(() => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "f", ctrlKey: true, bubbles: true })); });
    await until(() => app.q("search-bar") !== undefined, "search bar");
    const input = app.q("search-input") as HTMLInputElement;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(input, "hello");
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await until(() => app.q("search-count")?.textContent === "1 of 1", "the match count");
    // Escape closes the bar
    act(() => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
    await until(() => app.q("search-bar") === undefined, "search closed");
  });

  it("[F-UI-12] a password-protected file shows the dialog, reports a wrong password, and opens with the right one", async () => {
    // Scenario: a password-protected file shows the dialog, reports a wrong password, and opens with the right one
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const app = await boot(passwordProtected("pw"));
    const file = app.files.add("w", "Secret.docx", docx);
    // The open waits on the dialog, so it is started without awaiting it (and outside act, which would wait for it too)
    const opening = app.service.openFiles([file]);
    await until(() => app.q("password-modal") !== undefined, "password dialog");
    const answer = async (value: string) => {
      const input = app.q("password-input") as HTMLInputElement;
      await act(async () => { Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(input, value); input.dispatchEvent(new Event("input", { bubbles: true })); });
      await act(async () => { (app.q("password-open") as HTMLButtonElement).click(); });
    };
    await answer("wrong");
    await until(() => app.q("password-wrong") !== undefined, "wrong password message");
    await answer("pw");
    await until(() => app.q("file-chip") !== undefined, "document after the right password");
    await opening;
    expect(app.q("password-modal")).toBeUndefined();
  });

  it("[F-UI-12] a damaged file shows the error state with a retry that opens it again", async () => {
    // Scenario: a damaged file shows the error state with a retry that opens it again
    // Arrange the inputs, act, then assert on what a user or caller can observe
    // Scenario: a damaged file shows the error state with a retry that opens it again
    let broken = true;
    const app = await boot(() => { if (broken) throw new CorruptDocumentError("bad"); return fakeWord(); });
    const file = app.files.add("w", "Broken.docx", docx);
    await act(async () => { await app.service.openFiles([file]); });
    await until(() => app.q("error-state") !== undefined, "error state");
    expect(app.q("error-state")?.textContent).toContain("This file can't be opened.");
    broken = false;
    await act(async () => { (app.q("error-retry") as HTMLButtonElement).click(); });
    await until(() => app.q("file-chip") !== undefined, "document after retry");
  });

  it("[F-UI-12] a sheet shows the cell bar, the tabs (hidden ones marked) and no pager", async () => {
    // Scenario: a sheet shows the cell bar, the tabs (hidden ones marked) and no pager
    // Arrange the inputs, act, then assert on what a user or caller can observe
    // Scenario: a sheet shows the cell bar, the tabs (hidden ones marked) and no pager
    const app = await boot();
    const file = app.files.add("s", "Budget.xlsx", xlsx);
    await act(async () => { await app.service.openFiles([file]); });
    await until(() => app.q("sheet-tabs") !== undefined, "sheet tabs");
    expect(app.q("cell-address")?.textContent?.trim()).toBe("A1");
    expect(app.q("pager-input")).toBeUndefined();
    const tabs = Array.from(container?.querySelectorAll('[data-testid="sheet-tab"]') ?? []);
    expect(tabs.map((t) => t.textContent)).toEqual(["Summary", "Archive"]);
    expect(tabs[1]?.className).toContain("is-hidden");
    expect(app.q("viewer-shell")).toBeDefined();
  });

  it("[F-UI-12] a presentation shows slide status and Present, and the show opens and closes with Escape", async () => {
    // Scenario: a presentation shows slide status and Present, and the show opens and closes with Escape
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const app = await boot();
    const file = app.files.add("p", "Deck.pptx", pptx);
    await act(async () => { await app.service.openFiles([file]); });
    await until(() => app.q("present-button") !== undefined, "present button");
    expect(app.q("status-left")?.textContent).toBe("Slide 1 of 4");
    await act(async () => { (app.q("present-button") as HTMLButtonElement).click(); });
    await until(() => app.q("slideshow") !== undefined, "slide show");
    expect(app.q("show-count")?.textContent).toBe("1 / 4");
    // Full screen is requested for the show and released after it
    expect(app.bridge.setFullscreen).toHaveBeenCalledWith(true);
    await act(async () => { app.q("show-exit")?.dispatchEvent(new MouseEvent("click", { bubbles: true })); });
    await until(() => app.q("slideshow") === undefined, "show closed");
    expect(app.bridge.setFullscreen).toHaveBeenLastCalledWith(false);
  });

  it("[F-UI-12] changing the theme preference through More updates the document theme", async () => {
    // Scenario: changing the theme preference through More updates the document theme
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const app = await boot();
    const file = app.files.add("w", "a.docx", docx);
    await act(async () => { await app.service.openFiles([file]); });
    await until(() => app.q("more-button") !== undefined, "top bar");
    await act(async () => { await app.remote.updateView({ appTheme: "dark" }); });
    await until(() => document.documentElement.dataset.theme === "dark", "dark theme");
    // Colours are CSS variables from the design tokens
    expect(document.documentElement.style.getPropertyValue("--topbar")).toBe("#171A22");
    // The brand gradient is set on the same element as the hues it names, so it follows the theme
    expect(document.documentElement.style.getPropertyValue("--brand-gradient")).toContain("var(--hue-rose)");
  });

  /** Makes the system say dark or light, and returns a function that changes it later the way the OS does (listeners hear it). */
  function stubSystemScheme(dark: boolean): (dark: boolean) => void {
    // The listeners the app registered on the media query, so a test can fire the change event itself
    const listeners = new Set<(event: MediaQueryListEvent) => void>();
    // Every query answers with the given scheme; listeners are kept so the change event can be fired later
    window.matchMedia = ((query: string) => ({
      matches: dark, media: query,
      addEventListener: (_type: string, fn: (event: MediaQueryListEvent) => void) => { listeners.add(fn); },
      removeEventListener: (_type: string, fn: (event: MediaQueryListEvent) => void) => { listeners.delete(fn); },
    })) as unknown as typeof window.matchMedia;
    // The returned function is the OS changing its mind: tell every listener the new answer
    return (next) => { for (const fn of listeners) fn({ matches: next } as MediaQueryListEvent); };
  }

  /** The theme the engine has saved (undefined until the first launch has saved one). */
  async function savedTheme(app: { readonly remote: { snapshot(): Promise<{ readonly view: { readonly appTheme?: string } }> } }): Promise<string | undefined> {
    return (await app.remote.snapshot()).view.appTheme;
  }

  it("[F-UI-12] on the first launch the system picks the theme once; the app saves it and a later system change does not move it", async () => {
    // Arrange: a dark system and no saved settings, so this is a first launch
    const changeSystem = stubSystemScheme(true);
    const app = await boot();
    // Act: the app shows the system's theme at once and saves it
    await until(() => document.documentElement.dataset.theme === "dark", "dark theme from the system");
    for (let i = 0; i < 300 && (await savedTheme(app)) === undefined; i++) await act(async () => { await new Promise((r) => setTimeout(r, 10)); });
    expect(await savedTheme(app)).toBe("dark");
    // Assert: the system turns light, but the saved choice stays
    await act(async () => { changeSystem(false); });
    await act(async () => { await new Promise((r) => setTimeout(r, 50)); });
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(await savedTheme(app)).toBe("dark");
    // Only the user changes it from here on
    await act(async () => { await app.remote.updateView({ appTheme: "light" }); });
    await until(() => document.documentElement.dataset.theme === "light", "light theme after the user's choice");
  });

  it("[F-UI-12] a saved theme wins over the system and is not rewritten; a file from the Auto days counts as not chosen", async () => {
    // Arrange: a dark system, but the user had chosen light
    stubSystemScheme(true);
    const app = await boot(undefined, undefined, JSON.stringify({ view: { appTheme: "light" } }));
    // Assert: light is shown once the saved settings arrive, stays, and nothing was saved over it
    await until(() => document.documentElement.dataset.theme === "light", "the saved light theme");
    await act(async () => { await new Promise((r) => setTimeout(r, 50)); });
    expect(document.documentElement.dataset.theme).toBe("light");
    expect(await savedTheme(app)).toBe("light");
  });

  it("[F-UI-12] settings saved while Auto existed (\"system\") get the system's theme once and are then saved as a real choice", async () => {
    // Arrange: the retired "system" value and a dark system
    stubSystemScheme(true);
    const app = await boot(undefined, undefined, JSON.stringify({ view: { appTheme: "system" } }));
    // Act and assert: it reads as not chosen, so the system decides and the result is saved
    await until(() => document.documentElement.dataset.theme === "dark", "dark theme from the system");
    for (let i = 0; i < 300 && (await savedTheme(app)) === undefined; i++) await act(async () => { await new Promise((r) => setTimeout(r, 10)); });
    expect(await savedTheme(app)).toBe("dark");
  });

  it("[F-UI-12] dropped files are resolved by the host and opened", async () => {
    // Scenario: dropped files are resolved by the host and opened
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const files = new MemoryFileSource();
    const dropped = files.add("w", "Dropped.docx", docx);
    const app = await boot(undefined, { resolveDroppedFiles: async () => [dropped] });
    // The drop target is the app root; files are resolved by the host, which keeps the paths
    app.files.add("w", "Dropped.docx", docx);
    await until(() => app.q("empty-state") !== undefined, "home");
    const event = new Event("drop", { bubbles: true, cancelable: true }) as Event & { dataTransfer?: unknown };
    event.dataTransfer = { files: [new File(["x"], "Dropped.docx")], types: ["Files"] };
    await act(async () => { app.q("app")?.dispatchEvent(event); });
    await until(() => app.q("file-chip") !== undefined, "dropped document");
    expect(app.q("file-chip")?.textContent).toContain("Dropped.docx");
  });

  it("[F-UI-14] every open document is a tab; clicking switches, x closes, and + opens the file picker", async () => {
    // Two documents are open; the strip lists both and marks the last-opened one active
    const app = await boot();
    const a = app.files.add("w", "Alpha.docx", docx);
    const b = app.files.add("s", "Beta.xlsx", xlsx);
    await act(async () => { await app.service.openFiles([a, b]); });
    await until(() => app.q("tab-strip") !== undefined && container?.querySelectorAll('[data-testid="doc-tab"]').length === 2, "two tabs");
    const tabs = (): Element[] => Array.from(container?.querySelectorAll('[data-testid="doc-tab"]') ?? []);
    expect(tabs().map((t) => t.getAttribute("data-active"))).toEqual(["false", "true"]);
    // Clicking the first tab switches the document shown in the file chip
    await act(async () => { (container?.querySelectorAll('[data-testid="doc-tab-select"]')[0] as HTMLElement).click(); });
    await until(() => app.q("file-chip")?.textContent?.includes("Alpha.docx") === true, "switch to Alpha");
    // The + button asks the host to show the picker (the memory file source records the request)
    const pick = vi.spyOn(app.service, "pickAndOpen");
    await act(async () => { (app.q("tab-add") as HTMLElement).click(); });
    // The host starts a request one turn of the event loop after it arrives (cancels are read first), so wait for it
    await until(() => pick.mock.calls.length > 0, "the picker request");
    expect(pick).toHaveBeenCalled();
    // Closing the active tab hands over to the remaining one
    await act(async () => { (container?.querySelectorAll('[data-testid="doc-tab-close"]')[0] as HTMLElement).click(); });
    await until(() => tabs().length === 1 && app.q("file-chip")?.textContent?.includes("Beta.xlsx") === true, "Beta remains");
  });

  it("[F-UI-14] Ctrl+Tab cycles the tabs and Ctrl+W closes the active one", async () => {
    const app = await boot();
    await act(async () => { await app.service.openFiles([app.files.add("w", "One.docx", docx), app.files.add("w", "Two.docx", docx)]); });
    await until(() => app.q("file-chip")?.textContent?.includes("Two.docx") === true, "Two active");
    // Ctrl+Tab wraps from the last tab to the first
    act(() => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", ctrlKey: true, bubbles: true })); });
    await until(() => app.q("file-chip")?.textContent?.includes("One.docx") === true, "wrapped to One");
    // Ctrl+W closes it, leaving Two
    act(() => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "w", ctrlKey: true, bubbles: true })); });
    await until(() => app.q("file-chip")?.textContent?.includes("Two.docx") === true && container?.querySelectorAll('[data-testid="doc-tab"]').length === 1, "One closed");
  });

  it("[F-UI-15] a failed open next to an open document is an error notification with a Try again action", async () => {
    // The engine fails every file named bad.docx; a good document is already open
    const app = await boot((req) => { if (req.name === "bad.docx") throw new CorruptDocumentError("bad"); return fakeWord(); });
    await act(async () => { await app.service.openFiles([app.files.add("w", "good.docx", docx)]); });
    await until(() => app.q("file-chip") !== undefined, "good document");
    await act(async () => { await app.service.openFiles([app.files.add("b", "bad.docx", docx)]); });
    await until(() => app.q("toast") !== undefined, "error card");
    expect(app.q("toast")?.getAttribute("role")).toBe("alert");
    expect(app.q("toast-title")?.textContent).toContain("can't be opened");
    expect(app.q("toast-action")?.textContent).toBe("Try again");
    // Dismissing removes the card
    await act(async () => { (app.q("toast-close") as HTMLElement).click(); });
    expect(app.q("toast")).toBeUndefined();
  });

  it("[F-VIEWER-16] a warning that layout finds after the open dialog is shown as one notice, however many snapshots carry it", async () => {
    // A Word handle that learns it cut the pages off only once the page sizes were asked for (layout happens then)
    let laidOut = false;
    const app = await boot(() => { const base = fakeWord(); return { ...base, pageSize: (i: number) => { laidOut = true; return base.pageSize(i); }, get warnings() { return laidOut ? [{ code: "pages-truncated" as const, count: 1 }] : []; } }; });
    await act(async () => { await app.service.openFiles([app.files.add("w", "Long.docx", docx)]); });
    await until(() => app.text().includes("Only the first pages are shown."), "the late warning notice");
    // More snapshots follow (the sheet of pages, the thumbnails, a second ask for the sizes): the notice is not repeated
    await act(async () => { await app.remote.pageSizes("d1"); await new Promise((r) => setTimeout(r, 100)); });
    expect(container?.querySelectorAll('[data-testid="toast-card"]').length).toBe(1);
    expect(app.q("toast-title")?.textContent).toContain("Long.docx");
    // No dialog interrupted the reading
    expect(app.q("warnings-modal")).toBeUndefined();
  });

  it("[F-VIEWER-16] a sheet that cannot be read when it is first shown is a notice, and a second such sheet is a new one", async () => {
    // A workbook of three sheets whose second and third cannot be read: the handle counts them as they are first shown
    let skipped = 0;
    const app = await boot(() => {
      const base = fakeSheet();
      const sheets = [...base.sheets, { name: "Old", visibility: "visible" as const }];
      return { ...base, sheets, geometry: (i: number) => { if (i > 0) skipped = Math.max(skipped, i); return base.geometry(i); }, get warnings() { return skipped ? [{ code: "sheet-skipped" as const, count: skipped }] : []; } };
    });
    await act(async () => { await app.service.openFiles([app.files.add("s", "Book.xlsx", xlsx)]); });
    // 1. Showing the second sheet: one notice naming the workbook
    await act(async () => { await app.remote.sheetGeometry("d1", 1); });
    await until(() => app.text().includes("1 sheet couldn't be shown."), "the first late sheet notice");
    expect(app.q("toast-title")?.textContent).toContain("Book.xlsx");
    // 2. Showing it again says nothing new; the third sheet is news again
    await act(async () => { await app.remote.sheetGeometry("d1", 1); await new Promise((r) => setTimeout(r, 50)); });
    expect(container?.querySelectorAll('[data-testid="toast-card"]').length).toBe(1);
    await act(async () => { await app.remote.sheetGeometry("d1", 2); });
    await until(() => app.text().includes("2 sheets couldn't be shown."), "the second late sheet notice");
    expect(app.q("warnings-modal")).toBeUndefined();
  });

  it("[F-DESK-194] after an engine restart the window says so once, and a normal start says nothing", async () => {
    // 1. The page was loaded because the engine restarted: one notice
    const restarted = await boot(undefined, { restarted: true });
    await until(() => restarted.text().includes("The viewer restarted."), "the restart notice");
    expect(container?.querySelectorAll('[data-testid="toast-card"]').length).toBe(1);
    act(() => { root?.unmount(); }); container?.remove(); viewerService?.dispose();
    // 2. A normal start has no such notice
    const normal = await boot();
    await until(() => normal.q("empty-state") !== undefined, "home screen");
    await act(async () => { await new Promise((r) => setTimeout(r, 50)); });
    expect(normal.text()).not.toContain("The viewer restarted.");
  });
});

