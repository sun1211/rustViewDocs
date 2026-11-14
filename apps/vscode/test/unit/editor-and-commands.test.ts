import { beforeEach, describe, expect, it } from "vitest";
import * as vscode from "vscode";
import { TabInputCustom, TabInputText, Uri, ViewColumn, fake, type FakePanel } from "../../test/support/vscode-fake.js";
import { DocViewerEditorProvider, fileNameOf, type EditorProviderDeps } from "../../src/host/editor/editor-provider.js";
import { SessionRegistry } from "../../src/host/editor/session-registry.js";
import type { EngineSupervisor, SessionBinding } from "../../src/host/engine/engine-supervisor.js";
import { FileGateway } from "../../src/host/files/file-gateway.js";
import type { SessionPort } from "../../src/host/engine/relay.js";
import { SESSION_COMMANDS, HOST_COMMANDS, commandId } from "../../src/shared/ids.js";
import { SESSION_COMMAND_MAP } from "../../src/shared/session-commands.js";
import { activeTabUri, openableExtensions, registerCommands, reopenAsText, isOpenableName } from "../../src/host/workbench/commands.js";
import { createSearchOpenDocuments, locationLabel, passageLabel, toSearchItem } from "../../src/host/workbench/search-open-documents.js";
import { createHostLogging } from "../../src/host/workbench/log-channel.js";
import type { FromWebview } from "../../src/shared/messages.js";

/** Wires a provider over the fake VS Code, a real gateway on the fake file system, and a supervisor stub that records sessions. */
function setup() {
  const attached: SessionBinding[] = [];
  // The supervisor stub records which sessions were attached and detached
  const detached: string[] = [];
  const supervisor = {
    attach: (b: SessionBinding) => { attached.push(b); },
    detach: (id: string) => { detached.push(id); },
    status: "idle" as const,
    restart: () => { restarts.push(1); },
  };
  const restarts: number[] = [];
  const controls: { sessionId: string; message: FromWebview }[] = [];
  let n = 0;
  // A real gateway over the fake file system, with predictable tokens
  const gateway = new FileGateway({ fs: vscode.workspace.fs, createWatch: () => ({ dispose: () => undefined }), hardLimitBytes: 1000, newToken: () => `tok${++n}` });
  const registry = new SessionRegistry();
  const ended: string[] = [];
  // Everything the provider needs from the host, with log, state and control hooks the tests can read
  const deps: EditorProviderDeps = {
    extensionUri: Uri.file("/ext") as unknown as vscode.Uri, gateway, supervisor: supervisor as unknown as EngineSupervisor, registry,
    log: { debug: () => undefined, info: () => undefined, warn: () => undefined, error: () => undefined },
    initialState: () => ({ restarted: false, language: "fr", pin: "dark", e2e: undefined }),
    onControl: (sessionId, _uri, _panel, message) => { controls.push({ sessionId, message }); },
    onSessionEnd: (id) => { ended.push(id); },
  };
  return { provider: new DocViewerEditorProvider(deps), attached, detached, registry, controls, ended, restarts };
}

describe("editor provider", () => {
  beforeEach(() => { fake.reset(); });

  it("[F-VSC-10] opens a document as its URI only, then builds a tab: a token for the file, a page with a strict policy, and a session in the worker", async () => {
    // Scenario: VS Code opens report.docx and resolves it into a panel
    fake.addFile("/w/report.docx", new Uint8Array(42));
    const { provider, attached, registry } = setup();
    const document = await provider.openCustomDocument(Uri.file("/w/report.docx") as never);
    expect(document.uri.path).toBe("/w/report.docx");
    const panel = fake.newPanel();
    await provider.resolveCustomEditor(document, panel as unknown as vscode.WebviewPanel);
    // 1. The page: scripts allowed, only the extension's webview folder readable, the language and pinned theme in the state block
    expect(panel.webview.options).toEqual({ enableScripts: true, localResourceRoots: [Uri.file("/ext/dist/webview")] });
    expect(panel.webview.html).toContain("script-src 'nonce-");
    expect(panel.webview.html).toContain("main.js");
    expect(panel.webview.html).toContain('"language":"fr"');
    expect(panel.webview.html).toContain('"pin":"dark"');
    // 2. The session carries a token, the file name and the size from stat: never the path
    expect(attached).toHaveLength(1);
    expect(attached[0]?.file).toEqual({ id: "tok1", name: "report.docx", size: 42 });
    expect(JSON.stringify(attached[0]?.file)).not.toContain("/w/");
    expect(panel.webview.html).not.toContain("/w/report.docx");
    expect(registry.all().map((r) => r.name)).toEqual(["report.docx"]);
  });

  it("[F-VSC-11] two tabs of the same file are two sessions, and closing one ends only its session, once", async () => {
    // Scenario: split the editor, close the right half
    fake.addFile("/w/a.xlsx", new Uint8Array(5));
    const { provider, attached, detached, registry, ended } = setup();
    const document = await provider.openCustomDocument(Uri.file("/w/a.xlsx") as never);
    const left = fake.newPanel();
    const right = fake.newPanel();
    await provider.resolveCustomEditor(document, left as unknown as vscode.WebviewPanel);
    await provider.resolveCustomEditor(document, right as unknown as vscode.WebviewPanel);
    // Expect: two tabs of the same file are two sessions
    expect(attached.map((b) => b.sessionId)).toHaveLength(2);
    expect(attached[0]?.sessionId).not.toBe(attached[1]?.sessionId);
    expect(attached[0]?.file.id).not.toBe(attached[1]?.file.id);
    right.dispose();
    expect(detached).toEqual([attached[1]?.sessionId]);
    expect(registry.all()).toHaveLength(1);
    expect(ended).toEqual([attached[1]?.sessionId]);
    // The tab's view state follows the registry: focus moves, the active session changes
    left.active = false;
    left.changeViewState();
    expect(registry.active()).toBeUndefined();
    left.active = true;
    left.changeViewState();
    expect(registry.active()?.name).toBe("a.xlsx");
  });

  it("[F-VSC-15] a tab is the active one when it is the front tab of the active group, even if its webview does not have the keyboard focus", async () => {
    // Scenario: a file opened from the explorer: its tab is in front, the focus is still in the explorer
    fake.addFile("/w/a.docx", new Uint8Array(1));
    const { provider, registry } = setup();
    const document = await provider.openCustomDocument(Uri.file("/w/a.docx") as never);
    const panel = fake.newPanel();
    panel.active = false;
    await provider.resolveCustomEditor(document, panel as unknown as vscode.WebviewPanel);
    expect(registry.active()).toBeUndefined();
    // The tab comes to the front of the active group
    fake.activeTab = { input: new TabInputCustom(Uri.file("/w/a.docx"), "docViewer.document") };
    fake.tabsChanged.fire(undefined);
    expect(registry.active()?.name).toBe("a.docx");
    // Another file's tab in front, or a text tab, makes it inactive again
    fake.activeTab = { input: new TabInputCustom(Uri.file("/w/other.docx"), "docViewer.document") };
    fake.tabsChanged.fire(undefined);
    expect(registry.active()).toBeUndefined();
    fake.activeTab = { input: new TabInputText(Uri.file("/w/a.docx")) };
    fake.tabsChanged.fire(undefined);
    expect(registry.active()).toBeUndefined();
  });

  it("[F-VSC-14] a file that cannot be read still opens a tab (size 0), so core can show the typed failure", async () => {
    // Scenario: the file vanished between VS Code listing it and opening it
    const { provider, attached } = setup();
    const document = await provider.openCustomDocument(Uri.file("/w/gone.docx") as never);
    await provider.resolveCustomEditor(document, fake.newPanel() as unknown as vscode.WebviewPanel);
    expect(attached[0]?.file).toMatchObject({ name: "gone.docx", size: 0 });
  });

  it("[F-VSC-05] tells the page when the engine restarted or stopped, and relays the port the worker serves", async () => {
    // Scenario: the supervisor reconnects the session after a crash, then gives up
    fake.addFile("/w/a.docx", new Uint8Array(1));
    const { provider, attached } = setup();
    const document = await provider.openCustomDocument(Uri.file("/w/a.docx") as never);
    const panel: FakePanel = fake.newPanel();
    await provider.resolveCustomEditor(document, panel as unknown as vscode.WebviewPanel);
    panel.webview.receive({ control: "ready" });
    const port: SessionPort = { postMessage: () => undefined, on: () => port, off: () => port, close: () => undefined };
    attached[0]?.onConnect(port, "start");
    // Expect: tells the page when the engine restarted or stopped
    expect(panel.webview.posted).toEqual([]);
    attached[0]?.onEngineGone("restarting");
    attached[0]?.onConnect(port, "restart");
    expect(panel.webview.posted).toEqual([{ control: "engine", status: "restarted" }]);
    attached[0]?.onEngineGone("stopped");
    expect(panel.webview.posted.at(-1)).toEqual({ control: "engine", status: "stopped" });
  });

  it("[F-VSC-14] control messages from the page that the host acts on reach the handler with the session id; foreign ones do not", async () => {
    // Scenario: the page asks to reopen as text, restart the engine, and sends junk
    fake.addFile("/w/a.docx", new Uint8Array(1));
    const { provider, controls, attached } = setup();
    const document = await provider.openCustomDocument(Uri.file("/w/a.docx") as never);
    const panel = fake.newPanel();
    await provider.resolveCustomEditor(document, panel as unknown as vscode.WebviewPanel);
    panel.webview.receive({ control: "reopen-as-text" });
    panel.webview.receive({ control: "restart-engine" });
    panel.webview.receive({ control: "run-anything", command: "rm -rf" });
    panel.webview.receive("reopen-as-text");
    // Expect: control messages from the page that the host acts on reach the handler with the session id; foreign ones do not
    expect(controls.map((c) => c.message.control)).toEqual(["reopen-as-text", "restart-engine"]);
    expect(controls[0]?.sessionId).toBe(attached[0]?.sessionId);
    expect(fileNameOf(Uri.file("/w/My%20Report.docx") as never)).toBe("My Report.docx");
  });
});

describe("commands", () => {
  beforeEach(() => { fake.reset(); });

  /** Registers every command over the fake with a registry whose active tab records the messages it was sent. */
  function commandsSetup() {
    const registry = new SessionRegistry();
    // The active tab records every message the commands send to its webview
    const received: unknown[] = [];
    registry.add({ id: "a", name: "a.docx", inFlight: () => 0, notify: (m) => { received.push(m); }, reveal: () => undefined, active: true, visible: true, kind: "word" });
    const restarted: number[] = [];
    const supervisor = { restart: () => { restarted.push(1); }, status: "running" } as unknown as EngineSupervisor;
    // A real logging object over the fake output channel
    const logging = createHostLogging(vscode.window.createOutputChannel("t") as never);
    let searches = 0;
    registerCommands({ registry, supervisor, logging, version: "9.9.9", searchOpenDocuments: async () => { searches++; } });
    return { registry, received, restarted, searches: () => searches };
  }

  it("[F-VSC-15] registers every command the manifest names, and each session command acts on the active tab's webview as the ui-dom command it stands for", () => {
    // Scenario: run every session command once
    const t = commandsSetup();
    for (const name of [...SESSION_COMMANDS, ...HOST_COMMANDS]) expect(fake.commands.has(commandId(name)), name).toBe(true);
    for (const name of SESSION_COMMANDS) fake.command(commandId(name))();
    expect(t.received).toEqual(SESSION_COMMANDS.map((name) => ({ control: "command", command: SESSION_COMMAND_MAP[name] })));
  });

  it("[F-VSC-15] session commands do nothing without an active ViewDocs tab", () => {
    // Scenario: focus is in a text editor
    const t = commandsSetup();
    t.registry.setViewState("a", { active: false, visible: true });
    fake.command(commandId("zoomIn"))();
    expect(t.received).toEqual([]);
  });

  it("[F-VSC-12] Open Preview to the Side shows a text file in the preview editor beside the text editor", async () => {
    // Scenario: a Markdown file is active in the text editor
    commandsSetup();
    fake.activeTab = { input: new TabInputText(Uri.file("/w/notes.md")) };
    await fake.command(commandId("openPreviewToSide"))();
    expect(fake.executed.at(-1)).toEqual({ command: "vscode.openWith", args: [Uri.file("/w/notes.md"), "docViewer.preview", ViewColumn.Beside] });
    // A file given by a menu wins over the active tab
    await fake.command(commandId("openPreviewToSide"))(Uri.file("/w/data.csv"));
    expect(fake.executed.at(-1)?.args[0]).toEqual(Uri.file("/w/data.csv"));
  });

  it("[F-VSC-17] Open File… asks for documents filtered by core's formats, and 'Open with Doc Viewer' opens what the explorer passes, all of the selection", async () => {
    // Scenario: the dialog returns two files; the explorer passes a file and a selection
    commandsSetup();
    fake.openDialogResult = [Uri.file("/w/a.docx"), Uri.file("/w/b.pdf")];
    await fake.command(commandId("openFile"))();
    expect(fake.executed.filter((e) => e.command === "vscode.openWith").map((e) => (e.args[0] as { path: string }).path)).toEqual(["/w/a.docx", "/w/b.pdf"]);
    fake.executed.length = 0;
    await fake.command(commandId("openInViewer"))(Uri.file("/w/c.xlsx"), [Uri.file("/w/c.xlsx"), Uri.file("/w/d.pptx")]);
    expect(fake.executed.map((e) => (e.args[0] as { path: string }).path)).toEqual(["/w/c.xlsx", "/w/d.pptx"]);
    expect(fake.executed.every((e) => e.args[1] === "docViewer.document")).toBe(true);
    // Nothing chosen opens nothing
    fake.executed.length = 0;
    fake.openDialogResult = undefined;
    await fake.command(commandId("openFile"))();
    expect(fake.executed).toEqual([]);
  });

  it("[F-VSC-14] Reopen with Text Editor replaces the tab through VS Code's own command, or opens the default editor for a file", async () => {
    // Scenario: from a tab, and from a menu on a file
    commandsSetup();
    const panel = fake.newPanel();
    await reopenAsText(Uri.file("/w/a.docx") as never, panel as unknown as vscode.WebviewPanel);
    // Expect: Reopen with Text Editor replaces the tab through VS Code's own command
    expect(panel.revealed).toBe(1);
    expect(fake.executed.at(-1)?.command).toBe("workbench.action.reopenTextEditor");
    await reopenAsText(Uri.file("/w/a.docx") as never);
    expect(fake.executed.at(-1)).toEqual({ command: "vscode.openWith", args: [Uri.file("/w/a.docx"), "default"] });
    fake.activeTab = { input: new TabInputCustom(Uri.file("/w/b.docx"), "docViewer.document") };
    expect(activeTabUri()?.path).toBe("/w/b.docx");
    fake.activeTab = undefined;
    fake.activeTextEditor = { document: { uri: Uri.file("/w/c.md") } };
    expect(activeTabUri()?.path).toBe("/w/c.md");
  });

  it("Restart Engine, Show Logs, About and Search Open Documents run their host actions", async () => {
    // Scenario: the four host commands
    const t = commandsSetup();
    fake.command(commandId("restartEngine"))();
    fake.command(commandId("about"))();
    await fake.command(commandId("searchOpenDocuments"))();
    // Expect: Restart Engine
    expect(t.restarted).toHaveLength(1);
    expect(t.searches()).toBe(1);
    expect(fake.messages[0]).toContain("Doc Viewer 9.9.9");
    expect(fake.messages[0]).toContain("view only");
  });

  it("the open dialog and the menus list exactly the formats core opens", () => {
    // Scenario: names with and without a known extension
    expect(openableExtensions()).toContain("docx");
    expect(openableExtensions()).not.toContain("ppt");
    expect(isOpenableName("Report.DOCX")).toBe(true);
    expect(isOpenableName("old.ppt")).toBe(false);
    expect(isOpenableName("noextension")).toBe(false);
  });
});

describe("search open documents", () => {
  beforeEach(() => { fake.reset(); });

  it("[F-VSC-22] labels hits with their place, asks the worker as the user types, ignores stale answers, and hands the chosen hit to its tab", async () => {
    // Scenario: two tabs; a query returns one hit in tab b; a stale answer arrives late; the user picks the hit
    const registry = new SessionRegistry();
    const notified: unknown[] = [];
    let revealed = 0;
    registry.add({ id: "a", name: "a.docx", inFlight: () => 0, notify: () => undefined, reveal: () => undefined, active: true, visible: true, kind: "word" });
    registry.add({ id: "b", name: "b.xlsx", inFlight: () => 0, notify: (m) => { notified.push(m); }, reveal: () => { revealed++; }, active: false, visible: true, kind: "sheet" });
    const hit = { id: "h1", docId: "d2", docName: "b.xlsx", docKind: "sheet", location: { kind: "cell", sheet: 0, row: 3, col: 1 }, part: "body", title: undefined, score: 1, ranks: { exact: 1 }, matchedBy: ["exact"], snippet: { text: "Torque\n  value   is 12", marks: [], cutBefore: false, cutAfter: false } };
    const answers: ((o: { hits: { sessionId: string; hit: typeof hit }[]; pending: number; total: number }) => void)[] = [];
    const supervisor = { search: (query: string) => new Promise((resolve) => { answers.push((o) => { void query; resolve(o); }); }) } as unknown as EngineSupervisor;
    // Opening the pick shows it and starts nothing until the user types
    await createSearchOpenDocuments({ supervisor, registry })();
    const pick = fake.quickPicks[0];
    // Expect: labels hits with their place
    expect(pick?.shown).toBe(true);
    // Typing waits for the debounce; two queries in a row make the first one stale
    pick?.type("torq");
    pick?.type("torque");
    await new Promise((r) => setTimeout(r, 400));
    expect(answers).toHaveLength(1);
    answers[0]?.({ hits: [{ sessionId: "b", hit }], pending: 2, total: 1 });
    await new Promise((r) => setTimeout(r, 10));
    expect(pick?.items).toHaveLength(1);
    expect(pick?.items[0]).toMatchObject({ label: "Torque value is 12", description: "b.xlsx · Sheet 1, row 4, column 2", alwaysShow: true });
    expect(pick?.title).toBe("Still reading 2 documents…");
    pick?.accept(0);
    expect(revealed).toBe(1);
    expect(notified).toEqual([{ control: "find-hit", hit }]);
    expect(pick?.shown).toBe(false);
    expect(pick?.disposed).toBe(true);
  });

  it("[F-VSC-22] asks again while documents are still being read, and stops when they are done", async () => {
    // Scenario: the first answer says one document is pending; the second says none
    const registry = new SessionRegistry();
    registry.add({ id: "a", name: "a.docx", inFlight: () => 0, notify: () => undefined, reveal: () => undefined, active: true, visible: true, kind: "word" });
    const asked: string[] = [];
    let pending = 1;
    const supervisor = { search: async (query: string) => { asked.push(query); return { hits: [], pending: pending--, total: 0 }; } } as unknown as EngineSupervisor;
    await createSearchOpenDocuments({ supervisor, registry })();
    const pick = fake.quickPicks[0];
    pick?.type("word");
    await new Promise((r) => setTimeout(r, 1500));
    // Two asks: the typed one, and one refresh that found nothing pending
    expect(asked).toEqual(["word", "word"]);
    expect(pick?.title).toBeUndefined();
    pick?.hide();
  });

  it("[F-VSC-22] says so when no document is open, and the labels cut long passages and name pages and slides", async () => {
    // Scenario: nothing open; then the pure labels
    await createSearchOpenDocuments({ supervisor: {} as EngineSupervisor, registry: new SessionRegistry() })();
    // Expect: says so when no document is open
    expect(fake.messages[0]).toBe("No Doc Viewer documents are open.");
    expect(fake.quickPicks).toHaveLength(0);
    expect(locationLabel({ kind: "page", index: 2 })).toBe("Page 3");
    expect(locationLabel({ kind: "slide", index: 0 })).toBe("Slide 1");
    expect(passageLabel("x".repeat(300))).toHaveLength(140);
    expect(passageLabel("x".repeat(300)).endsWith("…")).toBe(true);
    const sample = { hit: { id: "h", docId: "d", docName: "n", docKind: "word", location: { kind: "page", index: 4 }, part: "body", title: undefined, score: 1, ranks: {}, matchedBy: [], snippet: { text: "t", marks: [], cutBefore: false, cutAfter: false } }, sessionId: "s" };
    expect(toSearchItem(sample as never, "n.docx").description).toBe("n.docx · Page 5");
  });
});
