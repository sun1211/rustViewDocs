// @vitest-environment jsdom
// [F-UI-20] A slide's audio and video players abandon their load before their blob URLs are revoked, so changing slides quickly never
// makes the browser fetch a revoked URL (it logged "ERR_FILE_NOT_FOUND" in the console and failed the keyboard end-to-end spec now and then).
import { act, type ReactElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { ViewerApi } from "@viewdocs/core/services";
import { ViewerProvider } from "@viewdocs/react";
import { SlideMedia } from "../src/viewers/slide-media.js";

/** A viewer that knows one slide with one video (only `media` and what the provider needs exist). */
function fakeViewer(): ViewerApi {
  const item = { id: "m1", kind: "video" as const, mime: "video/mp4", bytes: new Uint8Array(8), rect: { x: 0, y: 0, w: 100, h: 50 } };
  // Boundary cast: the provider and the layer use only these members
  return {
    onChange: () => () => undefined,
    snapshot: async () => ({ revision: 0, documents: [], activeId: undefined }),
    media: async () => [item],
  } as unknown as ViewerApi;
}

describe("the media layer of a slide", () => {
  let root: Root | undefined;
  let container: HTMLElement | undefined;
  beforeAll(() => { (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true; });
  afterEach(() => { root = undefined; container?.remove(); vi.restoreAllMocks(); });

  /** Renders the layer inside a provider. */
  async function show(element: ReactElement): Promise<void> {
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => { root?.render(<ViewerProvider viewer={fakeViewer()}>{element}</ViewerProvider>); });
    // The media request resolves, and the players mount
    await act(async () => { await new Promise((r) => setTimeout(r, 0)); });
  }

  it("[F-UI-20] when the slide changes, the players drop their load first and the URLs are revoked after, once each", async () => {
    // 1. jsdom has no blob URLs or media loading: record the order of what the layer does
    const events: string[] = [];
    let n = 0;
    Object.assign(URL, { createObjectURL: () => `blob:fake-${++n}`, revokeObjectURL: (u: string) => { events.push(`revoke ${u}`); } });
    vi.spyOn(HTMLMediaElement.prototype, "load").mockImplementation(function load(this: HTMLMediaElement) { events.push(`load, src ${this.getAttribute("src") ?? "none"}`); });
    await show(<SlideMedia docId="d1" index={0} cssPerPt={1} />);
    expect(document.querySelectorAll('[data-testid="slide-video"]')).toHaveLength(1);
    expect(events).toEqual([]);
    // 2. The slide is left (the layer unmounts): the player aborts its load with no source, and only then is the URL given back
    await act(async () => { root?.unmount(); });
    await act(async () => { await Promise.resolve(); });
    expect(events).toEqual(["load, src none", "revoke blob:fake-1"]);
  });
});
