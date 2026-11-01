// Word engine features (F-WORD-*). Fixtures are generated in fixtures/ooxml.ts.
import { describe, expect, it } from "vitest";
import type { WordHandle } from "@viewdocs/core";
import { docx, docxFeatures } from "./fixtures/ooxml.js";
import { inked, openBytes, pixel } from "./helpers.js";

const word = async (bytes = docx()): Promise<WordHandle> => (await openBytes("a.docx", bytes)) as WordHandle;
const texts = (h: WordHandle, page: number): string[] => h.textRuns(page).map((r) => r.text);

describe("word", () => {
  it("[F-WORD-01] [F-WORD-09] opens, paginates US Letter pages and renders bitmaps at the requested scale", async () => {
    const h = await word();
    // US Letter pages (612x792 pt)
    expect(h.pageCount).toBeGreaterThan(2);
    expect(h.pageSize(0)).toEqual({ w: 612, h: 792 });
    // Rendering at 0.5 halves the pixel size; the page has ink but a white margin
    const bmp = await h.render({ page: 0, scale: 0.5 });
    expect([bmp.width, bmp.height]).toEqual([306, 396]);
    // Text was drawn (ink on the page) and the page background is white
    expect(inked(bmp)).toBeGreaterThan(1000);
    expect(pixel(bmp, 2, 2)).toEqual([255, 255, 255, 255]);
  });

  it("[F-WORD-02] [F-WORD-03] [F-WORD-07] resolves styles, alignment and list labels into the text layer", async () => {
    const h = await word();
    const t = texts(h, 0);
    expect(t).toContain("Quarterly Report");
    expect(t.some((x) => x.startsWith("1.\tFirst item"))).toBe(true);
    // The centred heading run starts right of the left margin
    const red = h.textRuns(0).find((r) => r.text === "Bold red centered")!;
    expect(red.rect.x).toBeGreaterThan(150);
  });

  it("[F-WORD-11] [F-WORD-12] draws headers, live page numbers and footnotes", async () => {
    const h = await word();
    const n = h.pageCount;
    // Header text on page 1; PAGE/NUMPAGES fields resolved on the last page
    expect(texts(h, 0)).toContain("Confidential header");
    expect(texts(h, n - 1).some((x) => x.includes(`Page ${n}`) && x.includes(`of ${n}`))).toBe(true);
    // The footnote sits on the page of its reference only
    expect(texts(h, 0)).toContain("1 Footnote body text");
    expect(texts(h, 1)).not.toContain("1 Footnote body text");
  });

  it("[F-WORD-15] [F-WORD-20] exposes links (external and bookmark → page) and the heading outline", async () => {
    const h = await word();
    // One external link and one internal bookmark link on page 1
    const links = h.links(0);
    expect(links.some((l) => l.target.kind === "url" && l.target.url === "https://example.com/")).toBe(true);
    expect(links.some((l) => l.target.kind === "page" && l.target.page === 0)).toBe(true);
    expect(h.outline()[0]).toMatchObject({ title: "Quarterly Report", target: { kind: "page", index: 0 } });
  });

  it("[F-WORD-21] hit tests, selects, copies and finds with exact rectangles", async () => {
    const h = await word();
    // A hit just past the third glyph edge lands at offset 3
    const run = h.textRuns(0).find((r) => r.text === "Quarterly Report")!;
    const hit = h.hitTest(0, { x: run.edgesPt[3]! + 0.5, y: run.rect.y + run.rect.h / 2 });
    expect(hit?.pos?.offset).toBe(3);
    const ri = h.textRuns(0).indexOf(run);
    expect(h.text({ from: { page: 0, run: ri, offset: 0 }, to: { page: 0, run: ri, offset: 9 } })).toBe("Quarterly");
    expect(h.selectionRects({ page: 0, run: ri, offset: 0 }, { page: 0, run: ri, offset: 9 })).toHaveLength(1);
    // Find is case-insensitive by default and honours maxResults
    const hits = await h.find("lorem ipsum", { maxResults: 5 });
    expect(hits).toHaveLength(5);
    expect(hits[0]!.kind === "paged" && hits[0]!.rect.w).toBeGreaterThan(20);
    expect(await h.find("LOREM", { matchCase: true })).toHaveLength(0);
  });

  it("[F-WORD-17] shows tracked changes and comments with markup, hides deletions without it", async () => {
    const h = await word(docxFeatures());
    // With markup on (the default) deleted text is shown and comments get a margin balloon
    const line = (): string => h.textRuns(0).map((r) => r.text).find((t) => t.startsWith("Kept")) ?? "";
    expect(line()).toContain("removed");
    // The comment balloon (pale fill, red outline) is drawn in the right margin next to the commented line
    const kept = h.textRuns(0).find((r) => r.text.startsWith("Kept"))!;
    const bmp = await h.render({ page: 0, scale: 1 });
    expect(pixel(bmp, 612 - 72 + 20, kept.rect.y + 2)).toEqual([253, 240, 242, 255]);
    // Markup off: deletions disappear, insertions stay
    h.setView({ mode: "print", markup: false, fieldCodes: false, paper: "light" });
    expect(line()).not.toContain("removed");
    expect(line()).toContain("inserted");
  });

  it("[F-WORD-18] toggles field codes", async () => {
    const h = await word(docxFeatures());
    expect(texts(h, 0)).toContain("2026");
    // Field codes on: the instruction text replaces the result
    h.setView({ mode: "print", markup: true, fieldCodes: true, paper: "light" });
    expect(texts(h, 0).some((t) => t.includes('{ DATE \\@ "yyyy" }'))).toBe(true);
  });

  it("[F-WORD-19] web, read and dark-paper views", async () => {
    const h = await word();
    const print = h.pageCount;
    // Web view is one tall page; read view reflows into more, smaller pages
    h.setView({ mode: "web", markup: true, fieldCodes: false, paper: "light" });
    expect(h.pageCount).toBe(1);
    expect(h.pageSize(0).h).toBeGreaterThan(792);
    h.setView({ mode: "read", markup: true, fieldCodes: false, paper: "dark" });
    expect(h.pageCount).toBeGreaterThan(print);
    // Dark paper: the background pixel is dark
    const bmp = await h.render({ page: 0, scale: 0.25 });
    expect(pixel(bmp, 1, 1)[0]).toBeLessThan(60);
  });

  it("[F-WORD-04] [F-WORD-05] draws dot leaders on right tabs and paragraph borders", async () => {
    const h = await word(docxFeatures());
    const run = h.textRuns(0).find((r) => r.text.startsWith("Chapter"))!;
    // The right-aligned "7" ends at the 9000-twip (450 pt) stop measured from the margin
    expect(run.rect.x + run.rect.w).toBeGreaterThan(72 + 440);
    const bmp = await h.render({ page: 0, scale: 1 });
    const bordered = h.textRuns(0).find((r) => r.text === "Bordered paragraph")!;
    // A red rule sits just above the bordered paragraph
    const [r, g, b] = pixel(bmp, 200, bordered.rect.y - 1.5);
    expect(r > 180 && g < 80 && b < 80).toBe(true);
  });

  it("[F-WORD-08] repeats table header rows on every page the table continues on", async () => {
    const h = await word(docxFeatures());
    // Every page carrying table body rows must repeat the header row
    const pagesWithRows = [...Array(h.pageCount).keys()].filter((p) => texts(h, p).some((t) => /^row \d+/.test(t)));
    expect(pagesWithRows.length).toBeGreaterThan(1);
    for (const p of pagesWithRows) expect(texts(h, p).some((t) => t.startsWith("HEADER A"))).toBe(true);
  });

  it("[F-WORD-10] [F-WORD-12] [F-WORD-14] lays out columns, endnotes and floating pictures", async () => {
    const h = await word(docxFeatures());
    // Column text on the right half of a page proves two-column layout
    const last = h.pageCount - 1;
    // Two-column section: some column text starts in the right half of the page
    const colPages = [...Array(h.pageCount).keys()].filter((p) => texts(h, p).some((t) => t.startsWith("Column text")));
    expect(colPages.some((p) => h.textRuns(p).some((r) => r.text.startsWith("Column text") && r.rect.x > 300))).toBe(true);
    expect(texts(h, last)).toContain("1 Endnote body");
    // The anchored picture is placed at 400 pt from the page's left edge
    const bmp = await h.render({ page: 0, scale: 1 });
    expect(inked(bmp)).toBeGreaterThan(0);
    expect(pixel(bmp, 420, 70)).not.toEqual([255, 255, 255, 255]);
  });

  it("[F-WORD-25] reports substituted fonts and renders tiles", async () => {
    const h = await word();
    expect(h.missingFonts).toContain("Calibri");
    // A 64pt square at 4x gives a 256px tile
    const tile = await h.renderArea({ page: 0, scale: 4, area: { x: 72, y: 72, w: 64, h: 64 } });
    expect([tile.width, tile.height]).toEqual([256, 256]);
  });
});
