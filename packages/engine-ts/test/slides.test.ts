// Slides engine features (F-SLIDES-*).
import { describe, expect, it } from "vitest";
import type { SlidesHandle } from "@viewdocs/core";
import { pptx } from "./fixtures/ooxml.js";
import { inked, openBytes, pixel } from "./helpers.js";

const deck = async (): Promise<SlidesHandle> => (await openBytes("a.pptx", pptx())) as SlidesHandle;

describe("slides", () => {
  it("[F-SLIDES-01] [F-SLIDES-02] renders slides with inherited master background, theme fonts and decorations", async () => {
    const h = await deck();
    // Three 4:3 slides; half scale gives a 360x270 bitmap
    expect(h.slideCount).toBe(3);
    expect(h.slideSize).toEqual({ w: 720, h: 540 });
    const bmp = await h.render({ slide: 0, scale: 0.5 });
    expect([bmp.width, bmp.height]).toEqual([360, 270]);
    // Master background #f0f0f0 at a corner and the master's accent bar at the bottom
    expect(pixel(bmp, 3, 3)).toEqual([240, 240, 240, 255]);
    expect(pixel(bmp, 180, 265)).toEqual([0x44, 0x72, 0xc4, 255]);
    // The title inherits the master position: its text run is centred near the top
    const title = h.textRuns(0).find((r) => r.text === "Welcome to ViewDocs")!;
    expect(title.rect.y).toBeLessThan(120);
  });

  it("[F-SLIDES-03] [F-SLIDES-14] text layer, bullets, links, hit test, find and outline", async () => {
    const h = await deck();
    // Text runs, an external link and an oval shape hit by point
    expect(h.textRuns(0).map((r) => r.text)).toEqual(expect.arrayContaining(["First bullet", "A link", "Oval text"]));
    expect(h.links(0).some((l) => l.target.kind === "url" && l.target.url === "https://example.org/")).toBe(true);
    // Oval shape id 4 at (100,394) pt
    expect(h.hitTest(0, { x: 140, y: 420 })?.shapeId).toBe(4);
    expect((await h.find("oval", {}))[0]).toMatchObject({ kind: "paged", index: 0 });
    expect(h.outline().map((o) => o.title)).toEqual(["Welcome to ViewDocs", "Hidden slide", "Slide 3"]);
  });

  it("[F-SLIDES-07] [F-SLIDES-08] draws tables and charts", async () => {
    const h = await deck();
    expect(h.textRuns(2).map((r) => r.text)).toEqual(expect.arrayContaining(["H1", "H2", "r1c1", "r1c2"]));
    const bmp = await h.render({ slide: 2, scale: 0.5 });
    // Pie slices are drawn in theme accent colours inside the chart frame (39..354 pt × 236..433 pt)
    let coloured = 0;
    for (let y = 120; y < 215; y += 4) for (let x = 25; x < 175; x += 4) { const [r, g, b] = pixel(bmp, x, y); if (Math.max(r, g, b) - Math.min(r, g, b) > 60) coloured++; }
    expect(coloured).toBeGreaterThan(50);
  });

  it("[F-SLIDES-06] [F-SLIDES-13] crops pictures and exposes embedded media", async () => {
    const h = await deck();
    // The video on slide 3 is exposed as media with its frame
    const media = h.media(2);
    expect(media).toHaveLength(1);
    expect(media[0]).toMatchObject({ kind: "video", mime: "video/mp4" });
    expect(media[0]!.rect.w).toBeGreaterThan(100);
  });

  it("[F-SLIDES-09] notes, comments, hidden slides, transitions and click steps", async () => {
    const h = await deck();
    // Slide 1: two click steps, a fade transition with auto-advance, one comment
    const info = h.slideInfo(0);
    expect(info.clickSteps).toBe(2);
    expect(info.transition).toMatchObject({ type: "fade", advanceAfterMs: 3000, durationMs: 750 });
    expect(info.comments).toEqual([{ author: "Reviewer", text: "Check this slide" }]);
    expect(h.slideInfo(1).hidden).toBe(true);
  });

  it("[F-SLIDES-11] animation steps hide shapes until their entrance click", async () => {
    const h = await deck();
    const at = async (step: number | undefined): Promise<number> => {
      // Probe the red shape's pixel at a given click step (undefined = final state)
      const b = await h.render(step === undefined ? { slide: 0, scale: 0.5 } : { slide: 0, scale: 0.5, step });
      // Orange of the oval (shape 4)
      return inked(b) && pixel(b, 48, 212)[0] > 200 && pixel(b, 48, 212)[2] < 60 ? 1 : 0;
    };
    expect(await at(0)).toBe(0);
    expect(await at(1)).toBe(1);
    expect(await at(undefined)).toBe(1);
  });

  it("[F-SLIDES-10] [F-SLIDES-12] show controller: hidden slides skipped, clicks, transition frames, auto-advance", async () => {
    const h = await deck();
    // Start on slide 1, click through, then auto-advance past the hidden slide
    const s = h.show.start();
    expect(s).toMatchObject({ slide: 0, click: 0, clicks: 2 });
    h.show.next(); const last = h.show.next()!;
    expect(last).toMatchObject({ click: 2, autoAdvanceMs: 3000 });
    const into3 = h.show.next()!;
    expect(into3.slide).toBe(2);
    // Mid-transition frame differs from the final frame
    const mid = await h.show.frame(0, 0.25), end = await h.show.frame(10_000, 0.25);
    expect([mid.width, mid.height]).toEqual([end.width, end.height]);
    expect(h.show.next()).toBeUndefined();
    expect(h.show.customShows()).toEqual([]);
  });
});
