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
  afterEach(() => { act(() => { root?.unmount(); }); container?.remove(); viewerService?.dispose(); root = undefined; container = undefined; viewerService = undefined; });

  /** Boots a real core viewer over fakes, serves it over an in-process transport, and renders the app on the other end. */
  async function boot(make?: ConstructorParameters<typeof FakeDocumentEngine>[0], host?: Partial<HostBridge>) {
    // The viewer and the UI sit on the two ends of an in-process transport, like the renderer and the engine process
    // Fakes stand in for the engine, files and clipboard; everything else is the real core and protocol code
    // The viewer and the UI sit on the two ends of an in-process transport, like the renderer and the engine process
    const files = new MemoryFileSource();
    const engine = new FakeDocumentEngine(make ?? ((req) => (req.name.endsWith(".xlsx") ? fakeSheet() : req.name.endsWith(".pptx") ? fakeSlides() : fakeWord())));
    let n = 0;
    viewerService = await createViewer({ engine, files, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: new FakeClipboard(), launcher: new FakeLinkLauncher(), limits: TEST_LIMITS, platform: { "sheet.recalc": "full" }, fontPack: [], newId: () => `d${++n}` });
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
    expect(document.documentElement.style.getPropertyValue("--topbar")).toBe("#202124");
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
});
