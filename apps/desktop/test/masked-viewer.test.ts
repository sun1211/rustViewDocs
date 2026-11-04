import { describe, expect, it } from "vitest";
import { ValidationError } from "@viewdocs/core/errors";
import type { OpenedFile } from "@viewdocs/core/interfaces";
import type { ViewerApi, ViewerSnapshot } from "@viewdocs/core/services";
import { maskViewer } from "../src/engine/masked-viewer.js";
import { filterOpenablePaths } from "../src/main/file-gateway.js";

const PATH = "/Users/someone/Documents/secret plans.docx";

/** A viewer stub that records what it was asked and holds a snapshot with real paths in it. */
function stubViewer() {
  // The snapshot holds real-looking paths in recents and in the failed open: they must not reach the renderer
  // Calls are recorded so the test can see which ids reached the inner viewer
  // The snapshot holds real-looking paths in recents and in the failed open: they must not reach the renderer
  const calls: { method: string; args: unknown[] }[] = [];
  const snapshot = {
    revision: 1, documents: [], activeId: undefined, opening: [], failure: { fileName: "a.docx", file: { id: PATH, name: "a.docx", size: 5 }, error: { key: "error.corrupt", params: {} } },
    view: {}, recents: [{ name: "a.docx", sourceId: PATH, openedAt: 1 }], capabilities: {}, dialog: undefined, show: undefined,
  } as unknown as ViewerSnapshot;
  const listeners: ((s: ViewerSnapshot) => void)[] = [];
  const viewer = {
    snapshot: async () => snapshot,
    onChange: (l: (s: ViewerSnapshot) => void) => { listeners.push(l); return () => undefined; },
    openFiles: async (...args: unknown[]) => { calls.push({ method: "openFiles", args }); },
    openRecent: async (...args: unknown[]) => { calls.push({ method: "openRecent", args }); },
    close: async (...args: unknown[]) => { calls.push({ method: "close", args }); },
  } as unknown as ViewerApi;
  return { viewer, calls, push: (s: ViewerSnapshot) => listeners.forEach((l) => l(s)), snapshot };
}

describe("masked viewer", () => {
  // Scenario: masked viewer
  // Arrange the inputs, act, then assert on what a user or caller can observe
  // Scenario: masked viewer
  it("[F-DESK-120] the renderer sees tokens instead of paths, in snapshots and in pushed changes", async () => {
    // Scenario: the renderer sees tokens instead of paths, in snapshots and in pushed changes
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const { viewer, push, snapshot } = stubViewer();
    const masked = maskViewer(viewer).viewer;
    const seen = await masked.snapshot();
    expect(seen.recents[0]?.sourceId).not.toContain("Users");
    expect(seen.recents[0]?.sourceId).not.toBe(PATH);
    expect(seen.failure?.file?.id).toBe(seen.recents[0]?.sourceId);
    expect(JSON.stringify(seen)).not.toContain("someone");
    // Pushed snapshots are masked the same way
    const pushed: ViewerSnapshot[] = [];
    masked.onChange((s) => pushed.push(s));
    push(snapshot);
    expect(JSON.stringify(pushed)).not.toContain("someone");
  });

  it("[F-DESK-120] a token opens the real file, an unknown token is refused, and other calls pass straight through", async () => {
    // Scenario: a token opens the real file, an unknown token is refused, and other calls pass straight through
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const { viewer, calls } = stubViewer();
    const { viewer: masked } = maskViewer(viewer);
    const token = (await masked.snapshot()).recents[0]?.sourceId ?? "";
    await masked.openRecent(token);
    await masked.openFiles([{ id: token, name: "a.docx", size: 5 }]);
    expect(calls).toEqual([{ method: "openRecent", args: [PATH, undefined] }, { method: "openFiles", args: [[{ id: PATH, name: "a.docx", size: 5 }], undefined] }]);
    // A compromised renderer cannot name a path of its own
    await expect(masked.openRecent("/etc/passwd")).rejects.toBeInstanceOf(ValidationError);
    await expect(masked.openFiles([{ id: "/etc/passwd", name: "x.docx", size: 1 } satisfies OpenedFile])).rejects.toBeInstanceOf(ValidationError);
    await masked.close("d1");
    expect(calls.at(-1)).toEqual({ method: "close", args: ["d1"] });
  });

  it("[F-DESK-120] launch and drop paths are filtered: absolute, supported extension, bounded", () => {
    const ok = filterOpenablePaths(["/a/b.docx", "/a/b.XLSX", "/a/c.pptx", "relative.docx", "/a/b.exe", "/a/noext", 5, undefined, "/a/d.csv"]);
    expect(ok).toEqual(["/a/b.docx", "/a/b.XLSX", "/a/c.pptx", "/a/d.csv"]);
    // Formats the viewer knows but refuses (legacy .ppt) still pass, so the user gets the "save it in the current format" message
    expect(filterOpenablePaths(["/a/old.ppt", "/a/x.odp"])).toEqual(["/a/old.ppt", "/a/x.odp"]);
    expect(filterOpenablePaths(Array.from({ length: 200 }, (_, i) => `/a/${i}.docx`))).toHaveLength(64);
  });
});
