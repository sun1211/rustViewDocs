// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { strToU8, zipSync } from "fflate";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { CorruptDocumentError } from "@viewdocs/core/errors";
import { createViewer, type ViewerService } from "@viewdocs/core/services";
import { FakeClipboard, FakeClock, FakeDocumentEngine, FakeLinkLauncher, MemoryFileSource, MemoryKeyValueStore, TEST_LIMITS, fakeSheet, fakeWord } from "@viewdocs/core/testing";
import { serveViewer } from "@viewdocs/protocol";
import type { FromWebview, InitialState, ToWebview } from "../../src/shared/messages.js";
import { createPostMessageTransport, isFrame } from "../../src/shared/post-message-transport.js";
import { Page } from "../../src/webview/index.js";
import { createHostChannel, type MessageSource } from "../../src/webview/host-bridge.js";
import type { VsCodeApi } from "../../src/webview/vscode-api.js";

const DOCX = zipSync({ "word/document.xml": strToU8("<w:document/>") });
const XLSX = zipSync({ "xl/workbook.xml": strToU8("<workbook/>") });

/** Waits (real timers) until a condition holds; the page settles through promises and animation frames. */
async function until(condition: () => boolean, what: string): Promise<void> {
  // Polls on a short timer, inside act so React flushes
  for (let i = 0; i < 300; i++) {
    if (condition()) return;
    await act(async () => { await new Promise((r) => setTimeout(r, 10)); });
  }
  throw new Error(`timed out waiting for ${what}`);
}

describe("the webview page over a real viewer", () => {
  let root: Root | undefined;
  let container: HTMLElement | undefined;
  let service: ViewerService | undefined;

  beforeAll(() => {
    // jsdom has no layout: give elements a size and stub what the UI observes
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    // The page needs a size to lay out pages
    Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 1000 });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 800 });
    HTMLCanvasElement.prototype.getContext = (() => undefined) as unknown as HTMLCanvasElement["getContext"];
    Element.prototype.scrollTo = (() => undefined) as Element["scrollTo"];
    Element.prototype.scrollIntoView = (() => undefined) as Element["scrollIntoView"];
    (globalThis as { ResizeObserver?: unknown }).ResizeObserver = class { constructor(private readonly cb: () => void) {} observe(): void { this.cb(); } unobserve(): void {} disconnect(): void {} };
    window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener: () => undefined, removeEventListener: () => undefined })) as unknown as typeof window.matchMedia;
  });
  afterEach(() => { act(() => { root?.unmount(); }); container?.remove(); service?.dispose(); document.body.className = ""; root = undefined; container = undefined; service = undefined; });

  /**
   * Boots the page against a real core viewer, joined like the host joins them: the page's `postMessage` goes to a server over a transport, and
   * the server's frames come back as window messages. `controls` records what the page told the host.
   */
  async function boot(options: { engine?: ConstructorParameters<typeof FakeDocumentEngine>[0]; initial?: Partial<InitialState>; savedState?: unknown; file?: { name: string; bytes: Uint8Array } } = {}) {
    // The real viewer over fakes: core, the protocol and the UI are the real code
    const files = new MemoryFileSource();
    const engine = new FakeDocumentEngine(options.engine ?? ((req) => (req.name.endsWith(".xlsx") ? fakeSheet() : fakeWord())));
    let n = 0;
    service = await createViewer({ engine, files, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: new FakeClipboard(), launcher: new FakeLinkLauncher(), limits: TEST_LIMITS, platform: { "sheet.recalc": "full" }, fontPack: [], newId: () => `d${++n}` });
    // The "window": messages the host posts to the page arrive here
    const listeners = new Set<(event: { readonly data: unknown }) => void>();
    const source: MessageSource = { addEventListener: (_t, l) => { listeners.add(l); }, removeEventListener: (_t, l) => { listeners.delete(l); } };
    const toPage = (data: unknown): void => { for (const l of [...listeners]) l({ data }); };
    // The "host": frames go to a server on a transport; control messages are recorded
    const controls: FromWebview[] = [];
    const serverHandlers = new Set<(m: unknown) => void>();
    // The server end of the page's pipe: frames the viewer sends come back as window messages
    const serverTransport = createPostMessageTransport({ post: (m) => { queueMicrotask(() => { toPage(m); }); }, listen: (h) => { serverHandlers.add(h); return () => { serverHandlers.delete(h); }; } });
    serveViewer(service, serverTransport);
    let saved: unknown = options.savedState;
    // The page's API: frames go to the server, control messages are recorded, state is kept in a variable
    const api: VsCodeApi = {
      postMessage: (m) => {
        if (isFrame(m)) queueMicrotask(() => { for (const h of [...serverHandlers]) h(m); });
        else controls.push(m as FromWebview);
      },
      getState: () => saved,
      setState: (s) => { saved = s; },
    };
    const channel = createHostChannel(api, source);
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    const initial: InitialState = { restarted: false, language: "en", pin: undefined, e2e: undefined, ...options.initial };
    act(() => { root?.render(<Page api={api} channel={channel} initial={initial} />); });
    const file = options.file ? files.add("tok", options.file.name, options.file.bytes) : undefined;
    return {
      files, service, controls, toPage, file, state: () => saved,
      q: (id: string) => container?.querySelector(`[data-testid="${id}"]`) ?? undefined,
      open: async () => { if (file) await act(async () => { await service?.openFiles([file]); }); },
    };
  }

  it("[F-VSC-10] shows a Word document with the design system's screen and no home, tabs or open button, and tells the host its kind", async () => {
    // Scenario: open a Word file; the page renders its pages and reports the kind
    const app = await boot({ file: { name: "Contract.docx", bytes: DOCX } });
    await until(() => app.q("embedded-opening") !== undefined, "the opening state");
    await app.open();
    await until(() => app.q("page-frame") !== undefined, "page frames");
    // Expect: shows a Word document with the design system's screen
    expect(app.q("file-chip")?.textContent).toContain("Contract.docx");
    expect(app.q("home-screen")).toBeUndefined();
    expect(app.q("tab-strip")).toBeUndefined();
    expect(app.q("open-file-button")).toBeUndefined();
    await until(() => app.controls.some((c) => c.control === "kind" && c.kind === "word"), "the kind report");
  });

  it("[F-VSC-10] shows the sheet screen for a workbook", async () => {
    // Scenario: a different kind gets its own screen
    const app = await boot({ file: { name: "Budget.xlsx", bytes: XLSX } });
    await app.open();
    await until(() => app.q("sheet-tabs") !== undefined || app.q("cell-bar") !== undefined || document.querySelector(".vd-sheet, [data-testid^='sheet']") instanceof Element, "the sheet screen");
    await until(() => app.controls.some((c) => c.control === "kind" && c.kind === "sheet"), "the sheet kind");
  });

  it("[F-VSC-09] follows VS Code's theme from the body classes, and a pinned theme from the host wins over it", async () => {
    // Scenario: dark VS Code; then the host pins light; then un-pins
    document.body.className = "vscode-dark";
    const app = await boot({ file: { name: "a.docx", bytes: DOCX } });
    await app.open();
    await until(() => app.q("page-frame") !== undefined, "pages");
    // Expect: follows VS Code's theme from the body classes
    expect(document.documentElement.dataset.theme).toBe("dark");
    act(() => { document.body.className = "vscode-light"; });
    await until(() => document.documentElement.dataset.theme === "light", "the light theme");
    act(() => { document.body.className = "vscode-dark"; });
    await until(() => document.documentElement.dataset.theme === "dark", "the dark theme again");
    act(() => { app.toPage({ control: "theme", pin: "light" } satisfies ToWebview); });
    await until(() => document.documentElement.dataset.theme === "light", "the pinned light theme");
    act(() => { app.toPage({ control: "theme", pin: undefined } satisfies ToWebview); });
    await until(() => document.documentElement.dataset.theme === "dark", "following VS Code again");
  });

  it("[F-VSC-15] a command from the host acts on the document, and the properties command opens the dialog", async () => {
    // Scenario: the host sends zoom in, then properties
    const app = await boot({ file: { name: "a.docx", bytes: DOCX } });
    await app.open();
    await until(() => app.q("page-frame") !== undefined, "pages");
    act(() => { app.toPage({ control: "command", command: "zoom-in" } satisfies ToWebview); });
    await until(() => /\d+%/.test(app.q("zoom-level")?.textContent ?? ""), "a zoom percentage");
    act(() => { app.toPage({ control: "command", command: "properties" } satisfies ToWebview); });
    await until(() => app.q("info-modal") !== undefined, "the properties dialog");
    // Expect: a command from the host acts on the document
    expect(app.q("info-close-file")).toBeUndefined();
  });

  it("[F-VSC-14] a damaged file shows the error with Reopen with Text Editor, which asks the host", async () => {
    // Scenario: the engine refuses the file
    const app = await boot({ engine: () => { throw new CorruptDocumentError("bad"); }, file: { name: "bad.docx", bytes: DOCX } });
    await app.open();
    await until(() => app.q("error-reopen-as-text") !== undefined, "the error state");
    act(() => { (app.q("error-reopen-as-text") as HTMLElement).click(); });
    expect(app.controls).toContainEqual({ control: "reopen-as-text" });
    expect(app.q("error-choose")).toBeUndefined();
  });

  it("[F-VSC-05] the stopped state asks the host to restart the engine, and a restarted engine gives the page a new connection with a notice", async () => {
    // Scenario: the host says the engine stopped; the user presses Restart; the host then says it restarted
    const app = await boot({ file: { name: "a.docx", bytes: DOCX } });
    await app.open();
    await until(() => app.q("page-frame") !== undefined, "pages");
    act(() => { app.toPage({ control: "engine", status: "stopped" } satisfies ToWebview); });
    await until(() => app.q("engine-stopped") !== undefined, "the stopped state");
    act(() => { (app.q("engine-restart") as HTMLElement).click(); });
    expect(app.controls).toContainEqual({ control: "restart-engine" });
    // The engine is back: a fresh connection to the same served viewer shows the document again, and says that it restarted
    act(() => { app.toPage({ control: "engine", status: "restarted" } satisfies ToWebview); });
    await until(() => app.q("page-frame") !== undefined, "the document after the restart");
    await until(() => (container?.textContent ?? "").includes("The viewer restarted."), "the restart notice");
  });

  it("[F-VSC-11] saves the page, zoom and sheet with the editor's state, and a restored state puts the view back when the document shows", async () => {
    // Scenario: zoom in (saved); then a new page with that state starts at the same zoom
    const first = await boot({ file: { name: "a.docx", bytes: DOCX } });
    await first.open();
    await until(() => first.q("page-frame") !== undefined, "pages");
    act(() => { first.toPage({ control: "command", command: "zoom-in" } satisfies ToWebview); });
    await until(() => (first.state() as { zoom?: number } | undefined)?.zoom !== undefined && (first.state() as { fit: string }).fit === "none", "the saved view");
    const saved = first.state() as { zoom: number };
    // Expect: saves the page
    expect(saved.zoom).toBeGreaterThan(1);
    act(() => { root?.unmount(); });
    container?.remove();
    service?.dispose();
    const second = await boot({ savedState: first.state(), file: { name: "a.docx", bytes: DOCX } });
    await second.open();
    await until(() => second.q("page-frame") !== undefined, "pages after the restore");
    const level = second.q("zoom-level")?.textContent ?? "";
    expect(level).toContain(`${Math.round(saved.zoom * 100)}%`);
  });

  it("[F-VSC-14] reports when a document is opening, so the host can show progress for a slow open", async () => {
    // Scenario: opening starts and ends
    const app = await boot({ file: { name: "a.docx", bytes: DOCX } });
    await app.open();
    await until(() => app.q("page-frame") !== undefined, "pages");
    await until(() => app.controls.some((c) => c.control === "opening" && c.opening) && app.controls.some((c) => c.control === "opening" && !c.opening), "an opening start and end");
    const order = app.controls.filter((c) => c.control === "opening").map((c) => (c as { opening: boolean }).opening);
    // Expect: reports when a document is opening
    expect(order[0]).toBe(false);
    expect(order).toContain(true);
  });
});
