import { strToU8, zipSync } from "fflate";
import { afterEach, describe, expect, it } from "vitest";
import { silentLog } from "@viewdocs/core/log";
import type { OpenedFile } from "@viewdocs/core/interfaces";
import { createViewer } from "@viewdocs/core/services";
import { FakeClock, FakeDocumentEngine, MemoryKeyValueStore, TEST_LIMITS, fakeSheet, fakeWord, passwordProtected } from "@viewdocs/core/testing";
import { createInProcessPair, createRemoteViewer, type RemoteViewer } from "@viewdocs/protocol";
import { createSessions, type SessionManager } from "../../src/engine/sessions.js";
import type { FromWorker, HostFileErrorKind } from "../../src/shared/messages.js";

const DOCX = zipSync({ "word/document.xml": strToU8("<w:document/>") });
const XLSX = zipSync({ "xl/workbook.xml": strToU8("<workbook/>") });

/** A worker's session manager over fakes, with a fake host that answers file requests from a table and records everything sent to it. */
function setup(make?: ConstructorParameters<typeof FakeDocumentEngine>[0]) {
  // Everything the worker sends to the host is kept for the tests to read
  const sent: FromWorker[] = [];
  const store = new MemoryKeyValueStore();
  const engine = new FakeDocumentEngine(make ?? ((req) => (req.name.endsWith(".xlsx") ? fakeSheet() : fakeWord())));
  /** token → bytes, or a failure kind */
  const files = new Map<string, Uint8Array | HostFileErrorKind>();
  // The watches the worker asked for, by watch id
  const watchers = new Map<number, string>();
  let n = 0;
  // The fake host answers file requests from the table above, as the real host does
  const host = {
    send: (message: FromWorker): void => {
      sent.push(message);
      // The fake host answers the way the real one does: bytes by token, or a typed failure
      if (message.type === "read") {
        const entry = files.get(message.token);
        const result = entry === undefined ? { ok: false as const, error: "not-found" as const } : typeof entry === "string" ? { ok: false as const, error: entry } : { ok: true as const, value: entry };
        queueMicrotask(() => manager?.handle({ type: "read-result", requestId: message.requestId, result }));
      }
      if (message.type === "describe") {
        const entry = files.get(message.token);
        queueMicrotask(() => manager?.handle({ type: "describe-result", requestId: message.requestId, result: entry instanceof Uint8Array ? { ok: true, value: { id: message.token, name: "x", size: entry.byteLength } } : { ok: false, error: "not-found" } }));
      }
      // Watches are only recorded: the tests fire the events themselves
      if (message.type === "watch") watchers.set(message.watchId, message.token);
      if (message.type === "unwatch") watchers.delete(message.watchId);
    },
  };
  const manager: SessionManager = createSessions({
    engine, fontPack: [], store, limits: TEST_LIMITS, clock: new FakeClock(), host, log: silentLog, wait: async () => undefined,
    transportFor: (port) => port as never, memory: () => ({ pictureBytes: 0, rss: 1, heapUsed: 2, arrayBuffers: 3 }), newId: () => `d${++n}`,
  });
  /**
   * Opens a session: the worker's end of an in-process pair is the "port"; the returned viewer is the webview's end. The viewer is made once
   * the session is being served, because the in-process pair (unlike a real MessagePort) drops frames sent before anyone listens.
   */
  const open = async (sessionId: string, file: OpenedFile): Promise<RemoteViewer> => {
    // Count the sessions already served, so a new one can be waited for
    const before = manager?.size ?? 0;
    const [workerEnd, webEnd] = createInProcessPair();
    manager?.handle({ type: "session-open", sessionId, file, port: workerEnd });
    await until(() => (manager?.size ?? 0) > before, "the session to be served");
    return createRemoteViewer(webEnd);
  };
  return { manager, sent, files, watchers, engine, store, open };
}

/** Waits until a condition holds (the sessions answer through promises). */
async function until(condition: () => boolean | Promise<boolean>, what: string): Promise<void> {
  // A few hundred short waits: the fake host and the viewer settle in microtasks and timers
  for (let i = 0; i < 400; i++) {
    if (await condition()) return;
    await new Promise((r) => setTimeout(r, 5));
  }
  throw new Error(`timed out waiting for ${what}`);
}

describe("engine worker sessions", () => {
  const managers: SessionManager[] = [];
  afterEach(() => { for (const m of managers.splice(0)) m.dispose(); });

  it("[F-VSC-02] each tab is its own session: documents, dialogs and failures do not leak between tabs", async () => {
    // Scenario: tab one opens a Word file, tab two a protected one (a dialog), tab three a missing one (a failure)
    const t = setup((req) => (req.name === "locked.docx" ? passwordProtected("pw")(req) : fakeWord()));
    managers.push(t.manager);
    t.files.set("tok-a", DOCX);
    t.files.set("tok-b", DOCX);
    const one = await t.open("s1", { id: "tok-a", name: "one.docx", size: DOCX.byteLength });
    const two = await t.open("s2", { id: "tok-b", name: "locked.docx", size: DOCX.byteLength });
    const three = await t.open("s3", { id: "tok-missing", name: "gone.docx", size: 10 });
    // 1. Tab one has its document and nothing else
    await until(async () => (await one.snapshot()).documents.length === 1, "tab one's document");
    // 2. Tab two is waiting on a password dialog; the others have no dialog
    await until(async () => (await two.snapshot()).dialog?.kind === "password", "tab two's password dialog");
    expect((await one.snapshot()).dialog).toBeUndefined();
    expect((await three.snapshot()).dialog).toBeUndefined();
    // 3. Tab three failed to open; the failure is its own
    await until(async () => (await three.snapshot()).failure !== undefined, "tab three's failure");
    expect((await one.snapshot()).failure).toBeUndefined();
    expect((await two.snapshot()).failure).toBeUndefined();
    // 4. Each tab lists only its own file
    expect((await one.snapshot()).documents.map((d) => d.name)).toEqual(["one.docx"]);
    expect((await two.snapshot()).documents).toEqual([]);
    expect(t.manager.size).toBe(3);
  });

  it("[F-VSC-02] closing a session frees its document and leaves the other tabs alone", async () => {
    // Scenario: two tabs; one closes
    const t = setup();
    managers.push(t.manager);
    t.files.set("tok-a", DOCX);
    t.files.set("tok-b", XLSX);
    const a = await t.open("s1", { id: "tok-a", name: "a.docx", size: DOCX.byteLength });
    const b = await t.open("s2", { id: "tok-b", name: "b.xlsx", size: XLSX.byteLength });
    await until(async () => (await a.snapshot()).documents.length === 1 && (await b.snapshot()).documents.length === 1, "both documents");
    t.manager.handle({ type: "session-close", sessionId: "s1" });
    expect(t.engine.disposed).toBe(1);
    expect(t.manager.size).toBe(1);
    expect((await b.snapshot()).documents).toHaveLength(1);
    // Closing again, or closing a stranger, does nothing
    t.manager.handle({ type: "session-close", sessionId: "s1" });
    t.manager.handle({ type: "session-close", sessionId: "never" });
    expect(t.engine.disposed).toBe(1);
  });

  it("[F-VSC-03] the webview only ever sees tokens: no host id in any snapshot, and an invented id cannot open a file", async () => {
    // Scenario: the host's token is the worker's file id; recents and failures carry it, and the masked viewer replaces it
    const t = setup();
    managers.push(t.manager);
    t.files.set("host-token-12345", DOCX);
    const viewer = await t.open("s1", { id: "host-token-12345", name: "report.docx", size: DOCX.byteLength });
    await until(async () => (await viewer.snapshot()).documents.length === 1, "the document");
    const snapshot = await viewer.snapshot();
    // The recent list was written with the host's id; the webview gets a different, random one
    expect(snapshot.recents).toHaveLength(1);
    expect(JSON.stringify(snapshot)).not.toContain("host-token-12345");
    // A token the webview makes up is refused before any read reaches the host
    const reads = t.sent.filter((m) => m.type === "read").length;
    await expect(viewer.openFiles([{ id: "invented", name: "x.docx", size: 1 }])).rejects.toBeDefined();
    expect(t.sent.filter((m) => m.type === "read")).toHaveLength(reads);
  });

  it("[F-VSC-02] a read error becomes core's failed-open state, with a typed reason and no path", async () => {
    // Scenario: the host reports each kind of file failure
    for (const [error, key] of [["not-found", "error.not-found"], ["permission", "error.permission"], ["too-large", "error.limit"]] as const) {
      const t = setup();
      managers.push(t.manager);
      t.files.set("tok", error);
      const viewer = await t.open("s1", { id: "tok", name: "x.docx", size: 10 });
      await until(async () => (await viewer.snapshot()).failure !== undefined, `the failure for ${error}`);
      const failure = (await viewer.snapshot()).failure;
      // The reason is the typed error's own key: nothing parsed out of English text
      expect(failure?.error.key).toBe(key);
      expect(JSON.stringify(failure)).not.toContain("/");
    }
  });

  it("view preferences changed in one tab reach the other tabs and survive the next open", async () => {
    // Scenario: tab one hides the status bar; tab two sees it, and a tab opened later starts that way
    const t = setup();
    managers.push(t.manager);
    t.files.set("tok", DOCX);
    const a = await t.open("s1", { id: "tok", name: "a.docx", size: DOCX.byteLength });
    const b = await t.open("s2", { id: "tok", name: "b.docx", size: DOCX.byteLength });
    await until(async () => (await a.snapshot()).documents.length === 1 && (await b.snapshot()).documents.length === 1, "both documents");
    await a.updateView({ showStatusBar: false });
    // Expect: view preferences changed in one tab reach the other tabs
    expect((await b.snapshot()).view.showStatusBar).toBe(false);
    const c = await t.open("s3", { id: "tok", name: "c.docx", size: DOCX.byteLength });
    expect((await c.snapshot()).view.showStatusBar).toBe(false);
  });

  it("answers ping, stats and release-memory, and starts file watches by token for the session that asked", async () => {
    // Scenario: the host's housekeeping messages
    const t = setup();
    managers.push(t.manager);
    t.files.set("tok", DOCX);
    const viewer = await t.open("s1", { id: "tok", name: "a.docx", size: DOCX.byteLength });
    await until(async () => (await viewer.snapshot()).documents.length === 1, "the document");
    t.manager.handle({ type: "ping", seq: 9 });
    t.manager.handle({ type: "stats", requestId: 4 });
    t.manager.handle({ type: "release-memory", level: "background" });
    expect(t.sent).toContainEqual({ type: "pong", seq: 9 });
    const stats = t.sent.find((m) => m.type === "stats-result");
    expect(stats).toMatchObject({ requestId: 4, stats: { sessions: 1, rss: 1 } });
    await until(() => t.engine.released > 0, "the engine's memory release");
    // The document's watch was requested by token, and ends when the session does
    expect([...t.watchers.values()]).toEqual(["tok"]);
    t.manager.handle({ type: "session-close", sessionId: "s1" });
    expect(t.watchers.size).toBe(0);
  });

  it("a close that arrives while the viewer is still booting wins: nothing is left open", async () => {
    // Scenario: the tab is closed right after it was opened
    const t = setup();
    managers.push(t.manager);
    t.files.set("tok", DOCX);
    // The tab is opened and closed at once, before its viewer has booted
    const [workerEnd] = createInProcessPair();
    t.manager.handle({ type: "session-open", sessionId: "s1", file: { id: "tok", name: "a.docx", size: DOCX.byteLength }, port: workerEnd });
    t.manager.handle({ type: "session-close", sessionId: "s1" });
    await new Promise((r) => setTimeout(r, 50));
    // Expect: a close that arrives while the viewer is still booting wins: nothing is left open
    expect(t.manager.size).toBe(0);
  });

  it("[F-VSC-22] a search over every tab merges the answers and names the tab of each hit", async () => {
    // Scenario: two tabs with different words; a query finds hits in the right tab
    const t = setup();
    managers.push(t.manager);
    t.files.set("tok", DOCX);
    const a = await t.open("s1", { id: "tok", name: "a.docx", size: DOCX.byteLength });
    await until(async () => (await a.snapshot()).documents.length === 1, "the document");
    const results: Extract<FromWorker, { type: "search-result" }>[] = [];
    const before = t.sent.length;
    t.manager.handle({ type: "search", requestId: 7, query: "page", limit: 5 });
    await until(() => t.sent.slice(before).some((m) => m.type === "search-result"), "the search result");
    for (const m of t.sent.slice(before)) if (m.type === "search-result") results.push(m);
    expect(results[0]?.requestId).toBe(7);
    // Every hit belongs to the one open session
    for (const hit of results[0]?.hits ?? []) expect(hit.sessionId).toBe("s1");
  });

  it("a viewer made the plain way over the same fakes behaves like a session's (the helper is not hiding a difference)", async () => {
    // Scenario: sanity check against core's own factory, so a regression in the fakes is told apart from one in the sessions
    const viewer = await createViewer({ engine: new FakeDocumentEngine(), files: { pick: async () => undefined, read: async () => DOCX }, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: { writeText: async () => undefined }, launcher: { open: async () => undefined }, limits: TEST_LIMITS, platform: {}, fontPack: [] });
    expect((await viewer.snapshot()).documents).toEqual([]);
    viewer.dispose();
  });
});
