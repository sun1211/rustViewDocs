// @vitest-environment jsdom
// What a component sees when only the index progress changes (performance round 3, N-13): the active document is the same object, so
// nothing keyed on it (a memoised child, an effect) runs again.
import { act, type ReactElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import type { ViewerApi, ViewerDocument, ViewerSnapshot } from "@viewdocs/core/services";
import { ViewerProvider, useActiveDocument } from "../src/index.js";

/** A snapshot with one document (revision `rev`) and the given index state; objects are built fresh every time. */
function snap(revision: number, rev: number, index: number): ViewerSnapshot {
  // Boundary cast: the hook reads only the active id and the documents
  return { revision, activeId: "d1", documents: [{ id: "d1", name: "a.docx", kind: "word", revision: rev, count: 3, warnings: [], missingFonts: [], info: { kind: "word" } }], searchIndex: { pending: index, revision: index }, opening: [] } as unknown as ViewerSnapshot;
}

describe("useActiveDocument", () => {
  let root: Root | undefined;
  let container: HTMLElement | undefined;
  beforeAll(() => { (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true; });
  afterEach(async () => { if (root) await act(async () => { root?.unmount(); }); root = undefined; container?.remove(); });

  it("[F-PERF-19] returns the same object when only the index progress changed, and a new one when the document did", async () => {
    // A viewer whose snapshots the test pushes; the component records every document it is given
    const listeners: ((s: ViewerSnapshot) => void)[] = [];
    const viewer = { onChange: (l: (s: ViewerSnapshot) => void) => { listeners.push(l); return () => undefined; }, snapshot: async () => snap(1, 1, 0) } as unknown as ViewerApi;
    const seen: (ViewerDocument | undefined)[] = [];
    function Probe(): ReactElement { seen.push(useActiveDocument()); return <div />; }
    // Mount the probe inside a provider and let the first snapshot arrive
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => { root?.render(<ViewerProvider viewer={viewer}><Probe /></ViewerProvider>); });
    await act(async () => { await new Promise((r) => setTimeout(r, 5)); });
    const first = seen.filter((d) => d !== undefined).at(-1)!;
    expect(first.id).toBe("d1");
    // 1. Index progress: the component renders again (the snapshot is new) but is given the same document object
    await act(async () => { listeners.forEach((l) => { l(snap(2, 1, 1)); }); });
    expect(seen.at(-1)).toBe(first);
    await act(async () => { listeners.forEach((l) => { l(snap(3, 1, 2)); }); });
    expect(seen.at(-1)).toBe(first);
    // 2. The document is laid out again (its revision moves): a new object, and from then on that one stays
    await act(async () => { listeners.forEach((l) => { l(snap(4, 2, 2)); }); });
    const changed = seen.at(-1)!;
    expect(changed).not.toBe(first);
    expect(changed.revision).toBe(2);
    await act(async () => { listeners.forEach((l) => { l(snap(5, 2, 3)); }); });
    expect(seen.at(-1)).toBe(changed);
  });
});
