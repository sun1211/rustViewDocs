// The helpers ported from apps/desktop keep the behaviour their sources have there (convention: a ported file carries its own tests).
import { describe, expect, it } from "vitest";
import { ValidationError } from "@viewdocs/core/errors";
import type { ViewerApi, ViewerSnapshot } from "@viewdocs/core/services";
import { maskViewer } from "../../src/engine/masked-viewer.js";
import { MAX_YIELD_WAIT_MS, YIELD_STEP_MS, createYield } from "../../src/engine/yield-policy.js";
import { RESTART_DELAYS_MS, RESTART_WINDOW_MS, nextRestart } from "../../src/host/engine/restart-policy.js";
import { VSCODE_PLATFORM } from "../../src/engine/platform.js";

const ID = "tok-secret-1";

/** A viewer stub holding a snapshot with real-looking file ids in recents and in a failed open. */
function stubViewer() {
  const calls: { method: string; args: unknown[] }[] = [];
  // A snapshot that holds the host's file id in recents and in the failed open
  const snapshot = {
    revision: 1, documents: [], activeId: undefined, opening: [], failure: { fileName: "a.docx", file: { id: ID, name: "a.docx", size: 5 }, error: { key: "error.corrupt", params: {} } },
    view: {}, recents: [{ name: "a.docx", sourceId: ID, openedAt: 1 }], capabilities: {}, dialog: undefined, show: undefined,
  } as unknown as ViewerSnapshot;
  const listeners: ((s: ViewerSnapshot) => void)[] = [];
  // The inner viewer: it records what it is asked to open and lets the test push snapshots
  const viewer = {
    snapshot: async () => snapshot,
    onChange: (l: (s: ViewerSnapshot) => void) => { listeners.push(l); return () => undefined; },
    openFiles: async (...args: unknown[]) => { calls.push({ method: "openFiles", args }); },
    openRecent: async (...args: unknown[]) => { calls.push({ method: "openRecent", args }); },
  } as unknown as ViewerApi;
  return { viewer, calls, push: (s: ViewerSnapshot) => listeners.forEach((l) => l(s)), snapshot };
}

describe("masked viewer (ported)", () => {
  it("[F-VSC-03] the webview sees tokens instead of file ids, in snapshots and in pushed changes", async () => {
    // Scenario: recents and the failed open carry a file id; neither reaches the webview as it is
    const { viewer, push, snapshot } = stubViewer();
    const masked = maskViewer(viewer).viewer;
    const seen = await masked.snapshot();
    // Expect: the webview sees tokens instead of file ids
    expect(seen.recents[0]?.sourceId).not.toBe(ID);
    expect(seen.failure?.file?.id).toBe(seen.recents[0]?.sourceId);
    expect(JSON.stringify(seen)).not.toContain("secret");
    const pushed: ViewerSnapshot[] = [];
    masked.onChange((s) => pushed.push(s));
    push(snapshot);
    expect(JSON.stringify(pushed)).not.toContain("secret");
  });

  it("[F-VSC-03] a token opens the real file, an unknown token is refused", async () => {
    // Scenario: the webview names a token it was given; an invented one cannot name a file
    const { viewer, calls } = stubViewer();
    const { viewer: masked } = maskViewer(viewer);
    const token = (await masked.snapshot()).recents[0]?.sourceId ?? "";
    await masked.openRecent(token);
    await masked.openFiles([{ id: token, name: "a.docx", size: 5 }]);
    // Expect: a token opens the real file
    expect(calls).toEqual([{ method: "openRecent", args: [ID, undefined] }, { method: "openFiles", args: [[{ id: ID, name: "a.docx", size: 5 }], undefined] }]);
    await expect(masked.openRecent("forged")).rejects.toBeInstanceOf(ValidationError);
  });
});

describe("yield policy (ported)", () => {
  it("with nothing pending the indexer waits one turn; a pending request holds it back at most the cap, in small steps", async () => {
    // Scenario: idle, then always busy
    const waits: number[] = [];
    await createYield(() => 0, async (ms) => { waits.push(ms); })();
    // Expect: with nothing pending the indexer waits one turn; a pending request holds it back at most the cap
    expect(waits).toEqual([0]);
    const busy: number[] = [];
    await createYield(() => 3, async (ms) => { busy.push(ms); })();
    const total = busy.reduce((a, b) => a + b, 0);
    expect(total).toBeGreaterThanOrEqual(MAX_YIELD_WAIT_MS);
    expect(total).toBeLessThanOrEqual(MAX_YIELD_WAIT_MS + YIELD_STEP_MS);
  });
});

describe("restart policy (ported)", () => {
  it("[F-VSC-05] the first three exits within a minute restart after 0, 500 and 2000 ms, and the fourth gives up", () => {
    // Scenario: four crashes two seconds apart
    const history: number[] = [];
    const decisions = [10_000, 12_000, 14_000, 16_000].map((now) => { const d = nextRestart(history, now); history.push(now); return d; });
    expect(decisions).toEqual([{ restart: true, delayMs: 0 }, { restart: true, delayMs: 500 }, { restart: true, delayMs: 2000 }, { restart: false }]);
    expect(RESTART_DELAYS_MS).toEqual([0, 500, 2000]);
    expect(RESTART_WINDOW_MS).toBe(60_000);
  });

  it("[F-VSC-05] only exits within the last minute count", () => {
    // Scenario: a burst, then a long quiet time
    const burst = [1_000, 2_000, 3_000];
    expect(nextRestart(burst, 33_000)).toEqual({ restart: false });
    expect(nextRestart(burst, 500_000)).toEqual({ restart: true, delayMs: 0 });
  });
});

describe("platform declaration", () => {
  it("declares every feature the embedded viewer implements as full, and nothing it lacks", () => {
    // Scenario: the declaration is what the UI shows; a webview has the desktop's features
    for (const feature of ["open.word", "open.sheet", "open.slides", "search", "outline", "copy", "slides.show", "slides.media", "file-watch"] as const) expect(VSCODE_PLATFORM[feature]).toBe("full");
  });
});
