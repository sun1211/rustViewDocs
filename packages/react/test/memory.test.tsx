// @vitest-environment jsdom
// What the UI keeps and gives back (performance round 3): closed documents and older layouts leave the caches (N-8), and a hidden
// window gives back every bitmap but the pages on screen while the host is told to release memory (N-7).
import { act, type ReactElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import type { Bitmap } from "@viewdocs/core/domain";
import type { ViewerApi, ViewerSnapshot } from "@viewdocs/core/services";
import { ViewerProvider, createRuntime, useMemoryRelease, usePageBitmap, useRuntime, type ViewerRuntime } from "../src/index.js";

/** A one-pixel-per-point bitmap of the given size. */
const bitmap = (w: number, h: number): Bitmap => ({ width: w, height: h, rgba: new Uint8Array(w * h * 4) });

/** A snapshot holding the given documents (id and revision); everything else is empty. */
function snapshot(revision: number, docs: readonly (readonly [string, number])[]): ViewerSnapshot {
  // Boundary cast: these tests read only the document ids and revisions
  return { revision, documents: docs.map(([id, rev]) => ({ id, revision: rev })), activeId: undefined } as unknown as ViewerSnapshot;
}

/** A viewer whose snapshots the test pushes by hand, that answers renders with a small bitmap, and records memory releases. */
function fakeViewer() {
  // Subscribers registered through onChange, and the levels `releaseMemory` was called with
  const listeners = new Set<(s: ViewerSnapshot) => void>();
  const released: string[] = [];
  // Boundary cast: only the members the runtime and the hooks use exist on the fake
  const viewer = {
    onChange: (l: (s: ViewerSnapshot) => void) => { listeners.add(l); return () => { listeners.delete(l); }; },
    snapshot: async () => snapshot(0, []),
    renderPage: async () => bitmap(10, 10),
    releaseMemory: async (level: string) => { released.push(level); },
  } as unknown as ViewerApi;
  return { viewer, released, push: (s: ViewerSnapshot) => { listeners.forEach((l) => { l(s); }); } };
}

/** Lets queued promise callbacks run. */
const tick = (): Promise<void> => new Promise((r) => setTimeout(r, 0));

describe("the UI forgets what it can no longer show", () => {
  it("[F-PERF-13] closing a document empties its entries in all four caches and leaves the other documents' entries alone", async () => {
    const { viewer, push } = fakeViewer();
    const rt = createRuntime(viewer);
    push(snapshot(1, [["d1", 1], ["d2", 1]]));
    // Entries of both documents in every cache (the keys are the ones the hooks write)
    for (const id of ["d1", "d2"]) {
      rt.bitmaps.set(`${id}:1:0:1`, bitmap(8, 8)); rt.bitmaps.set(`${id}:1:thumb:`, bitmap(4, 4));
      rt.content.set(`${id}:1:0`, { runs: [], links: [] });
      rt.sizes.set(`${id}:1`, [{ w: 1, h: 1 }]);
      rt.outlines.set(`${id}:1`, []);
    }
    // d1 closes
    push(snapshot(2, [["d2", 1]]));
    expect([rt.bitmaps.size, rt.content.size, rt.sizes.size, rt.outlines.size]).toEqual([2, 1, 1, 1]);
    expect(rt.bitmaps.has("d2:1:0:1") && rt.bitmaps.has("d2:1:thumb:") && rt.content.has("d2:1:0") && rt.sizes.has("d2:1") && rt.outlines.has("d2:1")).toBe(true);
    expect(rt.bitmaps.bytes).toBe(8 * 8 * 4 + 4 * 4 * 4);
    rt.dispose();
  });

  it("[F-PERF-13] a new revision removes the older layout's entries, exactly, and keeps the current ones", async () => {
    const { viewer, push } = fakeViewer();
    const rt = createRuntime(viewer);
    push(snapshot(1, [["d1", 1], ["d2", 12]]));
    // Revisions 1 and 12 are prefixes of one another as text: only revision 1 of d1 may go
    rt.bitmaps.set("d1:1:0:1", bitmap(8, 8)); rt.sizes.set("d1:1", [{ w: 1, h: 1 }]); rt.outlines.set("d1:1", []); rt.content.set("d1:1:0", { runs: [], links: [] });
    rt.bitmaps.set("d2:12:0:1", bitmap(8, 8)); rt.sizes.set("d2:12", [{ w: 1, h: 1 }]);
    // d1 is laid out again (revision 2); a second d1 revision 12 entry must survive a drop of revision 1
    rt.sizes.set("d1:12", [{ w: 2, h: 2 }]);
    push(snapshot(2, [["d1", 2], ["d2", 12]]));
    expect([rt.bitmaps.has("d1:1:0:1"), rt.sizes.has("d1:1"), rt.outlines.has("d1:1"), rt.content.has("d1:1:0")]).toEqual([false, false, false, false]);
    // d2 did not change, and the entry that only looks like revision 1 by prefix is still there
    expect([rt.bitmaps.has("d2:12:0:1"), rt.sizes.has("d2:12"), rt.sizes.has("d1:12")]).toEqual([true, true, true]);
    rt.dispose();
  });

  it("[F-PERF-13] disposing the runtime stops the clean-up (nothing is deleted after it)", async () => {
    const { viewer, push } = fakeViewer();
    const rt = createRuntime(viewer);
    // The runtime learns of one document, then is disposed (the provider going away)
    push(snapshot(1, [["d1", 1]]));
    rt.dispose();
    rt.bitmaps.set("d1:1:0:1", bitmap(8, 8));
    push(snapshot(2, []));
    // The viewer connection is closed and so is the subscription: the entry stays
    expect(rt.bitmaps.has("d1:1:0:1")).toBe(true);
  });
});

describe("a hidden window gives memory back", () => {
  let root: Root | undefined;
  let container: HTMLElement | undefined;
  beforeAll(() => { (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true; });
  afterEach(async () => { if (root) await act(async () => { root?.unmount(); }); root = undefined; container?.remove(); });

  /** Renders one page through the real hook inside a provider, with the hidden flag and the delay under the test's control. */
  async function show(viewer: ViewerApi, props: { hidden: boolean; delayMs: number; enabled: boolean }): Promise<{ readonly rt: () => ViewerRuntime; readonly update: (p: { hidden: boolean; delayMs: number; enabled: boolean }) => Promise<void> }> {
    let runtime: ViewerRuntime | undefined;
    // Grabs the runtime the provider made, so the test can look at the caches
    function Grab(p: { hidden: boolean; delayMs: number; enabled: boolean }): ReactElement {
      // The hooks under test: release when hidden for the delay, and one page that pins its bitmap while it is wanted
      runtime = useRuntime();
      useMemoryRelease(p.hidden, p.delayMs);
      usePageBitmap({ docId: "d1", revision: 1, index: 0, enabled: p.enabled, priority: 0, scale: 1 });
      return <div />;
    }
    // A fresh container and root for each scenario (the afterEach unmounts them)
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    // Rendering again with new props is how the test hides, shows and scrolls the page away
    const render = async (p: { hidden: boolean; delayMs: number; enabled: boolean }): Promise<void> => { await act(async () => { root?.render(<ViewerProvider viewer={viewer}><Grab {...p} /></ViewerProvider>); }); await act(async () => { await tick(); await tick(); }); };
    await render(props);
    return { rt: () => runtime!, update: render };
  }

  it("[F-PERF-14] after the delay a hidden window drops every bitmap but the pinned page and asks the host to release; showing it again cancels a pending release", async () => {
    const { viewer, released } = fakeViewer();
    const page = await show(viewer, { hidden: false, delayMs: 30, enabled: true });
    // 1. The page on screen is cached (and pinned by its hook); another bitmap sits in the cache unpinned
    expect(page.rt().bitmaps.has("d1:1:0:1")).toBe(true);
    page.rt().bitmaps.set("d1:1:5:1", bitmap(10, 10));
    // 2. Hidden, but shown again before the delay: nothing is released
    await page.update({ hidden: true, delayMs: 30, enabled: true });
    await page.update({ hidden: false, delayMs: 30, enabled: true });
    await act(async () => { await new Promise((r) => setTimeout(r, 60)); });
    expect(released).toEqual([]);
    expect(page.rt().bitmaps.has("d1:1:5:1")).toBe(true);
    // 3. Hidden for the whole delay: the unpinned bitmap goes, the page on screen stays, and the host is told once
    await page.update({ hidden: true, delayMs: 30, enabled: true });
    await act(async () => { await new Promise((r) => setTimeout(r, 80)); });
    expect(released).toEqual(["background"]);
    expect(page.rt().bitmaps.has("d1:1:5:1")).toBe(false);
    expect(page.rt().bitmaps.has("d1:1:0:1")).toBe(true);
  });

  it("[F-PERF-14] a page that scrolled away is no longer pinned and goes with the rest when the window has been hidden", async () => {
    const { viewer, released } = fakeViewer();
    // The page is on screen and cached
    const page = await show(viewer, { hidden: false, delayMs: 30, enabled: true });
    expect(page.rt().bitmaps.has("d1:1:0:1")).toBe(true);
    // The page leaves the viewport (its hook is disabled), then the window is hidden
    await page.update({ hidden: false, delayMs: 30, enabled: false });
    await page.update({ hidden: true, delayMs: 30, enabled: false });
    await act(async () => { await new Promise((r) => setTimeout(r, 80)); });
    expect(released).toEqual(["background"]);
    expect(page.rt().bitmaps.size).toBe(0);
  });
});
