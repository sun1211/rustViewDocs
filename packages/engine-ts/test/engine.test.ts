import { describe, expect, it } from "vitest";
import { testing, sceneToSvg, type SheetHandle, type SlidesHandle, type WordHandle } from "@viewdocs/core";
import { createEngine } from "../src/index.js";
import { docx, pptx, xlsx } from "./fixtures.js";

const engine = createEngine();

// Run the shared contract suite against this engine with generated fixtures
testing.engineContractTests(
  { describe, it: it as never, expect: expect as never },
  () => createEngine(),
  {
    word: { name: "a.docx", bytes: docx(), text: "Quarterly Report" },
    sheet: { name: "a.xlsx", bytes: xlsx(), text: "Alpha" },
    slides: { name: "a.pptx", bytes: pptx(), text: "Welcome to ViewDocs" },
  },
);

describe("word", () => {
  it("paginates, finds, links and outlines", async () => {
    // Scenario: a multi-page document with a heading, list, table, picture, links, tracked changes, header/footer and a footnote
    const h = (await engine.open({ name: "a.docx", bytes: docx() })) as WordHandle;
    // 120 paragraphs do not fit on one letter page
    expect(h.pageCount).toBeGreaterThan(2);
    expect(h.pageSize(0)).toEqual({ w: 612, h: 792 });
    const text = await h.plainText();
    expect(text).toContain("Inserted text");
    // Deleted tracked text must not be shown; inserted text must be
    expect(text).not.toContain("SECRET");
    // Search returns one hit per matching line
    const hits = await h.find("lorem ipsum");
    expect(hits.length).toBeGreaterThan(10);
    const outline = await h.outline();
    // The Heading 1 paragraph becomes the first outline entry
    expect(outline[0]?.title).toBe("Quarterly Report");
    const links = await h.links(0);
    expect(links.some((l) => l.kind === "url" && l.target === "https://example.com/")).toBe(true);
    // The "go to top" bookmark link is resolved to the page that holds the bookmark
    expect(links.some((l) => l.kind === "internal" && l.target === "page:0")).toBe(true);
    const scene = await h.renderScene(0);
    // The numbered list label is drawn
    const label = scene.items.find((i) => i.type === "text" && i.text === "1.");
    expect(label).toBeDefined();
    expect(scene.items.some((i) => i.type === "image")).toBe(true);
    // Direct run formatting (bold, red, 16 pt) survives into the scene
    const red = scene.items.find((i) => i.type === "text" && i.text.includes("Bold red"));
    expect(red && red.type === "text" && red.color).toBe("#ff0000");
    expect(red && red.type === "text" && red.font.bold).toBe(true);
    const svg = sceneToSvg(scene);
    expect(svg.startsWith("<svg")).toBe(true);
    expect(h.info().title).toBe("Q Report");
  });

  it("draws headers, footers with page fields, and footnotes", async () => {
    const h = (await engine.open({ name: "a.docx", bytes: docx() })) as WordHandle;
    // Helper: all text strings drawn on a page
    const texts = (page: number) => (h.renderScene(page) as { items: { type: string; text?: string }[] }).items.filter((i) => i.type === "text").map((i) => i.text);
    // The header appears on page 1
    expect(texts(0)).toContain("Confidential header");
    expect(texts(0)).toContain("Footnote body text".slice(0, 0) + "Footnote body text");
    expect(texts(0).filter((t) => t === "1").length).toBeGreaterThan(1);
    // The footnote belongs only to the page that references it
    expect(texts(1)).not.toContain("Footnote body text");
    const n = h.pageCount;
    expect(texts(1)).toContain("2");
    // PAGE and NUMPAGES fields show live values: the last page shows its own number
    expect(texts(n - 1)).toContain(String(n));
    expect(texts(0).filter((t) => t === String(n))).toHaveLength(1);
  });

  it("keeps text inside the margins", async () => {
    const h = (await engine.open({ name: "a.docx", bytes: docx() })) as WordHandle;
    // Every body text item must stay inside the left/right margins and above the footer area
    for (const it of (await h.renderScene(1)).items) {
      if (it.type === "text") {
        // Left margin is one inch (72 pt)
        expect(it.x).toBeGreaterThan(71.9);
        expect(it.x + it.width).toBeLessThan(612 - 72 + 1);
        expect(it.y).toBeLessThan(792 - 36);
      }
    }
  });
});

describe("sheet", () => {
  it("formats values, geometry, links, conditional formats", async () => {
    // Scenario: two sheets (one hidden), formats, styles, a merge, a frozen pane, links, conditional formats and drawings
    const h = (await engine.open({ name: "a.xlsx", bytes: xlsx() })) as SheetHandle;
    expect(h.sheets.map((s) => [s.name, s.visible])).toEqual([["Data", "visible"], ["Hidden", "hidden"]]);
    const s = h.sheet(0);
    const cells = s.window(0, 10, 0, 10);
    // Helper to find a displayed cell by position
    const at = (r: number, c: number) => cells.find((x) => x.r === r && x.c === c);
    expect(at(0, 0)?.text).toBe("Name");
    expect(at(1, 0)?.text).toBe("Alpha");
    // Custom currency format from the styles part
    expect(at(1, 1)?.text).toBe("$1,234.50");
    // Built-in date format 14 applied to serial 45000
    expect(at(1, 2)?.text).toBe("3/15/2023");
    // Built-in percent format 10
    expect(at(2, 2)?.text).toBe("25.60%");
    expect(at(1, 1)?.numeric).toBe(true);
    expect(at(3, 2)?.text).toBe("TRUE");
    // Error cells carry the error text
    expect(at(4, 0)?.error).toBe("#DIV/0!");
    expect(at(4, 2)?.text).toBe("inline");
    // Rule "greater than 100" matches 1234.5 and applies the dxf fill
    expect(at(1, 1)?.cf?.styleOverride?.fill).toBe("#ffc7ce");
    expect(at(2, 1)?.cf?.styleOverride?.fill).toBeUndefined();
    // Colour scale: the largest value gets the end colour, the smallest the start colour
    expect(at(1, 2)?.cf?.scaleFill).toBe("#00ff00");
    expect(at(2, 2)?.cf?.scaleFill).toBe("#ffffff");
    expect(h.styles()[at(0, 0)!.style]?.font.bold).toBe(true);
    const g = s.geometry();
    // 20 characters wide = 140 px at 7 px per character
    expect(g.colWidths[0]).toBe(140);
    // 30 pt custom row height = 40 px
    expect(g.rowHeights[1]).toBe(40);
    expect(g.freeze).toEqual({ rows: 1, cols: 1 });
    expect(g.showGridlines).toBe(false);
    expect(g.merges).toEqual([{ r0: 5, c0: 0, r1: 6, c1: 1 }]);
    // The merged range A6:B7 extends the used area to row 7
    expect(s.used).toEqual({ rows: 7, cols: 3 });
    expect(s.hyperlinks().map((l) => [l.r, l.target, l.internal])).toEqual([[2, "https://example.com/x", false], [3, "Hidden!A1", true]]);
    // Formula text is kept for inspection while the cached value is displayed
    expect(s.cellInfo(3, 1).formula).toBe("SUM(B2:B3)");
    // Find is case-insensitive and matches the displayed text
    expect(s.find("beta")).toEqual([{ r: 2, c: 0, text: "Beta" }]);
  });

  it("exposes images, charts and sparklines", async () => {
    const h = (await engine.open({ name: "a.xlsx", bytes: xlsx() })) as SheetHandle;
    const s = h.sheet(0);
    // Drawings: one picture and one chart anchored to cells
    const [img] = s.images();
    expect(img?.mime).toBe("image/png");
    // Rows 0-9: 20 + 40 (custom height) + 8 x 20 = 220 px down; 952500 EMU = 100 px wide, 476250 = 50 px tall
    expect(img?.rect).toEqual({ x: 0, y: 220, w: 100, h: 50 });
    // The chart is rendered to primitives; its position is 4 columns right of the sheet origin
    const [chart] = s.charts();
    expect(chart?.title).toBe("Sales");
    expect(chart?.rect.x).toBe(140 + 64 * 3);
    const texts = chart!.scene.items.filter((i) => i.type === "text").map((i) => (i.type === "text" ? i.text : ""));
    expect(texts).toContain("Alpha");
    expect(texts).toContain("Amount");
    expect(chart!.scene.items.filter((i) => i.type === "rect").length).toBeGreaterThan(3);
    expect(s.sparklines()).toEqual([{ r: 1, c: 3, kind: "column", values: [1234.5, 10], color: "#00aa00" }]);
  });

  it("reads CSV", async () => {
    // Scenario: CSV with a quoted field containing a comma
    const h = (await engine.open({ name: "d.csv", bytes: new TextEncoder().encode('a,b\n1,"x,y"\n') })) as SheetHandle;
    // Cells come back in reading order: the quoted comma stays inside one field
    // Numeric-looking fields become numbers (right-aligned), others stay text
    const c = h.sheet(0).window(0, 5, 0, 5);
    expect(c.map((x) => x.text)).toEqual(["a", "b", "1", "x,y"]);
    expect(c[2]?.numeric).toBe(true);
  });
});

describe("slides", () => {
  it("inherits from master/layout and reports structure", async () => {
    // Scenario: master + layout + 3 slides (one hidden, one with a table), a theme, a hyperlink and animation clicks
    const h = (await engine.open({ name: "a.pptx", bytes: pptx() })) as SlidesHandle;
    expect(h.slideCount).toBe(3);
    // 9144000 x 6858000 EMU = 720 x 540 pt
    expect(h.slideSize).toEqual({ w: 720, h: 540 });
    expect(h.slideInfo(0).title).toBe("Welcome to ViewDocs");
    expect(h.slideInfo(0).transition).toBe("fade");
    expect(h.slideInfo(1).hidden).toBe(true);
    expect(h.clickCount(0)).toBe(2);
    const scene = await h.renderScene(0);
    // The slide has no background: it inherits the master's
    expect(scene.background).toBe("#f0f0f0");
    const title = scene.items.find((i) => i.type === "text" && i.text.includes("Welcome"));
    // Title style comes from the master via the title placeholder: 40 pt bold, theme major font, theme colour tx2
    expect(title && title.type === "text" && [title.font.size, title.font.bold, title.font.family, title.color]).toEqual([40, true, "Georgia", "#44546a"]);
    // The body placeholder inherits a bullet from the master body style
    const bullet = scene.items.find((i) => i.type === "text" && i.text === "•");
    expect(bullet).toBeDefined();
    // The master's accent bar is drawn under the slide content
    expect(scene.items.some((i) => i.type === "rect" && i.fill === "#4472c4")).toBe(true); // master decoration
    expect(scene.items.some((i) => i.type === "path" && i.fill === "#ff8800")).toBe(true);
    expect(scene.items.some((i) => i.type === "image")).toBe(true);
    const links = await h.links(0);
    expect(links.some((l) => l.kind === "url" && l.target === "https://example.org/")).toBe(true);
    // A point inside the oval shape (id 4) hits that shape
    const hit = await h.hitTest(0, 100 + 10, 394 + 20);
    expect(hit?.shapeId).toBe(4);
    expect((await h.find("oval"))[0]?.index).toBe(0);
    // Outline = slide titles; slides without a title fall back to "Slide N"
    expect((await h.outline()).map((o) => o.title)).toEqual(["Welcome to ViewDocs", "Hidden slide", "Slide 3"]);
    // The table slide draws its four cells' text in row-major order
    const t = await h.renderScene(2);
    expect(t.items.filter((i) => i.type === "text").map((i) => (i.type === "text" ? i.text : ""))).toEqual(["H1", "H2", "r1c1", "r1c2"]);
  });
});
