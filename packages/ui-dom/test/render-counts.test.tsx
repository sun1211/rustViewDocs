// @vitest-environment jsdom
// How often two busy components render (performance round 3, low items): the thumbnail list follows scroll events once per animation
// frame, and the slide show re-renders on a pointer move only when it has to wake the controls.
import { Profiler, act, type ReactElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { Bitmap } from "@viewdocs/core/domain";
import type { ViewerApi } from "@viewdocs/core/services";
import { ViewerProvider } from "@viewdocs/react";
import { ThumbnailList } from "../src/components/thumbnail-list.js";
import { SlideshowScreen } from "../src/viewers/slideshow-screen.js";

/** A viewer that answers every thumbnail and frame with a small bitmap. */
const fakeViewer = (): ViewerApi => ({
  onChange: () => () => undefined, snapshot: async () => ({ revision: 0, documents: [], searchIndex: { pending: 0, revision: 0 } }),
  thumbnail: async (): Promise<Bitmap> => ({ width: 2, height: 2, rgba: new Uint8Array(16) }),
  showFrame: async (): Promise<Bitmap> => ({ width: 2, height: 2, rgba: new Uint8Array(16) }),
  // The slide's media list (the show asks once per slide): none
  media: async () => [],
  // Boundary cast: only the members these two components call exist
}) as unknown as ViewerApi;

describe("render counts", () => {
  let root: Root | undefined;
  let container: HTMLElement | undefined;
  /** Animation frames waiting to run: the test decides when a frame happens. */
  const frames: (() => void)[] = [];
  beforeAll(() => {
    // React's act() only works when the environment says it is a test; jsdom has no layout, so elements get a size and observers a stub
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 1000 });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 800 });
    HTMLCanvasElement.prototype.getContext = (() => undefined) as unknown as HTMLCanvasElement["getContext"];
    (globalThis as { ResizeObserver?: unknown }).ResizeObserver = class { constructor(private readonly cb: () => void) {} observe(): void { this.cb(); } unobserve(): void {} disconnect(): void {} };
    window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener: () => undefined, removeEventListener: () => undefined })) as unknown as typeof window.matchMedia;
  });
  afterEach(async () => { if (root) await act(async () => { root?.unmount(); }); root = undefined; container?.remove(); frames.length = 0; vi.unstubAllGlobals(); vi.useRealTimers(); });

  /** Mounts an element in a fresh container, wrapped in a Profiler that counts commits. */
  async function mount(element: ReactElement): Promise<{ readonly commits: () => number }> {
    // The Profiler reports every commit of what it wraps; the count is what the tests compare
    let commits = 0;
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => { root?.render(<Profiler id="p" onRender={() => { commits++; }}><ViewerProvider viewer={fakeViewer()}>{element}</ViewerProvider></Profiler>); });
    // Let promises settle: with the timers faked, time is advanced by hand instead of waited for
    await act(async () => { if (vi.isFakeTimers()) await vi.advanceTimersByTimeAsync(5); else await new Promise((r) => setTimeout(r, 5)); });
    return { commits: () => commits };
  }

  it("[F-UI-18] twenty scroll events within one frame render the thumbnail list once, and it shows the last position", async () => {
    // Frames are taken by hand: nothing is rendered until the test lets one run
    vi.stubGlobal("requestAnimationFrame", (cb: () => void) => { frames.push(cb); return frames.length; });
    vi.stubGlobal("cancelAnimationFrame", () => undefined);
    const sizes = Array.from({ length: 300 }, () => ({ w: 612, h: 792 }));
    const list = await mount(<ThumbnailList docId="d1" revision={1} kind="page" sizes={sizes} current={0} onSelect={() => undefined} />);
    const scroller = container!.querySelector('[data-testid="thumbnail-list"]') as HTMLElement;
    const before = list.commits();
    // Twenty scroll events with growing positions, all before the next frame: no render yet
    for (let i = 1; i <= 20; i++) { scroller.scrollTop = i * 400; await act(async () => { scroller.dispatchEvent(new window.Event("scroll")); }); }
    expect(list.commits()).toBe(before);
    expect(frames).toHaveLength(1);
    // The frame arrives: one render, at the last position (the items near 8,000 px are mounted, the first ones are not)
    await act(async () => { frames.splice(0).forEach((f) => { f(); }); });
    expect(list.commits()).toBe(before + 1);
    const mounted = [...container!.querySelectorAll('[data-testid="thumbnail"]')].length;
    expect(mounted).toBeGreaterThan(0);
    expect(container!.querySelector('[aria-label="Page 1"]')).toBeNull();
    // Another burst needs another frame request: the first was consumed
    scroller.scrollTop = 0;
    await act(async () => { scroller.dispatchEvent(new window.Event("scroll")); });
    expect(frames).toHaveLength(1);
  });

  it("[F-UI-18] pointer moves over a slide show whose controls are showing do not re-render it, and the first move after it went idle does", async () => {
    // The show's timers (the controls hide after a pause) are driven by hand; frames are left alone
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const step = { slide: 0, click: 0, clicks: 0, durationMs: 0 };
    const show = await mount(<SlideshowScreen docId="d1" step={step} slideCount={3} slideSize={{ w: 720, h: 540 }} onNext={() => undefined} onPrevious={() => undefined} onGoto={() => undefined} onExit={() => undefined} />);
    const stage = container!.querySelector('[data-testid="slideshow"]') as HTMLElement;
    // 1. Controls showing: thirty pointer moves cause no render
    const settled = show.commits();
    for (let i = 0; i < 30; i++) await act(async () => { stage.dispatchEvent(new window.MouseEvent("pointermove", { bubbles: true })); });
    expect(show.commits()).toBe(settled);
    expect(stage.className).not.toContain("is-idle");
    // 2. After the pause the controls hide (one render)
    await act(async () => { await vi.advanceTimersByTimeAsync(3000); });
    expect(stage.className).toContain("is-idle");
    // 3. The first move wakes them (one render); the moves after it cost nothing again
    const idle = show.commits();
    await act(async () => { stage.dispatchEvent(new window.MouseEvent("pointermove", { bubbles: true })); });
    expect(stage.className).not.toContain("is-idle");
    expect(show.commits()).toBe(idle + 1);
    const awake = show.commits();
    for (let i = 0; i < 10; i++) await act(async () => { stage.dispatchEvent(new window.MouseEvent("pointermove", { bubbles: true })); });
    expect(show.commits()).toBe(awake);
  });
});
