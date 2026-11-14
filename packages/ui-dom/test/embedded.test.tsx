// @vitest-environment jsdom
// F-UI-21: the embedded shell (a host that owns the window, such as a VS Code editor tab).
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { strToU8, zipSync } from "fflate";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { createViewer, type ViewerService } from "@viewdocs/core/services";
import { FakeClipboard, FakeClock, FakeDocumentEngine, FakeLinkLauncher, MemoryFileSource, MemoryKeyValueStore, TEST_LIMITS, fakeSheet, fakeSlides, fakeWord, passwordProtected } from "@viewdocs/core/testing";
import { CorruptDocumentError } from "@viewdocs/core/errors";
import { createInProcessPair, createRemoteViewer, serveViewer } from "@viewdocs/protocol";
import { ViewerRoot, isHostOwnedCommand, keyCommandOf, shouldClaimKey, type HostBridge, type HostCommand } from "../src/index.js";
import { buildMoreItems } from "../src/logic/more-items.js";
import { commandEntries } from "../src/logic/palette.js";

const docx = zipSync({ "word/document.xml": strToU8("<w:document/>") });

/** Waits (with real timers) until a condition holds; the UI settles through promises and animation frames. */
async function until(condition: () => boolean, what: string): Promise<void> {
  // Polls on a short timer: the UI updates through promises and animation frames, not synchronously
  for (let i = 0; i < 300; i++) {
    if (condition()) return;
    await act(async () => { await new Promise((r) => setTimeout(r, 10)); });
  }
  throw new Error(`timed out waiting for ${what}`);
}

describe("embedded shell [F-UI-21]", () => {
  let root: Root | undefined;
  let container: HTMLElement | undefined;
  let service: ViewerService | undefined;

  beforeAll(() => {
    // jsdom has no layout: give elements a size and stub what the UI observes
    // (the React flag makes act() work; the observers and media queries are the ones the UI reads)
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 1000 });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 800 });
    HTMLCanvasElement.prototype.getContext = (() => undefined) as unknown as HTMLCanvasElement["getContext"];
    Element.prototype.scrollTo = (() => undefined) as Element["scrollTo"];
    Element.prototype.scrollIntoView = (() => undefined) as Element["scrollIntoView"];
    (globalThis as { ResizeObserver?: unknown }).ResizeObserver = class { constructor(private readonly cb: () => void) {} observe(): void { this.cb(); } unobserve(): void {} disconnect(): void {} };
    window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener: () => undefined, removeEventListener: () => undefined })) as unknown as typeof window.matchMedia;
  });
  afterEach(() => { act(() => { root?.unmount(); }); container?.remove(); service?.dispose(); root = undefined; container = undefined; service = undefined; });

  /** Boots a real viewer over fakes and renders the app, embedded, on the other end of an in-process transport. */
  async function boot(host: Partial<HostBridge>, make?: ConstructorParameters<typeof FakeDocumentEngine>[0]) {
    // Fakes stand in for the engine and the files; core, the protocol and the UI are the real code
    const files = new MemoryFileSource();
    const engine = new FakeDocumentEngine(make ?? ((req) => (req.name.endsWith(".xlsx") ? fakeSheet() : req.name.endsWith(".pptx") ? fakeSlides() : fakeWord())));
    let n = 0;
    service = await createViewer({ engine, files, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: new FakeClipboard(), launcher: new FakeLinkLauncher(), limits: TEST_LIMITS, platform: { "sheet.recalc": "full" }, fontPack: [], newId: () => `d${++n}` });
    // The viewer and the UI sit on the two ends of an in-process transport, like the host and the webview
    const [hostEnd, uiEnd] = createInProcessPair();
    serveViewer(service, hostEnd);
    const bridge: HostBridge = { canFullscreen: true, setFullscreen: vi.fn(), toggleFullscreen: vi.fn(), resolveDroppedFiles: async () => [], shell: "embedded", ...host };
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => { root?.render(<ViewerRoot viewer={createRemoteViewer(uiEnd)} host={bridge} />); });
    return { files, service, q: (id: string) => container?.querySelector(`[data-testid="${id}"]`) ?? undefined, text: () => container?.textContent ?? "" };
  }

  it("[F-UI-21] shows no home screen, tab strip, open button or drop zone, before or after a document opens", async () => {
    // Scenario: with nothing open the shell shows the open in progress, never the home screen; with a document it shows no tabs
    const app = await boot({});
    await until(() => app.q("embedded-opening") !== undefined, "the opening state");
    expect(app.q("home-screen")).toBeUndefined();
    expect(app.q("empty-state")).toBeUndefined();
    expect(app.q("open-file-button")).toBeUndefined();
    // A document opens: its screen shows, still without tabs, the "+" button or a drop zone
    const file = app.files.add("w", "Contract.docx", docx);
    await act(async () => { await app.service.openFiles([file]); });
    await until(() => app.q("page-frame") !== undefined, "page frames");
    expect(app.q("tab-strip")).toBeUndefined();
    expect(app.q("tab-add")).toBeUndefined();
    expect(app.q("empty-state")).toBeUndefined();
  });

  it("[F-UI-21] ignores a file dragged over the page: no veil, and the browser's own drop is cancelled", async () => {
    // Scenario: the host takes drops (VS Code opens a file dragged onto the editor area); the page must not navigate or show a veil
    const app = await boot({});
    const file = app.files.add("w", "a.docx", docx);
    await act(async () => { await app.service.openFiles([file]); });
    await until(() => app.q("page-frame") !== undefined, "pages");
    const target = app.q("app") as HTMLElement;
    const event = new Event("drop", { bubbles: true, cancelable: true });
    Object.defineProperty(event, "dataTransfer", { value: { files: [new File(["x"], "b.docx")], types: ["Files"] } });
    act(() => { target.dispatchEvent(event); });
    // preventDefault was called (the page does not navigate to the file) and nothing was opened or shown
    expect(event.defaultPrevented).toBe(true);
    expect(app.q("drop-veil")).toBeUndefined();
  });

  it("[F-UI-21] the host's theme wins over the saved preference and the system setting", async () => {
    // Scenario: the saved preference is light (the default) and the system is light; the host says dark
    const app = await boot({ theme: "dark" });
    const file = app.files.add("w", "a.docx", docx);
    await act(async () => { await app.service.openFiles([file]); });
    await until(() => app.q("page-frame") !== undefined, "pages");
    expect(document.documentElement.dataset.theme).toBe("dark");
    // The More menu offers no theme choice of its own
    expect(buildMoreItems({ kind: "word", view: { zoom: 1, layout: "continuous", paper: "light", appTheme: "system", showMarkup: true, showFieldCodes: false, showGridlines: true, showFormulas: false, showSidebar: true, showStatusBar: true }, capabilities: undefined, notesOpen: false, embedded: true }).map((i) => i.id)).not.toContain("theme");
  });

  it("[F-UI-21] commands from the host take the path of the keys: zoom, properties, shortcuts and the palette", async () => {
    // Scenario: the host registers one listener; the test plays the host and sends commands
    let send: ((command: HostCommand) => void) | undefined;
    const app = await boot({ onCommand: (listener) => { send = listener; return () => { send = undefined; }; } });
    const file = app.files.add("w", "a.docx", docx);
    await act(async () => { await app.service.openFiles([file]); });
    await until(() => app.q("page-frame") !== undefined && send !== undefined, "pages and the host subscription");
    // 1. A key command: zoom in leaves the fit mode, so the level shows a percentage
    act(() => { send?.("zoom-in"); });
    await until(() => /\d+%/.test(app.q("zoom-level")?.textContent ?? ""), "a zoom percentage");
    // 2. Panels: properties, then shortcuts
    act(() => { send?.("properties"); });
    await until(() => app.q("info-modal") !== undefined, "the properties dialog");
    // Embedded: the dialog leaves out "Close file" (the shell owns closing)
    expect(app.q("info-close-file")).toBeUndefined();
    act(() => { (app.q("info-done") as HTMLElement).click(); });
    await until(() => app.q("info-modal") === undefined, "the dialog closed");
    act(() => { send?.("shortcuts"); });
    await until(() => app.q("shortcuts-modal") !== undefined, "the shortcut list");
    act(() => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
    // 3. The palette command opens the palette, without "open" or theme choices
    act(() => { send?.("palette"); });
    await until(() => app.q("palette") !== undefined || container?.querySelector(".vd-palette") instanceof Element, "the palette");
    expect(app.text()).not.toContain("Open file");
  });

  it("[F-UI-21] a failed open shows the error state with Reopen with Text Editor, and the host is asked to do it", async () => {
    // Scenario: the file is damaged; the shell offers a retry and the host's text editor instead of "Choose another file"
    const reopen = vi.fn();
    const app = await boot({ reopenAsText: reopen }, () => { throw new CorruptDocumentError("bad"); });
    const file = app.files.add("w", "bad.docx", docx);
    await act(async () => { await app.service.openFiles([file]); });
    await until(() => app.q("error-reopen-as-text") !== undefined, "the error state");
    // The retry stays; 'Choose another file' is gone, because the shell has no picker
    expect(app.q("error-choose")).toBeUndefined();
    expect(app.q("error-retry")).toBeDefined();
    act(() => { (app.q("error-reopen-as-text") as HTMLElement).click(); });
    expect(reopen).toHaveBeenCalledTimes(1);
  });

  it("[F-UI-21] an open the reader cancels leaves a quiet 'not opened' card instead of a loading skeleton for ever", async () => {
    // Scenario: a protected file; the reader cancels the password dialog
    const reopen = vi.fn();
    const app = await boot({ reopenAsText: reopen }, passwordProtected("pw"));
    const file = app.files.add("w", "locked.docx", docx);
    const opening = app.service.openFiles([file]);
    await until(() => app.q("password-modal") !== undefined, "the password dialog");
    // The dialog is answered with nothing: Cancel
    const dialog = (await app.service.snapshot()).dialog;
    await act(async () => { await app.service.answerDialog(dialog?.id ?? "", undefined); });
    await opening;
    await until(() => app.q("embedded-empty") !== undefined, "the not-opened card");
    expect(app.q("embedded-opening")).toBeUndefined();
    act(() => { (app.q("error-reopen-as-text") as HTMLElement).click(); });
    expect(reopen).toHaveBeenCalledTimes(1);
  });

  it("[F-UI-21] a host that restored a view scrolls a paged document to the page it names once the page is laid out, and others do not", async () => {
    // Scenario: restorePage 2 on a three-page document scrolls once; the same document without it never scrolls
    const scrolls: number[] = [];
    Element.prototype.scrollTo = ((options: ScrollToOptions) => { scrolls.push(options.top ?? 0); }) as Element["scrollTo"];
    const restored = await boot({ restorePage: 2 });
    const file = restored.files.add("w", "a.docx", docx);
    await act(async () => { await restored.service.openFiles([file]); });
    await until(() => restored.q("page-frame") !== undefined, "pages");
    await until(() => scrolls.some((top) => top > 0), "a scroll to the restored page");
    expect(scrolls.filter((top) => top > 0)).toHaveLength(1);
    // Without a restored page nothing scrolls
    act(() => { root?.unmount(); });
    container?.remove();
    service?.dispose();
    scrolls.length = 0;
    // A host that restored nothing: the same document on a fresh mount
    const plain = await boot({});
    const file2 = plain.files.add("w", "b.docx", docx);
    await act(async () => { await plain.service.openFiles([file2]); });
    await until(() => plain.q("page-frame") !== undefined, "pages of the plain document");
    await act(async () => { await new Promise((r) => setTimeout(r, 100)); });
    expect(scrolls.filter((top) => top > 0)).toEqual([]);
    Element.prototype.scrollTo = (() => undefined) as Element["scrollTo"];
  });

  it("[F-UI-21] keys: the app claims what it handles so the host cannot act on it too, and leaves open and tab keys to the host", async () => {
    // Scenario: the host also listens for keys on the window; a claimed key must not reach its listener
    let send: ((command: HostCommand) => void) | undefined;
    const app = await boot({ onCommand: (listener) => { send = listener; return () => undefined; } });
    const file = app.files.add("w", "a.docx", docx);
    await act(async () => { await app.service.openFiles([file]); });
    await until(() => app.q("page-frame") !== undefined && send !== undefined, "pages");
    const hostSaw: string[] = [];
    // The host's listener is added later than the app's capture listener and in the bubble phase, like a webview host's key forwarder
    const forwarder = (e: KeyboardEvent): void => { hostSaw.push(e.key); };
    window.addEventListener("keydown", forwarder);
    // 1. Ctrl+K (palette) is the app's: it opens the palette and the forwarder never sees it
    act(() => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true, cancelable: true })); });
    await until(() => container?.querySelector(".vd-palette") instanceof Element, "the palette");
    expect(hostSaw).not.toContain("k");
    act(() => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); });
    // 2. Ctrl+W (close tab) and Ctrl+O (open) are the host's: not stopped, not handled
    act(() => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "w", ctrlKey: true, bubbles: true, cancelable: true })); });
    act(() => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "o", ctrlKey: true, bubbles: true, cancelable: true })); });
    expect(hostSaw).toEqual(expect.arrayContaining(["w", "o"]));
    // The document is still open: nothing closed it
    expect(app.q("page-frame")).toBeDefined();
    window.removeEventListener("keydown", forwarder);
  });

  it("[F-UI-21] the slide show's keys are claimed too: Escape ends the show and the host's own key listener never sees it", async () => {
    // Scenario: a show is running; VS Code would take Escape as the first key of its zen-mode chord if it saw it
    const pptx = zipSync({ "ppt/presentation.xml": strToU8("<p:presentation/>") });
    const app = await boot({});
    const file = app.files.add("p", "deck.pptx", pptx);
    await act(async () => { await app.service.openFiles([file]); });
    const docId = (await app.service.snapshot()).documents[0]?.id ?? "";
    await act(async () => { await app.service.startShow(docId, {}); });
    await until(() => app.q("show-root") !== undefined, "the slide show");
    const hostSaw: string[] = [];
    // The host's forwarder listens on the window in the bubble phase, after the show's capture listener
    const forwarder = (e: KeyboardEvent): void => { hostSaw.push(e.key); };
    window.addEventListener("keydown", forwarder);
    act(() => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); });
    await until(() => app.q("show-root") === undefined, "the show to end");
    // Escape reached the show, not the host
    expect(hostSaw).not.toContain("Escape");
    window.removeEventListener("keydown", forwarder);
  });

  it("[F-UI-21] the pure helpers: host-owned keys, claimed keys, key commands of host commands, palette and More menu entries", () => {
    // Scenario: each decision of the shell as a function of its inputs
    expect(isHostOwnedCommand("open")).toBe(true);
    expect(isHostOwnedCommand("close-tab")).toBe(true);
    // Search across the shell's tabs is the host's too ("Search Open Documents"): the app's own would only reach one document
    expect(isHostOwnedCommand("search-all")).toBe(true);
    expect(isHostOwnedCommand("search")).toBe(false);
    // Outside an embedding nothing is claimed; inside, handled keys are, and host-owned ones are not
    expect(shouldClaimKey("palette", false)).toBe(false);
    expect(shouldClaimKey("palette", true)).toBe(true);
    expect(shouldClaimKey("open", true)).toBe(false);
    expect(shouldClaimKey(undefined, true)).toBe(false);
    // Host commands that are not keys have no key command
    expect(keyCommandOf("properties")).toBeUndefined();
    expect(keyCommandOf("reload")).toBeUndefined();
    expect(keyCommandOf("zoom-in")).toBe("zoom-in");
    // The palette leaves out open, tab and theme commands when embedded
    const ctx = { kind: "word" as const, documentCount: 1, capabilities: undefined, canFullscreen: true };
    const ids = (embedded: boolean): string[] => commandEntries({ ...ctx, embedded }).map((e) => e.id);
    expect(ids(false)).toContain("command:open");
    expect(ids(true)).not.toContain("command:open");
    expect(ids(true)).not.toContain("command:theme-dark");
    expect(ids(true)).not.toContain("command:search-all");
    expect(ids(true)).toContain("command:search");
    // The More menu gains "reopen as text" only when the host offers it, and stays within eight items
    const more = (kind: "word" | "sheet" | "slides") => buildMoreItems({ kind, view: { zoom: 1, layout: "continuous", paper: "light", appTheme: "system", showMarkup: true, showFieldCodes: false, showGridlines: true, showFormulas: false, showSidebar: true, showStatusBar: true }, capabilities: undefined, notesOpen: false, embedded: true, canReopenAsText: true });
    expect(more("word").map((i) => i.id)).toContain("reopen-as-text");
    expect(more("word").length).toBeLessThanOrEqual(8);
    expect(more("sheet").map((i) => i.id)).toContain("reopen-as-text");
  });
});
