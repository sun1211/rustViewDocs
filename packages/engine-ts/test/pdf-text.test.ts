// PDF text layer, navigation and links (F-PDF-17, F-PDF-18): runs with character edges, hit testing, selection and
// copy, find, turned text, bookmarks, explicit and named destinations, and link annotations.
import { describe, expect, it, vi } from "vitest";
import type { PdfHandle } from "@viewdocs/core";
import { buildPdf, type ObjDef } from "./fixtures/pdf.js";
import { openBytes } from "./helpers.js";

// Page interpretation is counted (by the page's object number) so a test can tell whether a page was interpreted again
const counted = vi.hoisted(() => ({ pages: [] as number[] }));
vi.mock("../src/pdf/page.js", async (importOriginal) => {
  // Everything is the real module; only `interpretPage` notes which page it was asked for
  const real = await importOriginal<typeof import("../src/pdf/page.js")>();
  return { ...real, interpretPage: (ctx: Parameters<typeof real.interpretPage>[0], p: Parameters<typeof real.interpretPage>[1]) => { counted.pages.push(p.num); return real.interpretPage(ctx, p); } };
});

const open = async (bytes: Uint8Array): Promise<PdfHandle> => (await openBytes("a.pdf", bytes)) as PdfHandle;

/** A multi-page PDF: page i (object 10 + i) shows `texts[i]` in Helvetica; `extra` adds objects and catalog entries. */
function pages(texts: readonly string[], extra: Readonly<Record<number, ObjDef>> = {}, catalog = "", pageEntries: (i: number) => string = () => ""): Uint8Array {
  // Catalog, page tree, one shared font; extra objects and catalog entries come from the caller
  const defs: Record<number, ObjDef> = {
    1: `<< /Type /Catalog /Pages 2 0 R ${catalog} >>`,
    2: `<< /Type /Pages /Kids [${texts.map((_, i) => `${10 + i} 0 R`).join(" ")}] /Count ${texts.length} >>`,
    5: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    ...extra,
  };
  // One page object (10 + i) and one Flate content stream (100 + i) per text
  texts.forEach((t, i) => {
    defs[10 + i] = `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents ${100 + i} 0 R /Resources << /Font << /F1 5 0 R >> >> ${pageEntries(i)} >>`;
    defs[100 + i] = (c) => c.stream("", t, true);
  });
  return buildPdf(defs, { root: 1 });
}
const line = (x: number, y: number, s: string, size = 20): string => `BT /F1 ${size} Tf ${x} ${y} Td (${s}) Tj ET\n`;

describe("F-PDF-17 text layer, selection and find", () => {
  it("[F-PDF-17] gives each run a box and ascending character edges that span it", async () => {
    // Edges are x positions of character boundaries: text.length + 1 of them, starting at the box and ending at its right side
    const h = await open(pages([line(40, 120, "Hello World")]));
    const [r] = h.textRuns(0);
    expect(r!.text).toBe("Hello World");
    expect(r!.edgesPt.length).toBe(r!.text.length + 1);
    expect(r!.edgesPt[0]).toBeCloseTo(r!.rect.x, 3);
    expect(r!.edgesPt[r!.edgesPt.length - 1]).toBeCloseTo(r!.rect.x + r!.rect.w, 3);
    for (let i = 1; i < r!.edgesPt.length; i++) expect(r!.edgesPt[i]!).toBeGreaterThanOrEqual(r!.edgesPt[i - 1]!);
    expect(r!.rect.x).toBeCloseTo(40, 3);
    // The box sits above the baseline (y grows downwards): baseline at 200 − 120 = 80
    expect(r!.rect.y).toBeLessThan(80);
    expect(r!.rect.y + r!.rect.h).toBeGreaterThan(80);
  });

  it("[F-PDF-17] joins glyph pieces of one line and writes a space across a visible gap", async () => {
    // "Hel" "lo" are one word; a 30-point gap before "World" becomes a space even though the file wrote none
    const h = await open(pages([line(10, 100, "Hel") + line(10 + 32.6, 100, "lo") + line(100, 100, "World")]));
    expect(h.textRuns(0).map((r) => r.text)).toEqual(["Hello World"]);
    expect(h.text()).toBe("Hello World");
  });

  it("[F-PDF-17] keeps separate lines apart and orders pages with a blank line between them", async () => {
    // Two lines on one page and one on the next: line feeds within a page, a blank line between pages
    const h = await open(pages([line(10, 150, "first") + line(10, 120, "second"), line(10, 150, "third")]));
    expect(h.textRuns(0).map((r) => r.text)).toEqual(["first", "second"]);
    expect(h.text()).toBe("first\nsecond\n\nthird");
  });

  it("[F-PDF-17] hit tests text and selects ranges with rectangles and copied text", async () => {
    // A point inside "World" gives a position; selecting from the start of "Hello" to the end of "World" copies both
    const h = await open(pages([line(40, 120, "Hello World")]));
    const run = h.textRuns(0)[0]!;
    const midWorld = run.edgesPt[8]! + 1;
    const hit = h.hitTest(0, { x: midWorld, y: run.rect.y + run.rect.h / 2 });
    expect(hit?.pos).toMatchObject({ page: 0, run: 0 });
    // A click beyond the text snaps to the nearest position (the end of the only run), as in Word pages
    expect(h.hitTest(0, { x: 290, y: 190 })?.pos?.offset).toBe(11);
    const from = { page: 0, run: 0, offset: 0 }, to = { page: 0, run: 0, offset: 5 };
    expect(h.text({ from, to })).toBe("Hello");
    const rects = h.selectionRects(from, to);
    expect(rects.length).toBe(1);
    expect(rects[0]!.rect.x).toBeCloseTo(run.edgesPt[0]!, 2);
    expect(rects[0]!.rect.x + rects[0]!.rect.w).toBeCloseTo(run.edgesPt[5]!, 2);
  });

  it("[F-PDF-17] keeps turned text in its own frame so selection and hit testing still work", async () => {
    // Text rotated 90° counter-clockwise on the page: the run says how it is turned and can still be hit
    const h = await open(pages(["BT /F1 20 Tf 0 1 -1 0 150 40 Tm (Rotated) Tj ET"]));
    const [r] = h.textRuns(0);
    expect(r!.text).toBe("Rotated");
    // Rotated text has its own frame: the run is described unturned and carries the angle and centre
    expect(r!.turn).toBeDefined();
    expect(Math.abs(Math.abs(r!.turn!.deg) - 90)).toBeLessThan(1);
    const cx = r!.turn!.cx, cy = r!.turn!.cy;
    expect(h.hitTest(0, { x: cx, y: cy })?.pos?.run).toBe(0);
  });

  it("[F-PDF-17] finds text across pages with case and whole-word options and exact rectangles", async () => {
    // "cat" appears in "Cat", "catalog" and "cat"; whole-word skips the catalog; hits carry rectangles inside the run
    const h = await open(pages([line(10, 150, "Cat and catalog"), line(10, 150, "a cat")]));
    // "Cat", "catalog" and "cat" match case-insensitively; the catalog hit is not a whole word
    const all = await h.find("cat", {});
    expect(all.map((x) => (x.kind === "paged" ? [x.index, x.text] : []))).toEqual([[0, "Cat"], [0, "cat"], [1, "cat"]]);
    expect((await h.find("cat", { wholeWord: true })).length).toBe(2);
    expect((await h.find("cat", { matchCase: true })).length).toBe(2);
    expect((await h.find("cat", { maxResults: 1 })).length).toBe(1);
    const hit = all[0]!;
    const run = h.textRuns(0)[0]!;
    if (hit.kind === "paged") {
      expect(hit.rect.x).toBeCloseTo(run.edgesPt[0]!, 2);
      expect(hit.rect.w).toBeCloseTo(run.edgesPt[3]! - run.edgesPt[0]!, 2);
    }
    expect(await h.find("absent", {})).toEqual([]);
  });

  it("[F-PDF-17] cancels a find through its signal", async () => {
    // An aborted signal ends the search with the typed cancellation error
    const h = await open(pages([line(10, 150, "cat"), line(10, 150, "cat")]));
    const ac = new AbortController();
    ac.abort();
    await expect(h.find("cat", {}, ac.signal)).rejects.toMatchObject({ kind: "cancelled" });
  });

  it("[F-PDF-17] validates page indexes at the boundary", async () => {
    // Out-of-range and fractional indexes are typed validation errors, not array exceptions
    const h = await open(pages([line(10, 150, "x")]));
    for (const bad of [-1, 1, 0.5, Number.NaN]) {
      expect(() => h.pageSize(bad)).toThrow(/invalid/);
      expect(() => h.textRuns(bad)).toThrow(/invalid/);
      expect(() => h.links(bad)).toThrow(/invalid/);
    }
  });
});

/** Annotation helpers. */
const link = (rect: string, action: string): string => `<< /Type /Annot /Subtype /Link /Rect ${rect} ${action} >>`;

describe("F-PDF-18 outline, destinations and links", () => {
  it("[F-PDF-18] reads bookmarks as a tree with page targets, UTF-16 titles and GoTo actions", async () => {
    // Chapter 1 (page 1) with two sections (pages 2 and 3, the second through a GoTo action); chapter 2 with a UTF-16BE title
    const bytes = pages(["a", "b", "c"], {
      20: "<< /Type /Outlines /First 21 0 R /Last 24 0 R /Count 4 >>",
      21: "<< /Title (Chapter 1) /Parent 20 0 R /Next 24 0 R /First 22 0 R /Last 23 0 R /Dest [10 0 R /Fit] >>",
      22: "<< /Title (Section 1.1) /Parent 21 0 R /Next 23 0 R /Dest [11 0 R /XYZ 0 100 0] >>",
      23: "<< /Title (Section 1.2) /Parent 21 0 R /Prev 22 0 R /A << /S /GoTo /D [12 0 R /Fit] >> >>",
      24: "<< /Title <FEFF00C400E4> /Parent 20 0 R /Prev 21 0 R /Dest [12 0 R /Fit] >>",
    }, "/Outlines 20 0 R");
    // Chapter 1 has two children; its second child uses a GoTo action; chapter 2's title is UTF-16BE
    const o = (await open(bytes)).outline();
    expect(o.map((x) => x.title)).toEqual(["Chapter 1", "Ää"]);
    expect(o[0]!.target).toEqual({ kind: "page", index: 0 });
    expect(o[0]!.children.map((c) => [c.title, c.target.index])).toEqual([["Section 1.1", 1], ["Section 1.2", 2]]);
    expect(o[1]!.target.index).toBe(2);
  });

  it("[F-PDF-18] survives bookmark cycles and returns no outline for documents without one", async () => {
    // /Next pointing back at the first item must not loop; a missing /Outlines gives an empty list
    const looped = pages(["a"], { 20: "<< /Type /Outlines /First 21 0 R >>", 21: "<< /Title (A) /Next 22 0 R /Dest [10 0 R /Fit] >>", 22: "<< /Title (B) /Next 21 0 R /Dest [10 0 R /Fit] >>" }, "/Outlines 20 0 R");
    expect((await open(looped)).outline().map((x) => x.title)).toEqual(["A", "B"]);
    expect((await open(pages(["a"]))).outline()).toEqual([]);
  });

  it("[F-PDF-18] reads URI links, explicit and named destinations and drops every other action", async () => {
    // Five annotations: URI, GoTo explicit, GoTo named (dictionary form), /Dest named (name tree), and GoToR + Launch which are dropped
    // Annotations 30 to 35 and a destination dictionary 36; only the first four become links
    const bytes = pages(["p1", "p2"], {
      30: link("[10 150 110 170]", "/A << /S /URI /URI (https://example.org/x) >>"),
      31: link("[10 120 110 140]", "/A << /S /GoTo /D [11 0 R /Fit] >>"),
      32: link("[10 90 110 110]", "/A << /S /GoTo /D (second) >>"),
      33: link("[10 60 110 80]", "/Dest (tree)"),
      34: link("[10 30 110 50]", "/A << /S /GoToR /F (other.pdf) /D [0 /Fit] >>"),
      35: link("[150 30 250 50]", "/A << /S /Launch /F (cmd.exe) >>"),
      36: "<< /D [11 0 R /Fit] >>",
    }, "/Dests << /second 36 0 R >> /Names << /Dests << /Names [(tree) [11 0 R /Fit]] >> >>", (i) => (i === 0 ? "/Annots [30 0 R 31 0 R 32 0 R 33 0 R 34 0 R 35 0 R]" : ""));
    const h = await open(bytes);
    // The two non-document actions (GoToR, Launch) were dropped, leaving URI, explicit, named and name-tree destinations
    const links = h.links(0);
    expect(links.map((l) => l.target)).toEqual([
      { kind: "url", url: "https://example.org/x" }, { kind: "page", page: 1 }, { kind: "page", page: 1 }, { kind: "page", page: 1 },
    ]);
    // The first link's rectangle: user (10,150)-(110,170) on a 200-high page is y = 30…50 in page space
    expect(links[0]!.rect).toEqual({ x: 10, y: 30, w: 100, h: 20 });
    expect(h.hitTest(0, { x: 50, y: 40 })?.link?.target).toEqual({ kind: "url", url: "https://example.org/x" });
    expect(h.links(1)).toEqual([]);
  });

  it("[F-PDF-18] does not draw link borders, so links leave the page unchanged", async () => {
    // A link annotation has no appearance: rendering with and without it gives the same pixels
    const withLink = await open(pages(["BT /F1 20 Tf 10 100 Td (x) Tj ET"], { 30: link("[0 0 300 200]", "/A << /S /URI /URI (https://e.org) >> /Border [0 0 3]") }, "", () => "/Annots [30 0 R]"));
    const without = await open(pages(["BT /F1 20 Tf 10 100 Td (x) Tj ET"]));
    const a = await withLink.render({ page: 0, scale: 1 }), b = await without.render({ page: 0, scale: 1 });
    expect(a.rgba.every((v, i) => v === b.rgba[i])).toBe(true);
  });
});

describe("F-PERF-16 reading text does not disturb the pages being viewed", () => {
  /** A PDF of `n` pages, each with its own line of text: page i is object 10 + i, its content 10 + n + i (no two objects share a number). */
  const book = (n: number): Uint8Array => {
    // Catalog, page tree and one shared font, then a page and a Flate content stream per page
    const defs: Record<number, ObjDef> = {
      1: "<< /Type /Catalog /Pages 2 0 R >>",
      2: `<< /Type /Pages /Kids [${Array.from({ length: n }, (_, i) => `${10 + i} 0 R`).join(" ")}] /Count ${n} >>`,
      5: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    };
    // Page i points at its own content stream, numbered after all the pages
    for (let i = 0; i < n; i++) {
      defs[10 + i] = `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents ${10 + n + i} 0 R /Resources << /Font << /F1 5 0 R >> >> >>`;
      defs[10 + n + i] = (c) => c.stream("", line(40, 120, `Page ${i} about apples`), true);
    }
    return buildPdf(defs, { root: 1 });
  };
  /** How many times the page with this index was interpreted since the counter was cleared. */
  const times = (i: number): number => counted.pages.filter((num) => num === 10 + i).length;

  it("[F-PERF-16] reading the text of 300 pages, and finding in them, leaves a viewed page in the page cache", async () => {
    const h = await open(book(300));
    // 1. Page 0 is viewed: interpreted once
    counted.pages.length = 0;
    await h.render({ page: 0, scale: 0.5 });
    expect(times(0)).toBe(1);
    // 2. The indexer's work: the text of every other page, then a search through all of them
    for (let i = 1; i < 300; i++) h.textRuns(i);
    const hits = await h.find("apples", { matchCase: false, maxResults: 1000 } as Parameters<PdfHandle["find"]>[1]);
    expect(hits.length).toBe(300);
    // 3. Zooming page 0 draws it from the page cache: it was not interpreted again, and neither were the pages whose text is cached
    await h.render({ page: 0, scale: 1 });
    expect(times(0)).toBe(1);
    // Finding walks all 300 pages after they were read once, so the oldest of the text-only pages were read again by then:
    // never more than twice each, and never the viewed page
    expect(counted.pages.length).toBeLessThanOrEqual(1 + 299 * 2);
  }, 60_000);

  it("[F-PERF-16] the runs read for text equal the runs of a page that was viewed first", async () => {
    // One handle reads page 7's text cold; another views the page first and reads its text from the viewed page
    const bytes = book(12);
    const cold = await open(bytes), viewed = await open(bytes);
    await viewed.render({ page: 7, scale: 0.5 });
    expect(cold.textRuns(7)).toEqual(viewed.textRuns(7));
    expect(cold.textRuns(7)[0]?.text).toContain("Page 7");
  });

  it("[F-PERF-16] a page whose text was just read is not interpreted again when it is shown next", async () => {
    // The text layer and the bitmap of a page are asked for together: the second reuses what the first made
    const h = await open(book(5));
    counted.pages.length = 0;
    h.textRuns(3);
    await h.render({ page: 3, scale: 0.5 });
    expect(times(3)).toBe(1);
  });

  it("[F-PERF-16] the text of pages is kept in a bounded cache: a page read long ago is read again, a recent one is not", async () => {
    // 100 pages read in order: the runs cache holds the last 64
    const h = await open(book(100));
    counted.pages.length = 0;
    for (let i = 0; i < 100; i++) h.textRuns(i);
    // Reading the last page again is free; the first page is read from scratch
    h.textRuns(99);
    expect(times(99)).toBe(1);
    h.textRuns(0);
    expect(times(0)).toBe(2);
  });
});
