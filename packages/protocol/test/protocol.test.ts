import { describe, expect, it } from "vitest";
import { strToU8, zipSync } from "fflate";
import { CancelledError, NotFoundError, ValidationError } from "@viewdocs/core/errors";
import { createViewer, type ViewerApi, type ViewerSnapshot } from "@viewdocs/core/services";
import { FakeClipboard, FakeClock, FakeDocumentEngine, FakeLinkLauncher, MemoryFileSource, MemoryKeyValueStore, TEST_LIMITS, fakeWord, scriptedWord } from "@viewdocs/core/testing";
import { MAX_IN_FLIGHT, METHODS, METHOD_NAMES, PROTOCOL_VERSION, RemoteError, createInProcessPair, createRemoteViewer, describeAny, serveViewer } from "../src/index.js";

// A minimal Word package so detection routes the file to the fake engine
const docx = zipSync({ "word/document.xml": strToU8("<w:document/>") });

/** A real core viewer over fakes, served on one end of an in-process pair and used through the other. */
async function connect() {
  // Real core services over fakes, served on one end of an in-process pair
  // The other end is what the UI would hold
  const files = new MemoryFileSource();
  const file = files.add("f", "a.docx", docx);
  const viewer = await createViewer({
    engine: new FakeDocumentEngine(() => fakeWord()), files, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: new FakeClipboard(),
    launcher: new FakeLinkLauncher(), limits: TEST_LIMITS, platform: {}, fontPack: [], newId: () => "d1",
  });
  const [host, ui] = createInProcessPair();
  const stop = serveViewer(viewer, host);
  const remote = createRemoteViewer(ui);
  return { viewer, remote, file, host, ui, stop };
}

/**
 * Waits until `ready()` holds. The server starts one request per turn of the event loop (F-PERF-18), so a burst of requests takes as
 * many turns, and a fixed sleep is too short when the machine is busy (the whole suite running in parallel). Fails after `ms`.
 */
async function until(ready: () => boolean, ms = 3000): Promise<void> {
  // Poll every few milliseconds; give up loudly instead of letting an assertion see a half-finished burst
  const end = Date.now() + ms;
  while (!ready()) {
    if (Date.now() > end) throw new Error("timed out waiting for the server");
    await new Promise((r) => setTimeout(r, 2));
  }
}

/** A stub viewer: only the members a test uses exist (the table is looked up by name, so this is enough). */
function stub(members: Record<string, unknown>): ViewerApi {
  // Test-only cast: the server calls methods by name and `onChange` once
  return { onChange: () => () => undefined, ...members } as unknown as ViewerApi;
}

describe("protocol", () => {
  it("[F-PROTO-01] calls the viewer across the transport and moves bitmaps as typed arrays", async () => {
    const { remote, file } = await connect();
    // Opening and reading state works exactly like a local call
    await remote.openFiles([file]);
    const snap = await remote.snapshot();
    expect(snap.documents.map((d) => d.name)).toEqual(["a.docx"]);
    // The bitmap keeps its pixel buffer type through the clone (no base64, no number arrays)
    const bmp = await remote.renderPage("d1", 0, 1);
    expect(bmp.rgba).toBeInstanceOf(Uint8Array);
    expect(bmp.rgba.length).toBe(bmp.width * bmp.height * 4);
    // Optional arguments survive: recalc with an explicit undefined sheet reaches the host
    await expect(remote.pageSizes("d1")).resolves.toHaveLength(3);
  });

  it("[F-PROTO-02] refuses bad arguments, unknown methods and malformed frames before core runs", async () => {
    const calls: string[] = [];
    const [host, ui] = createInProcessPair();
    serveViewer(stub({ renderPage: async () => { calls.push("render"); return {}; } }), host);
    const replies: unknown[] = [];
    ui.onMessage((f) => replies.push(f));
    // Wrong argument types, a negative index and an unknown method each get an error answer, never a call
    ui.send({ t: "req", id: 1, method: "renderPage", args: ["d1", "zero", 1] });
    ui.send({ t: "req", id: 2, method: "renderPage", args: ["d1", -1, 1] });
    ui.send({ t: "req", id: 3, method: "nope", args: [] });
    // Names that exist on every object are not methods
    ui.send({ t: "req", id: 4, method: "constructor", args: [] });
    ui.send({ t: "req", id: 5, method: "__proto__", args: [] });
    // Garbage frames get no answer at all
    ui.send("hello");
    ui.send({ t: "req", id: "x", method: "snapshot", args: [] });
    ui.send({ t: "req", id: 6, method: "snapshot", args: new Array(100).fill(0) });
    await until(() => replies.length >= 5);
    await new Promise((r) => setTimeout(r, 10));
    expect(calls).toEqual([]);
    expect(replies.map((r) => (r as { id: number; ok: boolean }).id).sort()).toEqual([1, 2, 3, 4, 5]);
    expect(replies.every((r) => (r as { ok: boolean }).ok === false)).toBe(true);
  });

  it("[F-PROTO-03] cancels a running call when the caller aborts", async () => {
    let aborted = false;
    const [host, ui] = createInProcessPair();
    // The stub only finishes when its signal fires, like a render being superseded
    serveViewer(stub({ renderPage: (_d: string, _i: number, _s: number, signal: AbortSignal) => new Promise((_, reject) => { signal.addEventListener("abort", () => { aborted = true; reject(new CancelledError()); }); }) }), host);
    const remote = createRemoteViewer(ui);
    const controller = new AbortController();
    const call = remote.renderPage("d1", 0, 1, controller.signal);
    // The request starts first (one turn of the event loop); a cancel that comes before it starts is F-PERF-18's case
    await new Promise((r) => setTimeout(r, 10));
    controller.abort();
    // The caller learns at once; the host is told to stop
    await expect(call).rejects.toBeInstanceOf(CancelledError);
    await new Promise((r) => setTimeout(r, 10));
    expect(aborted).toBe(true);
    // A signal that is already aborted never reaches the wire
    await expect(remote.renderPage("d1", 0, 1, controller.signal)).rejects.toBeInstanceOf(CancelledError);
  });

  it("[F-PROTO-04] pushes snapshots and ignores one older than a snapshot already seen", async () => {
    // The host stub waits for its signal, like a render that gets superseded
    const { viewer, remote, file, host } = await connect();
    const seen: number[] = [];
    remote.onChange((s: ViewerSnapshot) => seen.push(s.revision));
    await remote.openFiles([file]);
    await new Promise((r) => setTimeout(r, 10));
    expect(seen.length).toBeGreaterThan(0);
    // Replaying an old snapshot is dropped
    const before = seen.length;
    host.send({ t: "evt", name: "snapshot", data: { ...(await viewer.snapshot()), revision: 0 } });
    await new Promise((r) => setTimeout(r, 5));
    expect(seen).toHaveLength(before);
    expect(seen).toEqual([...seen].sort((a, b) => a - b));
  });

  it("[F-PROTO-05] rebuilds typed errors without leaking messages", async () => {
    const [host, ui] = createInProcessPair();
    serveViewer(stub({
      activate: async () => { throw new NotFoundError("document"); },
      close: async () => { throw new Error("secret path /Users/someone/file.docx"); },
      pageSizes: async () => { throw new ValidationError("kind"); },
    }), host);
    const remote = createRemoteViewer(ui);
    // A typed error keeps its kind and description key
    const typed = await remote.activate("d1").catch((e: unknown) => e);
    expect(typed).toBeInstanceOf(RemoteError);
    expect(describeAny(typed)).toEqual({ key: "error.not-found", params: {} });
    // Any other error is "unknown" and its text (which could hold a path) is dropped
    const unknown = await remote.close("d1").catch((e: unknown) => e);
    expect(describeAny(unknown).key).toBe("error.unknown");
    expect(String((unknown as Error).message)).not.toContain("secret");
    expect(describeAny(await remote.pageSizes("d1").catch((e: unknown) => e)).key).toBe("error.validation");
  });

  it("[F-PROTO-08] the client's method list and the host's method table name the same calls, and dismissChange reaches the viewer", async () => {
    // 1. The client bundle carries only the names (no zod), so the two lists must never drift apart
    expect([...METHOD_NAMES].sort()).toEqual(Object.keys(METHODS).sort());
    // 2. A call made through the transport reaches the viewer with its argument
    const dismissed: string[] = [];
    const [host, ui] = createInProcessPair();
    serveViewer(stub({ dismissChange: async (id: string) => { dismissed.push(id); } }), host);
    await createRemoteViewer(ui).dismissChange("d1");
    expect(dismissed).toEqual(["d1"]);
  });

  it("[F-PROTO-06] disposing rejects pending calls and aborts what the host still runs", async () => {
    // Stubs implement only what the test calls
    let aborted = false;
    const [host, ui] = createInProcessPair();
    const stop = serveViewer(stub({ renderPage: (_d: string, _i: number, _s: number, signal: AbortSignal) => new Promise(() => { signal.addEventListener("abort", () => { aborted = true; }); }) }), host);
    const remote = createRemoteViewer(ui);
    const pending = remote.renderPage("d1", 0, 1);
    await new Promise((r) => setTimeout(r, 5));
    // Client teardown rejects the waiting call; server teardown aborts the running one
    remote.dispose();
    await expect(pending).rejects.toBeInstanceOf(CancelledError);
    stop();
    expect(aborted).toBe(true);
  });

  it("[F-PROTO-07] bounds the number of requests in flight", async () => {
    const [host, ui] = createInProcessPair();
    // Requests that never finish fill the host's queue
    serveViewer(stub({ renderPage: () => new Promise(() => undefined) }), host);
    const remote = createRemoteViewer(ui);
    const outcomes: unknown[] = [];
    for (let i = 0; i < MAX_IN_FLIGHT + 20; i++) void remote.renderPage("d1", 0, 1).then(() => 0, (e: unknown) => outcomes.push(e));
    await until(() => outcomes.length >= 20);
    await new Promise((r) => setTimeout(r, 10));
    // The 20 requests over the limit were refused with a typed error
    expect(outcomes).toHaveLength(20);
    expect(describeAny(outcomes[0]).key).toBe("error.validation");
  });
  it("[F-SEARCH-15] carries hybrid search across the transport: prepare, search, suggest and the snapshot's index state", async () => {
    // A real viewer over a scripted two-page document, served on one end and used through the other
    const files = new MemoryFileSource();
    const file = files.add("f", "lease.docx", docx);
    const viewer = await createViewer({
      engine: new FakeDocumentEngine(() => scriptedWord([["The invoice is due monthly"], ["Late fee applies"]])), files, store: new MemoryKeyValueStore(), clock: new FakeClock(),
      clipboard: new FakeClipboard(), launcher: new FakeLinkLauncher(), limits: TEST_LIMITS, platform: {}, fontPack: [], newId: () => "d1", yieldToHost: async () => undefined,
    });
    const [host, ui] = createInProcessPair();
    serveViewer(viewer, host);
    const remote = createRemoteViewer(ui);
    await remote.openFiles([file]);
    // Indexing starts on request and finishes in the background; the snapshot says when
    await remote.prepareSearch();
    for (let i = 0; i < 100 && (await remote.snapshot()).searchIndex.pending > 0; i++) await new Promise((r) => setTimeout(r, 2));
    expect((await remote.snapshot()).searchIndex.pending).toBe(0);
    // A search crosses the wire with its scope, and the hit comes back as plain data (ranges, not HTML)
    const res = await remote.searchAll({ query: "late fee", scope: { kind: "document", docId: "d1" }, limit: 5 });
    expect(res.hits[0]).toMatchObject({ docName: "lease.docx", location: { kind: "page", index: 1 } });
    expect(res.hits[0]?.snippet.marks.length).toBeGreaterThan(0);
    expect(await remote.suggest("d1", "invoise")).toEqual(["invoice"]);
    // Cancellation reaches the host like any other call
    const controller = new AbortController();
    const cancelled = remote.searchAll({ query: "invoice", scope: { kind: "all" } }, controller.signal);
    controller.abort();
    await expect(cancelled).rejects.toBeInstanceOf(CancelledError);
  });

  it("[F-SEARCH-15] refuses malformed search arguments before core runs, and the version marks the new methods", async () => {
    const calls: string[] = [];
    const [host, ui] = createInProcessPair();
    serveViewer(stub({ searchAll: async () => { calls.push("searchAll"); return {}; }, suggest: async () => { calls.push("suggest"); return []; } }), host);
    const replies: Array<{ id: number; ok: boolean }> = [];
    ui.onMessage((f) => replies.push(f as { id: number; ok: boolean }));
    // Wrong shapes: no scope, an unknown scope kind, a document scope without an id, an over-long query, silly sizes, a bad id
    const bad: unknown[][] = [
      [{ query: "x" }],
      [{ query: "x", scope: { kind: "everything" } }],
      [{ query: "x", scope: { kind: "document" } }],
      [{ query: "y".repeat(5000), scope: { kind: "all" } }],
      [{ query: "x", scope: { kind: "all" }, limit: 0 }],
      [{ query: "x", scope: { kind: "all" }, limit: 100_000 }],
      [{ query: "x", scope: { kind: "all" }, offset: -1 }],
      [{ query: "x", scope: { kind: "all" }, candidateLimit: 1e9 }],
    ];
    bad.forEach((args, i) => ui.send({ t: "req", id: i + 1, method: "searchAll", args }));
    ui.send({ t: "req", id: 100, method: "suggest", args: ["", "x"] });
    ui.send({ t: "req", id: 101, method: "suggest", args: ["d1", "y".repeat(5000)] });
    await until(() => replies.length >= bad.length + 2);
    // Every one is answered with an error and none reached the viewer
    expect(calls).toEqual([]);
    expect(replies.every((r) => r.ok === false)).toBe(true);
    expect(replies).toHaveLength(bad.length + 2);
    // A well-formed request does reach it
    ui.send({ t: "req", id: 200, method: "searchAll", args: [{ query: "x", scope: { kind: "all" } }] });
    await until(() => calls.length >= 1);
    expect(calls).toEqual(["searchAll"]);
    // The method table grew, so the version moved (search made it 2; releaseMemory made it 3)
    expect(PROTOCOL_VERSION).toBeGreaterThanOrEqual(2);
    expect(METHOD_NAMES).toEqual(expect.arrayContaining(["prepareSearch", "searchAll", "suggest"]));
  });

  it("[F-PROTO-09] releaseMemory crosses the transport with a level of two words, and anything else is refused before core runs", async () => {
    // A stub records what reaches the viewer; the real table validates the arguments in front of it
    const levels: unknown[] = [];
    const [host, ui] = createInProcessPair();
    serveViewer(stub({ releaseMemory: async (level: unknown) => { levels.push(level); } }), host);
    const remote = createRemoteViewer(ui);
    // 1. Both levels arrive as written
    await remote.releaseMemory("background");
    await remote.releaseMemory("suspend");
    expect(levels).toEqual(["background", "suspend"]);
    // 2. Raw frames with a bad level, a missing level, an extra argument and a wrong type each get an error answer and no call
    const replies: { id: number; ok: boolean }[] = [];
    ui.onMessage((f) => { if (typeof f === "object" && f && "id" in f && "ok" in f) replies.push(f as { id: number; ok: boolean }); });
    for (const [i, args] of [["everything"], [], ["background", "extra"], [7], [undefined]].entries()) ui.send({ t: "req", id: 900 + i, method: "releaseMemory", args });
    await until(() => replies.filter((r) => r.id >= 900).length >= 5);
    expect(levels).toEqual(["background", "suspend"]);
    expect(replies.filter((r) => r.id >= 900).every((r) => r.ok === false)).toBe(true);
    expect(replies.filter((r) => r.id >= 900)).toHaveLength(5);
    // 3. The method is part of the table and the version says the table grew
    expect(METHOD_NAMES).toContain("releaseMemory");
    expect(PROTOCOL_VERSION).toBe(3);
  });

  it("[F-PERF-18] requests cancelled before they start never reach the viewer, each still gets exactly one answer, and the rest keep their order", async () => {
    // The first render blocks the thread for a moment (a real page render is synchronous): the frames behind it, cancels included,
    // are all waiting when it ends
    const calls: number[] = [];
    const stubViewer = stub({ renderPage: (_d: string, index: number) => {
      calls.push(index);
      if (index === 0) { const until = Date.now() + 20; while (Date.now() < until) { /* a synchronous render */ } }
      return Promise.resolve({ width: 1, height: 1, rgba: new Uint8Array(4) });
    } });
    const [host, ui] = createInProcessPair();
    serveViewer(stubViewer, host);
    const replies: { id: number; ok: boolean; error?: { kind: string } }[] = [];
    ui.onMessage((f) => { if (typeof f === "object" && f && "id" in f && "ok" in f) replies.push(f as (typeof replies)[number]); });
    // Five renders (page index = id − 1), then cancels of the second and the fourth, all sent before any answer
    for (let id = 1; id <= 5; id++) ui.send({ t: "req", id, method: "renderPage", args: ["d1", id - 1, 1] });
    ui.send({ t: "cancel", id: 2 });
    ui.send({ t: "cancel", id: 4 });
    await until(() => replies.length >= 5);
    // 1. The cancelled ones never called the viewer; the others ran in order
    expect(calls).toEqual([0, 2, 4]);
    // 2. Every request has exactly one answer; the cancelled ones say so, the others succeeded, in arrival order
    expect(replies.map((r) => r.id).sort()).toEqual([1, 2, 3, 4, 5]);
    expect(replies.filter((r) => !r.ok).map((r) => [r.id, r.error?.kind])).toEqual([[2, "cancelled"], [4, "cancelled"]]);
    expect(replies.filter((r) => r.ok).map((r) => r.id)).toEqual([1, 3, 5]);
  });

  it("[F-PERF-18] a cancel of a request that is running still aborts it, and the in-flight limit counts waiting requests too", async () => {
    // 1. A running request is aborted by its cancel, as before
    let aborted = false;
    const [host, ui] = createInProcessPair();
    serveViewer(stub({ renderPage: (_d: string, _i: number, _s: number, signal: AbortSignal) => new Promise((_, reject) => { signal.addEventListener("abort", () => { aborted = true; reject(new CancelledError()); }); }) }), host);
    const replies: { id: number; ok: boolean; error?: { kind: string } }[] = [];
    ui.onMessage((f) => { if (typeof f === "object" && f && "id" in f && "ok" in f) replies.push(f as (typeof replies)[number]); });
    ui.send({ t: "req", id: 1, method: "renderPage", args: ["d1", 0, 1] });
    await new Promise((r) => setTimeout(r, 10));
    ui.send({ t: "cancel", id: 1 });
    await until(() => aborted && replies.some((r) => r.id === 1));
    expect(aborted).toBe(true);
    expect(replies.filter((r) => r.id === 1)).toHaveLength(1);
    // 2. A burst larger than the limit: requests waiting for their turn count, so the extra ones are answered "busy" at once
    for (let id = 100; id < 100 + MAX_IN_FLIGHT + 6; id++) ui.send({ t: "req", id, method: "renderPage", args: ["d1", 0, 1] });
    await until(() => replies.filter((r) => r.id >= 100 && !r.ok).length >= 6);
    const busy = replies.filter((r) => r.id >= 100 && !r.ok && r.error?.kind === "validation");
    expect(busy.length).toBeGreaterThanOrEqual(6);
  });

  it("[F-PERF-17] the host is told how many foreground requests are pending: search and opening calls do not count, and it returns to zero after answers, errors, cancels and teardown", async () => {
    // Held requests let the test see the count while they are pending
    const release: (() => void)[] = [];
    const held = (): Promise<unknown> => new Promise((resolve) => { release.push(() => { resolve({ width: 1, height: 1, rgba: new Uint8Array(4) }); }); });
    const loads: number[] = [];
    const [host, ui] = createInProcessPair();
    const replies: number[] = [];
    const stop = serveViewer(stub({ renderPage: held, thumbnail: held, searchAll: held, suggest: held, prepareSearch: held, pickAndOpen: held, openFiles: held }), host, { onLoad: (n) => loads.push(n) });
    ui.onMessage((f) => { if (typeof f === "object" && f && "id" in f && "ok" in f) replies.push((f as { id: number }).id); });
    const tick = (): Promise<void> => new Promise((r) => setTimeout(r, 10));
    // 1. Two renders count; searchAll, suggest and prepareSearch do not, nor do the opening calls that wait on the file picker or a dialog
    ui.send({ t: "req", id: 1, method: "renderPage", args: ["d1", 0, 1] });
    ui.send({ t: "req", id: 2, method: "searchAll", args: [{ query: "x", scope: { kind: "all" } }] });
    ui.send({ t: "req", id: 3, method: "suggest", args: ["d1", "x"] });
    ui.send({ t: "req", id: 4, method: "prepareSearch", args: [] });
    ui.send({ t: "req", id: 9, method: "pickAndOpen", args: [] });
    ui.send({ t: "req", id: 10, method: "openFiles", args: [[{ id: "f", name: "a.docx", size: 1 }]] });
    ui.send({ t: "req", id: 5, method: "thumbnail", args: ["d1", 0] });
    await until(() => release.length >= 7);
    expect(loads).toEqual([1, 2]);
    // 2. An answered request lowers the count; a request refused by validation counts only while it waits
    release[0]?.();
    await until(() => replies.includes(1));
    ui.send({ t: "req", id: 6, method: "renderPage", args: ["d1", "bad", 1] });
    await until(() => replies.includes(6));
    expect(loads.at(-1)).toBe(1);
    // 3. A request cancelled before it starts never raises the count for long: it goes back down
    ui.send({ t: "req", id: 7, method: "renderPage", args: ["d1", 1, 1] });
    ui.send({ t: "cancel", id: 7 });
    await until(() => replies.includes(7));
    expect(loads.at(-1)).toBe(1);
    // 4. The last foreground request ends: zero. Teardown with work still pending also reports zero
    release.forEach((r) => { r(); });
    await until(() => loads.at(-1) === 0);
    ui.send({ t: "req", id: 8, method: "renderPage", args: ["d1", 2, 1] });
    await until(() => loads.at(-1) === 1);
    await tick();
    stop();
    expect(loads.at(-1)).toBe(0);
  });
});
