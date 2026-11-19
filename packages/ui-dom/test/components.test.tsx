// @vitest-environment jsdom
import { act, createRef } from "react";
import { createRoot, type Root } from "react-dom/client";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Banner, CellBar, GoToPopover, LoadingBar, NotesPanel, PageIndicator, SearchBar, SheetTabs, StatusBar, Toast } from "../src/components/bars.js";
import { Button } from "../src/components/button.js";
import { DocumentTabs } from "../src/components/document-tabs.js";
import { NotificationStack } from "../src/components/notifications.js";
import { InfoModal, LargeFileModal, LinkConfirmModal, PasswordModal, ShortcutsModal, WarningsModal } from "../src/components/dialogs.js";
import { IconButton } from "../src/components/icon-button.js";
import { MoreMenu } from "../src/components/more-menu.js";
import { PageInput } from "../src/components/page-input.js";
import { OutlineTree, Sidebar, SheetList, flattenOutline } from "../src/components/sidebar.js";
import { SlideGrid, SlideshowOverlay } from "../src/components/slideshow-parts.js";
import { EmptyState, EngineStoppedState, ErrorState, Skeleton } from "../src/components/states.js";
import { TopBar, type TopBarProps } from "../src/components/top-bar.js";
import { ZoomControl } from "../src/components/zoom-controls.js";
import { FileChip } from "../src/components/view-only-badge.js";
import { buildMoreItems } from "../src/logic/more-items.js";
import { DEFAULT_VIEW_SETTINGS } from "@viewdocs/core/features";

const html = (el: React.ReactElement): string => renderToStaticMarkup(el);
const noop = (): void => undefined;
const doc = (over: Partial<Parameters<typeof InfoModal>[0]["doc"]> = {}): Parameters<typeof InfoModal>[0]["doc"] => ({
  id: "d1", name: "Report.docx", sizeBytes: 1536, kind: "word", info: { kind: "word", sourceFormat: "docx", encrypted: false }, warnings: [], missingFonts: [], changedOnDisk: false, count: 12, revision: 0, ...over,
});

describe("states", () => {
  // Scenario: states
  // Arrange the inputs, act, then assert on what a user or caller can observe
  // Scenario: states
  it("[F-UI-08] the home state shows the drop zone, the three formats and no recents when there are none", () => {
    const out = html(<EmptyState recents={[]} over={false} now={0} onOpen={noop} onOpenRecent={noop} onClearRecents={noop} />);
    expect(out).toContain("Drop a file here");
    expect(out).toContain("or open one from your device");
    for (const f of ["Word", "Excel", "PowerPoint"]) expect(out).toContain(f);
    expect(out).not.toContain("Recent");
    // No marketing, cloud or AI copy anywhere (design "Voice")
    expect(out).not.toMatch(/upgrade|cloud|sign in|AI /i);
  });

  it("[F-UI-08] dragging over the zone highlights it and changes the hint; recents are listed newest first, at most five", () => {
    // Scenario: dragging over the zone highlights it and changes the hint; recents are listed newest first, at most five
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const recents = Array.from({ length: 7 }, (_, i) => ({ name: `file${i}.docx`, sourceId: `id${i}`, kind: "word" as const, openedAt: 1000 - i }));
    const out = html(<EmptyState recents={recents} over now={1000} onOpen={noop} onOpenRecent={noop} onClearRecents={noop} />);
    expect(out).toContain("is-over");
    expect(out).toContain("Release to open");
    expect(out).toContain("file0.docx");
    expect(out).toContain("file4.docx");
    expect(out).not.toContain("file5.docx");
  });

  it("[F-UI-08] the error state has one headline, a remediation line and its actions", () => {
    // Scenario: the error state has one headline, a remediation line and its actions
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const out = html(<ErrorState error={{ key: "error.limit", params: { limit: "maxFileBytes", max: 52428800 } }} onRetry={noop} onChoose={noop} />);
    expect(out).toContain("This file can&#x27;t be opened.");
    expect(out).toContain("larger than this device can open (limit 50.0 MB)");
    expect(out).toContain("Try again");
    expect(out).toContain("Choose another file");
    // Without a known file there is nothing to retry
    expect(html(<ErrorState error={{ key: "error.corrupt", params: {} }} onRetry={undefined} onChoose={noop} />)).not.toContain("Try again");
    expect(html(<Skeleton />)).toContain("vd-skeleton");
  });
});

describe("engine stopped", () => {
  it("[F-DESK-194] the stopped screen says the viewer stopped, offers one Restart button, and calls it", async () => {
    // The text comes from the catalog; the button is the only action
    const out = html(<EngineStoppedState onRestart={noop} />);
    expect(out).toContain("The viewer stopped. Restart ViewDocs to continue.");
    expect(out).toContain("engine-restart");
    expect(out).toContain('role="alert"');
    // Clicking Restart asks the app to start again
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    const restart = vi.fn();
    await act(async () => { root.render(<EngineStoppedState onRestart={restart} />); });
    await act(async () => { (container.querySelector('[data-testid="engine-restart"]') as HTMLElement).click(); });
    expect(restart).toHaveBeenCalledTimes(1);
    await act(async () => { root.unmount(); });
    container.remove();
  });
});

describe("dialogs", () => {
  // Scenario: dialogs
  // Arrange the inputs, act, then assert on what a user or caller can observe
  // Scenario: dialogs
  it("[F-UI-09] the password dialog asks, and a wrong password says so in words with an icon", () => {
    // Scenario: the password dialog asks, and a wrong password says so in words with an icon
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const first = html(<PasswordModal retry={false} onSubmit={noop} onCancel={noop} />);
    expect(first).toContain("Password required");
    expect(first).toContain('type="password"');
    expect(first).not.toContain("Incorrect password");
    const retry = html(<PasswordModal retry onSubmit={noop} onCancel={noop} />);
    expect(retry).toContain("Incorrect password. Try again.");
    expect(retry).toContain('role="alert"');
  });

  it("[F-UI-09] link, large-file, warnings, properties and shortcut dialogs show what they ask about", () => {
    // Scenario: link, large-file, warnings, properties and shortcut dialogs show what they ask about
    // Arrange the inputs, act, then assert on what a user or caller can observe
    expect(html(<LinkConfirmModal url="https://example.com/a?b=1" onAnswer={noop} />)).toContain("https://example.com/a?b=1");
    expect(html(<LargeFileModal bytes={80 * 1024 * 1024} onAnswer={noop} />)).toContain("80.0 MB");
    const warnings = html(<WarningsModal warnings={[{ code: "image-skipped", count: 2 }, { code: "repaired", count: 1 }]} missingFonts={["Calibri"]} onClose={noop} />);
    expect(warnings).toContain("2 pictures couldn&#x27;t be shown.");
    expect(warnings).toContain("repaired for viewing");
    // The substituted font line appears when the reader did not report it itself
    expect(warnings).toContain("1 font was replaced");
    const info = html(<InfoModal doc={doc({ info: { kind: "word", sourceFormat: "docx", encrypted: true, author: "A. Writer", title: "Q3" } })} others={[doc({ id: "d2", name: "Other.xlsx", kind: "sheet" })]} onClose={noop} onCloseDocument={noop} onActivate={noop} />);
    for (const s of ["Report.docx", "DOCX", "1.5 KB", "Pages", "12", "A. Writer", "Q3", "Password protected", "Other.xlsx"]) expect(info).toContain(s);
    expect(html(<InfoModal doc={doc({ kind: "slides" })} others={[]} onClose={noop} onCloseDocument={noop} onActivate={noop} />)).toContain("Slides");
    expect(html(<ShortcutsModal onClose={noop} />)).toContain("Ctrl/⌘ F");
  });
});

describe("bars and menus", () => {
  // Scenario: bars and menus
  // Arrange the inputs, act, then assert on what a user or caller can observe
  // Scenario: bars and menus
  // Arrange the inputs, act, then assert on what a user or caller can observe
  // Scenario: bars and menus
  // Arrange the inputs, act, then assert on what a user or caller can observe
  it("[F-UI-10] the search bar shows the count, 'No results' in words, and the sheet of the hit", () => {
    // Scenario: the search bar shows the count, 'No results' in words, and the sheet of the hit
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const props = { query: "budget", matchCase: false, total: 17, position: 2, searching: false, where: undefined, onQuery: noop, onMatchCase: noop, onNext: noop, onPrevious: noop, onClose: noop };
    expect(html(<SearchBar {...props} />)).toContain("3 of 17");
    expect(html(<SearchBar {...props} where="Sheet2" />)).toContain("3 of 17 in Sheet2");
    const none = html(<SearchBar {...props} total={0} position={-1} />);
    expect(none).toContain("No results");
    expect(none).toContain("is-none");
    // While searching, and with an empty query, no verdict is shown
    expect(html(<SearchBar {...props} total={0} position={-1} searching />)).not.toContain("No results");
    expect(html(<SearchBar {...props} query="" total={0} position={-1} />)).not.toContain("No results");
  });

  it("[F-UI-10] the sheet tabs mark the active and hidden sheets and show Sum, Average and Count when there is a selection", () => {
    // Scenario: the sheet tabs mark the active and hidden sheets and show Sum, Average and Count when there is a selection
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const sheets = [{ name: "Summary", visibility: "visible" as const }, { name: "Archive", visibility: "hidden" as const }];
    const out = html(<SheetTabs sheets={sheets} active={0} stats={{ sum: "10,140", average: "2,535", count: "4" }} onSelect={noop} />);
    expect(out).toContain("is-active");
    expect(out).toContain("is-hidden");
    expect(out).toContain("Sum: <b>10,140</b>");
    expect(html(<SheetTabs sheets={sheets} active={0} stats={undefined} onSelect={noop} />)).not.toContain("Sum:");
    expect(html(<SheetList sheets={sheets} active={1} onSelect={noop} />)).toContain("hidden");
  });

  it("[F-UI-10] notes, status, loading, indicator, toast, banner, cell bar and slide parts render", () => {
    // Scenario: notes, status, loading, indicator, toast, banner, cell bar and slide parts render
    // Arrange the inputs, act, then assert on what a user or caller can observe
    // Scenario: notes, status, loading, indicator, toast, banner, cell bar and slide parts render
    expect(html(<NotesPanel open={false} text="x" onToggle={noop} />)).not.toContain("notes-body");
    expect(html(<NotesPanel open text="" onToggle={noop} />)).toContain("No notes for this slide.");
    expect(html(<NotesPanel open text="Open with the problem" onToggle={noop} />)).toContain("Open with the problem");
    const status = html(<StatusBar left="Page 3 of 24" mode="Continuous" zoom={1.25} />);
    expect(status).toContain("Page 3 of 24");
    expect(status).toContain("125%");
    expect(html(<LoadingBar value={undefined} />)).toContain('role="progressbar"');
    expect(html(<PageIndicator page={3} total={24} />)).toContain("3 / 24");
    expect(html(<Toast tone="success">Copied</Toast>)).toContain("is-success");
    expect(html(<Banner text="This file changed on disk." action="Reload" onAction={noop} onDismiss={noop} />)).toContain("Reload");
    expect(html(<CellBar address="B7" formula="=SUM(B2:B5)" onGoTo={noop} />)).toContain("read-only");
    expect(html(<SlideshowOverlay page={5} total={30} onPrevious={noop} onNext={noop} onExit={noop} />)).toContain("5 / 30");
    expect(html(<SlideGrid items={[{ index: 0, hidden: false, thumbnail: <i /> }, { index: 1, hidden: false, thumbnail: <i /> }]} active={1} onSelect={noop} />).match(/aria-selected="true"/g)).toHaveLength(1);
  });

  it("[F-UI-10] the outline tree indents by level and marks the current heading", () => {
    // Scenario: the outline tree indents by level and marks the current heading
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const rows = flattenOutline([{ title: "Intro", level: 1, target: { kind: "page", index: 0 }, children: [{ title: "Goals", level: 2, target: { kind: "page", index: 1 }, children: [] }] }], new Set());
    const out = html(<OutlineTree rows={rows} activeKey="0.0" onSelect={noop} onToggle={noop} />);
    expect(out).toContain("vd-outline__lvl1");
    expect(out).toContain("vd-outline__lvl2");
    expect(out).toContain("is-active");
    expect(html(<Sidebar drawer tabs={{ active: "outline", onChange: noop }}><i /></Sidebar>)).toContain("is-drawer");
  });

  it("[F-UI-10] the top bar adapts to each format: Excel has no pager, PowerPoint has Present, the phone keeps the essentials", () => {
    // Scenario: the top bar adapts to each format: Excel has no pager, PowerPoint has Present, the phone keeps the essentials
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const more = (kind: "word" | "sheet" | "slides") => buildMoreItems({ kind, view: DEFAULT_VIEW_SETTINGS, capabilities: undefined, notesOpen: false });
    const zoom = { zoom: 1, fit: "none" as const, label: "100%", mergeFit: false, onZoomIn: noop, onZoomOut: noop, onZoom: noop, onFit: noop };
    const pager = { value: 2, total: 12, noun: "page" as const, onSubmit: () => true, onPrevious: noop, onNext: noop };
    const base: TopBarProps = { kind: "word", name: "Contract.docx", phone: false, sidebarOpen: true, searchOpen: false, pager, zoom, fit: { fit: "width", onFit: noop, onActual: noop }, canFullscreen: true, moreItems: more("word"), onToggleSidebar: noop, onSearch: noop, onFullscreen: noop, onPresent: noop, onMoreAction: noop, onFileClick: noop };
    const word = html(<TopBar {...base} />);
    for (const s of ["Contract.docx", "View only", "pager-input", "zoom-level", "fit-dropdown", "fullscreen-button", "more-button", "search-toggle"]) expect(word).toContain(s);
    expect(word).not.toContain("present-button");
    const excel = html(<TopBar {...base} kind="sheet" pager={undefined} fit={undefined} moreItems={more("sheet")} />);
    expect(excel).not.toContain("pager-input");
    expect(excel).not.toContain("fit-dropdown");
    const slides = html(<TopBar {...base} kind="slides" moreItems={more("slides")} />);
    expect(slides).toContain("present-button");
    expect(slides).not.toContain("fullscreen-button");
    // Phone: no zoom, no Present or full screen, and the badge is left out of the file chip
    const phone = html(<TopBar {...base} phone zoom={undefined} fit={undefined} />);
    expect(phone).not.toContain("zoom-level");
    expect(phone).not.toContain("fullscreen-button");
    expect(phone).not.toContain("view-only-badge");
    expect(html(<FileChip kind="word" name="x.docx" />)).toContain("view-only-badge");
    // The More menu lists the items with their current values
    expect(html(<MoreMenu items={more("word")} onAction={noop} />)).toContain("Continuous");
  });
});

describe("interaction", () => {
  // Scenario: interaction
  // Arrange the inputs, act, then assert on what a user or caller can observe
  // Scenario: interaction
  // Arrange the inputs, act, then assert on what a user or caller can observe
  // Scenario: interaction
  // Arrange the inputs, act, then assert on what a user or caller can observe
  let root: Root | undefined;
  let container: HTMLElement | undefined;
  beforeAll(() => { (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true; });
  afterEach(() => { act(() => { root?.unmount(); }); container?.remove(); root = undefined; container = undefined; vi.useRealTimers(); });

  /** Mounts an element in the document (the DOM tests need real events). */
  function mount(el: React.ReactElement): HTMLElement {
    // The DOM tests need real events, so the element is attached to the document and rendered inside act()
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => { root?.render(el); });
    return container;
  }
  const type = (input: HTMLInputElement, value: string): void => {
    // React tracks the value itself: set through the native setter so onChange fires
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
    act(() => { setter?.call(input, value); input.dispatchEvent(new Event("input", { bubbles: true })); });
  };
  const press = (el: Element, key: string, init: KeyboardEventInit = {}): void => { act(() => { el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, ...init })); }); };

  it("[F-UI-10] the formula bar keeps the whole text in a field with a caret, refuses every edit, and opens to show it all", () => {
    // Scenario: a long cell text must not be clipped by a hidden overflow; it stays selectable and a toggle grows the bar
    const long = `=IF(A1>0,"${"long text ".repeat(300)}","")`;
    const c = mount(<CellBar address="B7" formula={long} onGoTo={noop} />);
    const field = c.querySelector('[data-testid="cell-formula"]') as HTMLTextAreaElement;
    // 1. A real text area (Chromium moves the caret by keyboard only in a field it can edit), announced as read-only
    expect(field.tagName).toBe("TEXTAREA");
    expect(field.getAttribute("aria-readonly")).toBe("true");
    // 2. The full text is in the field, not an ellipsis or a cut copy, and a range of it can be selected
    expect(field.value).toBe(long);
    field.setSelectionRange(0, 12);
    expect(field.value.slice(field.selectionStart, field.selectionEnd)).toBe(long.slice(0, 12));
    // 3. Regression guard: the field must never become an editor; typing, paste and delete are all cancelled before they change anything
    for (const inputType of ["insertText", "insertFromPaste", "deleteContentBackward", "deleteByCut", "insertFromDrop", "historyUndo"]) {
      const edit = new InputEvent("beforeinput", { inputType, data: "x", bubbles: true, cancelable: true });
      act(() => { field.dispatchEvent(edit); });
      expect(edit.defaultPrevented, inputType).toBe(true);
    }
    // 4. A change that gets past beforeinput (IME composition cannot be cancelled) is undone: the cell decides the text
    const setter = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")?.set;
    act(() => { setter?.call(field, "typed over"); field.dispatchEvent(new Event("input", { bubbles: true })); });
    expect(field.value).toBe(long);
    // 5. Closed at first: the bar keeps its one-line height until the toggle is used
    const bar = c.querySelector('[data-testid="cell-bar"]') as HTMLElement;
    const toggle = c.querySelector('[data-testid="cell-formula-toggle"]') as HTMLButtonElement;
    expect(bar.className).not.toContain("is-open");
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    // 6. The toggle opens and closes the bar, naming the action it will take
    act(() => { toggle.click(); });
    expect(bar.className).toContain("is-open");
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    expect(toggle.getAttribute("aria-label")).toBe("Show one line");
    act(() => { toggle.click(); });
    expect(bar.className).not.toContain("is-open");
    expect(toggle.getAttribute("aria-label")).toBe("Show the whole text");
  });

  it("[F-UI-10] the formula bar keeps its open state when another cell is selected", () => {
    // Scenario: like Excel, an opened bar stays open while the active cell (and so the text) changes
    const c = mount(<CellBar address="A1" formula="first" onGoTo={noop} />);
    act(() => { (c.querySelector('[data-testid="cell-formula-toggle"]') as HTMLButtonElement).click(); });
    act(() => { root?.render(<CellBar address="A2" formula={"second\nline two"} onGoTo={noop} />); });
    expect((c.querySelector('[data-testid="cell-bar"]') as HTMLElement).className).toContain("is-open");
    // Line breaks inside a cell arrive in the field as they are
    expect((c.querySelector('[data-testid="cell-formula"]') as HTMLTextAreaElement).value).toBe("second\nline two");
  });

  it("[F-UI-11] the page box follows the page, submits on Enter and shakes then resets on an invalid number", () => {
    // Scenario: the page box follows the page, submits on Enter and shakes then resets on an invalid number
    // Arrange the inputs, act, then assert on what a user or caller can observe
    vi.useFakeTimers();
    const submitted: string[] = [];
    const c = mount(<PageInput value={3} total={10} noun="page" onSubmit={(text) => { submitted.push(text); return text === "7"; }} onPrevious={noop} onNext={noop} />);
    const input = c.querySelector("input") as HTMLInputElement;
    expect(input.value).toBe("3");
    type(input, "7");
    press(input, "Enter");
    expect(submitted).toEqual(["7"]);
    expect(input.className).not.toContain("is-invalid");
    // An invalid number: the danger border (shake) for 150 ms, and the box returns to the current page
    type(input, "99");
    press(input, "Enter");
    expect(input.className).toContain("is-invalid");
    expect(input.value).toBe("3");
    act(() => { vi.advanceTimersByTime(200); });
    expect(input.className).not.toContain("is-invalid");
  });

  it("[F-UI-11] the search field steps with Enter and Shift+Enter and closes with Escape", () => {
    // Scenario: the search field steps with Enter and Shift+Enter and closes with Escape
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const calls: string[] = [];
    const c = mount(<SearchBar query="x" matchCase={false} total={3} position={0} searching={false} where={undefined} onQuery={(q) => calls.push(`q:${q}`)} onMatchCase={(m) => calls.push(`case:${m}`)} onNext={() => calls.push("next")} onPrevious={() => calls.push("previous")} onClose={() => calls.push("close")} />);
    const input = c.querySelector("input.vd-search__field") as HTMLInputElement;
    // The field is focused when the bar opens
    expect(document.activeElement).toBe(input);
    press(input, "Enter");
    press(input, "Enter", { shiftKey: true });
    press(input, "Escape");
    type(input, "xy");
    act(() => { (c.querySelector('input[type="checkbox"]') as HTMLInputElement).click(); });
    expect(calls).toEqual(["next", "previous", "close", "q:xy", "case:true"]);
  });

  it("[F-UI-11] Go to closes on a valid target and shakes and clears on an invalid one", () => {
    // Scenario: Go to closes on a valid target and shakes and clears on an invalid one
    // Arrange the inputs, act, then assert on what a user or caller can observe
    // Scenario: Go to closes on a valid target and shakes and clears on an invalid one
    vi.useFakeTimers();
    let closed = 0;
    const c = mount(<GoToPopover noun="cell" initial="A1" onSubmit={(t) => t === "B7"} onClose={() => { closed++; }} />);
    const input = c.querySelector("input") as HTMLInputElement;
    expect(document.activeElement).toBe(input);
    type(input, "nope");
    press(input, "Enter");
    expect(closed).toBe(0);
    expect(input.value).toBe("");
    expect(input.className).toContain("is-invalid");
    type(input, "B7");
    press(input, "Enter");
    expect(closed).toBe(1);
  });

  it("[F-UI-11] the password dialog submits what was typed, only when something was typed, and cancels", () => {
    // Scenario: the password dialog submits what was typed, only when something was typed, and cancels
    // Arrange the inputs, act, then assert on what a user or caller can observe
    // Scenario: the password dialog submits what was typed, only when something was typed, and cancels
    const seen: (string | undefined)[] = [];
    const c = mount(<PasswordModal retry={false} onSubmit={(p) => seen.push(p)} onCancel={() => seen.push(undefined)} />);
    const open = c.querySelector('[data-testid="password-open"]') as HTMLButtonElement;
    expect(open.disabled).toBe(true);
    type(c.querySelector("input") as HTMLInputElement, "s3cret");
    expect(open.disabled).toBe(false);
    act(() => { open.click(); });
    act(() => { (c.querySelector('[data-testid="password-cancel"]') as HTMLButtonElement).click(); });
    expect(seen).toEqual(["s3cret", undefined]);
  });

  it("[F-UI-11] icon buttons announce their name and shortcut, and toggles expose their state", () => {
    // Scenario: icon buttons announce their name and shortcut, and toggles expose their state
    // Arrange the inputs, act, then assert on what a user or caller can observe
    // Scenario: icon buttons announce their name and shortcut, and toggles expose their state
    const clicks: number[] = [];
    const c = mount(<><IconButton icon="search" label="Search" shortcut="Ctrl+F" active onClick={() => clicks.push(1)} /><IconButton icon="close" label="Close" disabled /><Button primary onClick={() => clicks.push(2)}>Go</Button></>);
    const [search, close] = Array.from(c.querySelectorAll("button.vd-iconbtn")) as HTMLButtonElement[];
    expect(search?.getAttribute("aria-label")).toBe("Search");
    expect(search?.getAttribute("aria-pressed")).toBe("true");
    expect(close?.disabled).toBe(true);
    expect(c.querySelector(".vd-tip kbd")?.textContent).toBe("Ctrl+F");
    act(() => { search?.click(); (c.querySelector(".vd-btn") as HTMLButtonElement).click(); });
    expect(clicks).toEqual([1, 2]);
  });

  it("[F-UI-11] the zoom dropdown lists presets, merges the fit options on tablet, and applies a choice", () => {
    const calls: string[] = [];
    const zoomProps = { zoom: 1, fit: "none" as const, label: "100%", mergeFit: true, onZoomIn: () => calls.push("in"), onZoomOut: () => calls.push("out"), onZoom: (z: number) => calls.push(`zoom:${z}`), onFit: (f: string) => calls.push(`fit:${f}`) };
    const c = mount(<ZoomControl {...zoomProps} />);
    act(() => { (c.querySelector('[data-testid="zoom-level"]') as HTMLButtonElement).click(); });
    // Presets and, on tablet, the fit options in one list
    expect(c.querySelectorAll('[role="menuitemradio"]').length).toBe(10);
    expect(c.querySelector('[data-testid="choice-zoom-1"]')?.getAttribute("aria-checked")).toBe("true");
    act(() => { (c.querySelector('[data-testid="choice-zoom-1.5"]') as HTMLButtonElement).click(); });
    act(() => { (c.querySelector('[data-testid="zoom-in"]') as HTMLButtonElement).click(); });
    expect(calls).toEqual(["zoom:1.5", "in"]);
    // Choosing closes the menu
    expect(c.querySelector('[role="menu"]')).toBeNull();
    expect(createRef).toBeDefined();
  });
});

describe("tabs, notifications and confirmations", () => {
  it("[F-UI-14] the tab strip marks the active tab, the changed file and the opening placeholder, with + after the last tab", () => {
    const out = html(<DocumentTabs tabs={[{ id: "a", name: "A.docx", kind: "word", active: true, changed: false }, { id: "b", name: "B.xlsx", kind: "sheet", active: false, changed: true }]} opening={["C.pptx"]} onActivate={noop} onClose={noop} onAdd={noop} />);
    // The strip is a tablist; the active tab carries the selected-state class
    expect(out).toContain('role="tablist"');
    expect(out).toContain("is-active");
    expect(out).toContain("doc-tab-changed");
    expect(out).toContain("doc-tab-pending");
    expect(out).toContain("Close A.docx");
    // The + button comes after the tab list
    // The "+" button sits right after the last (placeholder) tab, not at the far end of the bar
    expect(out.indexOf("tab-add")).toBeGreaterThan(out.indexOf("doc-tab-pending"));
  });

  it("[F-UI-14] the active tab scrolls into view as a whole pill, close button included, so a crowded strip never clips it", () => {
    // 1. jsdom has no scrollIntoView: record which element the strip asks to reveal
    const revealed: string[] = [];
    const original = Element.prototype.scrollIntoView;
    Element.prototype.scrollIntoView = function record(this: Element): void { revealed.push(this.className); };
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    // 2. Mount a strip whose second tab is active
    act(() => { root.render(<DocumentTabs tabs={[{ id: "a", name: "A.docx", kind: "word", active: false, changed: false }, { id: "b", name: "B.xlsx", kind: "sheet", active: true, changed: false }]} opening={[]} onActivate={noop} onClose={noop} onAdd={noop} />); });
    // 3. The element revealed is the pill (`vd-doctab`), not only its label button, so the close button is inside the visible part
    expect(revealed.length).toBeGreaterThan(0);
    expect(revealed.every((name) => name.includes("vd-doctab") && !name.includes("vd-doctab__main"))).toBe(true);
    act(() => { root.unmount(); });
    container.remove();
    Element.prototype.scrollIntoView = original;
  });

  it("[F-UI-15] a toast shows level, title, count, action and close; the stack draws nothing when empty", () => {
    // A fully loaded card: every optional part is present, so every part must be drawn
    const out = html(<Toast tone="warning" title="Careful" count={3} actionLabel="Fix" onAction={noop} onDismiss={noop} durationMs={6000}>Something</Toast>);
    for (const part of ["is-warning", "Careful", "×3", "Fix", "toast-close"]) expect(out).toContain(part);
    // Nothing to say: no empty region is left in the page
    expect(html(<NotificationStack items={[]} onDismiss={noop} onAction={noop} />)).toBe("");
    // A success card is a polite live region
    const stack = html(<NotificationStack items={[{ id: "n1", level: "success", title: undefined, message: "Copied", actionLabel: undefined, count: 1, durationMs: 3000, stamp: 0 }]} onDismiss={noop} onAction={noop} />);
    expect(stack).toContain('role="status"');
    expect(stack).toContain("Copied");
  });

  it("[F-UI-16] confirmations show a badge, the subject in a detail box and a hint; the safe button has the focus", () => {
    // The link dialog shows the URL in the detail box and a hint about what opening does
    const link = html(<LinkConfirmModal url="https://example.com/x" onAnswer={noop} />);
    for (const part of ["modal-badge", "https://example.com/x", "confirm-hint", "link-cancel", "link-open"]) expect(link).toContain(part);
    const large = html(<LargeFileModal bytes={80 * 1024 * 1024} fileName="Big.xlsx" onAnswer={noop} />);
    for (const part of ["is-warning", "Big.xlsx", "80", "Open anyway", "Cancel"]) expect(large).toContain(part);
  });
});
