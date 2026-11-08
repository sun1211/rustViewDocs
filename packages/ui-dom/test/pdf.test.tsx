// @vitest-environment jsdom
// The PDF screen (F-PDF-21): the paged viewer, sidebar, search and status bar for a PDF, its file chip, the More menu, the
// home screen's format list and the password flow. The viewer is the real core over an in-process protocol; the engine is the fake.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { createViewer, type ViewerService } from "@viewdocs/core/services";
import { DEFAULT_VIEW_SETTINGS } from "@viewdocs/core/features";
import { FakeClipboard, FakeClock, FakeDocumentEngine, FakeLinkLauncher, MemoryFileSource, MemoryKeyValueStore, TEST_LIMITS, fakePdf, fakeWord, passwordProtected } from "@viewdocs/core/testing";
import { createInProcessPair, createRemoteViewer, serveViewer } from "@viewdocs/protocol";
import { ViewerRoot, type HostBridge } from "../src/index.js";
import { getKindIcon } from "../src/icons/icon.js";
import { formatKindLabel } from "../src/logic/format.js";
import { MAX_MORE_ITEMS, buildMoreItems } from "../src/logic/more-items.js";

const PDF = new TextEncoder().encode("%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\n%%EOF\n");

/** Waits (with real timers) until a condition holds; the UI updates through promises and animation frames. */
async function until(condition: () => boolean, what: string): Promise<void> {
  // Polls on a short timer: the UI settles through promises and animation frames, not synchronously
  for (let i = 0; i < 300; i++) {
    if (condition()) return;
    await act(async () => { await new Promise((r) => setTimeout(r, 10)); });
  }
  throw new Error(`timed out waiting for ${what}`);
}

describe("PdfScreen", () => {
  // Each test mounts its own app in its own container and tears it down afterwards, so tests never share a document
  // or a service; the three handles below are what teardown needs to release
  let root: Root | undefined;
  let container: HTMLElement | undefined;
  let service: ViewerService | undefined;

  beforeAll(() => {
    // React's act() only works when the environment says it is a test; jsdom has no layout, so elements get a size
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 1000 });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 800 });
    // Canvas, scrolling, resize observation and media queries do not exist in jsdom: stub them so the screens mount
    HTMLCanvasElement.prototype.getContext = (() => undefined) as unknown as HTMLCanvasElement["getContext"];
    Element.prototype.scrollTo = (() => undefined) as Element["scrollTo"];
    (globalThis as { ResizeObserver?: unknown }).ResizeObserver = class { constructor(private readonly cb: () => void) {} observe(): void { this.cb(); } unobserve(): void {} disconnect(): void {} };
    window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener: () => undefined, removeEventListener: () => undefined })) as unknown as typeof window.matchMedia;
  });
  afterEach(() => { act(() => { root?.unmount(); }); container?.remove(); service?.dispose(); root = undefined; container = undefined; service = undefined; });

  /** Boots the real core over fakes (a PDF handle for `.pdf` names), serves it in process and renders the app on the other end. */
  async function boot(make?: ConstructorParameters<typeof FakeDocumentEngine>[0]) {
    // The engine fake picks the handle from the file name; everything else is real core, protocol and UI code
    const files = new MemoryFileSource();
    const engine = new FakeDocumentEngine(make ?? ((req) => (req.name.endsWith(".pdf") ? fakePdf(3) : fakeWord())));
    let n = 0;
    service = await createViewer({ engine, files, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: new FakeClipboard(), launcher: new FakeLinkLauncher(), limits: TEST_LIMITS, platform: {}, fontPack: [], newId: () => `d${++n}` });
    // Serve the service over an in-process protocol pair so the UI talks to it exactly as it does in the desktop app
    const [hostEnd, uiEnd] = createInProcessPair();
    serveViewer(service, hostEnd);
    const bridge: HostBridge = { canFullscreen: true, setFullscreen: vi.fn(), toggleFullscreen: vi.fn(), resolveDroppedFiles: async () => [] };
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => { root?.render(<ViewerRoot viewer={createRemoteViewer(uiEnd)} host={bridge} />); });
    return { files, service, q: (id: string) => container?.querySelector(`[data-testid="${id}"]`) ?? undefined, text: () => container?.textContent ?? "" };
  }

  it("[F-PDF-21] shows a PDF in the paged viewer with its pager, page frames, sidebar and status bar", async () => {
    // The same screen as a Word document: pager, page frames, thumbnails and "Page 1 of 3", with the PDF file chip
    const app = await boot();
    await until(() => app.q("empty-state") !== undefined, "home screen");
    const file = app.files.add("p", "Manual.pdf", PDF);
    await act(async () => { await app.service.openFiles([file]); });
    await until(() => app.q("file-chip") !== undefined, "document screen");
    expect(app.q("file-chip")?.textContent).toContain("Manual.pdf");
    expect(app.q("file-chip")?.textContent).toContain("View only");
    // Pages appear once the first render returns; the pager and the status bar then describe page 1 of 3
    await until(() => app.q("page-frame") !== undefined, "page frames");
    expect((app.q("pager-input") as HTMLInputElement).value).toBe("1");
    expect(app.q("status-left")?.textContent).toBe("Page 1 of 3");
    expect(app.text()).toContain("/ 3");
  });

  it("[F-PDF-21] finds text in a PDF through the search bar", async () => {
    // Ctrl+F opens the bar; "pdf" has one hit in the fake; Escape closes it
    const app = await boot();
    await act(async () => { await app.service.openFiles([app.files.add("p", "a.pdf", PDF)]); });
    await until(() => app.q("page-frame") !== undefined, "pages");
    act(() => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "f", ctrlKey: true, bubbles: true })); });
    await until(() => app.q("search-bar") !== undefined, "search bar");
    // Typing goes through the native value setter so React sees an input event, like a real keystroke
    const input = app.q("search-input") as HTMLInputElement;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(input, "pdf");
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await until(() => app.q("search-count")?.textContent === "1 of 1", "the match count");
    act(() => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
    await until(() => app.q("search-bar") === undefined, "search closed");
  });

  it("[F-PDF-21] asks for a PDF's password, rejects a wrong one and opens with the right one", async () => {
    // The engine demands "pw"; the dialog is the same one Word files use
    const app = await boot(passwordProtected("pw", () => fakePdf(2)));
    const opening = app.service.openFiles([app.files.add("p", "Secret.pdf", PDF)]);
    await until(() => app.q("password-modal") !== undefined, "password dialog");
    const answer = async (value: string): Promise<void> => {
      const input = app.q("password-input") as HTMLInputElement;
      await act(async () => { Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(input, value); input.dispatchEvent(new Event("input", { bubbles: true })); });
      await act(async () => { (app.q("password-open") as HTMLButtonElement).click(); });
    };
    // A wrong password keeps the dialog open with a message; the right one lets the pending open finish
    await answer("wrong");
    await until(() => app.q("password-wrong") !== undefined, "wrong password message");
    await answer("pw");
    await until(() => app.q("file-chip") !== undefined, "document after the right password");
    await opening;
    expect(app.q("password-modal")).toBeUndefined();
  });

  it("[F-PDF-21] opens the document properties from the file chip with the page count", async () => {
    // The properties dialog counts pages for a PDF (not slides or sheets) and shows the PDF's title
    const app = await boot((req) => (req.name.endsWith(".pdf") ? fakePdf(3, [], { title: "Annual report" }) : fakeWord()));
    await act(async () => { await app.service.openFiles([app.files.add("p", "r.pdf", PDF)]); });
    await until(() => app.q("file-chip") !== undefined, "document screen");
    // Clicking the file chip opens the dialog
    await act(async () => { (app.q("file-chip") as HTMLElement).click(); });
    await until(() => app.text().includes("Document properties"), "properties dialog");
    expect(app.text()).toContain("Pages");
    expect(app.text()).toContain("Annual report");
  });

  it("[F-PDF-21] names and draws the PDF kind: label, icon, home-screen format list", async () => {
    // The format helpers know the new kind, and the home screen lists PDF among the supported formats
    expect(formatKindLabel("pdf")).toBe("PDF");
    expect(getKindIcon("pdf")).toBe("pdf");
    expect(getKindIcon("word")).toBe("file");
    const app = await boot();
    await until(() => app.q("empty-state") !== undefined, "home screen");
    expect(app.text()).toContain("PDF");
  });

  it("[F-PDF-21] offers only the layout and paper items (plus the shared ones) in the More menu of a PDF", () => {
    // A PDF has no markup or field codes; the list stays within the eight-item cap
    const ctx = { kind: "pdf", view: DEFAULT_VIEW_SETTINGS, capabilities: undefined, notesOpen: false } as const;
    const items = buildMoreItems(ctx);
    expect(items.map((i) => i.id)).toEqual(["layout", "paper", "status", "theme", "properties", "shortcuts"]);
    expect(items.length).toBeLessThanOrEqual(MAX_MORE_ITEMS);
    // Cycling the paper action moves light → dark
    expect(items.find((i) => i.id === "paper")?.action).toEqual({ type: "paper", next: "dark" });
  });
});
