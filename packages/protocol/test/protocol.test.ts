import { describe, expect, it } from "vitest";
import { strToU8, zipSync } from "fflate";
import { CancelledError, NotFoundError, ValidationError } from "@viewdocs/core/errors";
import { createViewer, type ViewerApi, type ViewerSnapshot } from "@viewdocs/core/services";
import { FakeClipboard, FakeClock, FakeDocumentEngine, FakeLinkLauncher, MemoryFileSource, MemoryKeyValueStore, TEST_LIMITS, fakeWord } from "@viewdocs/core/testing";
import { MAX_IN_FLIGHT, METHODS, METHOD_NAMES, RemoteError, createInProcessPair, createRemoteViewer, describeAny, serveViewer } from "../src/index.js";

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
    await new Promise((r) => setTimeout(r, 30));
    // The 20 requests over the limit were refused with a typed error
    expect(outcomes).toHaveLength(20);
    expect(describeAny(outcomes[0]).key).toBe("error.validation");
  });
});
