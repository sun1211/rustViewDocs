import { describe, expect, it } from "vitest";
import { testing, sceneToSvg, type SheetHandle, type SlidesHandle, type WordHandle } from "@viewdocs/core";
import { createEngine } from "../src/index.js";
import { docx, pptx, xlsx } from "./fixtures.js";

const engine = createEngine();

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
    const h = (await engine.open({ name: "a.docx", bytes: docx() })) as WordHandle;
    expect(h.pageCount).toBeGreaterThan(2);
    expect(h.pageSize(0)).toEqual({ w: 612, h: 792 });
    const text = await h.plainText();
    expect(text).toContain("Inserted text");
    expect(text).not.toContain("SECRET");
    const hits = await h.find("lorem ipsum");
    expect(hits.length).toBeGreaterThan(10);
    const outline = await h.outline();
    expect(outline[0]?.title).toBe("Quarterly Report");
    const links = await h.links(0);
    expect(links.some((l) => l.kind === "url" && l.target === "https://example.com/")).toBe(true);
    expect(links.some((l) => l.kind === "internal" && l.target === "page:0")).toBe(true);
    const scene = await h.renderScene(0);
    const label = scene.items.find((i) => i.type === "text" && i.text === "1.");
    expect(label).toBeDefined();
    expect(scene.items.some((i) => i.type === "image")).toBe(true);
    const red = scene.items.find((i) => i.type === "text" && i.text.includes("Bold red"));
    expect(red && red.type === "text" && red.color).toBe("#ff0000");
    expect(red && red.type === "text" && red.font.bold).toBe(true);
    const svg = sceneToSvg(scene);
    expect(svg.startsWith("<svg")).toBe(true);
    expect(h.info().title).toBe("Q Report");
  });

  it("keeps text inside the margins", async () => {
    const h = (await engine.open({ name: "a.docx", bytes: docx() })) as WordHandle;
    for (const it of (await h.renderScene(1)).items) {
      if (it.type === "text") {
        expect(it.x).toBeGreaterThan(71.9);
        expect(it.x + it.width).toBeLessThan(612 - 72 + 1);
        expect(it.y).toBeLessThan(792 - 72 + 15);
      }
    }
  });
});

describe("sheet", () => {
  it("formats values, geometry, links, conditional formats", async () => {
    const h = (await engine.open({ name: "a.xlsx", bytes: xlsx() })) as SheetHandle;
    expect(h.sheets.map((s) => [s.name, s.visible])).toEqual([["Data", "visible"], ["Hidden", "hidden"]]);
    const s = h.sheet(0);
    const cells = s.window(0, 10, 0, 10);
    const at = (r: number, c: number) => cells.find((x) => x.r === r && x.c === c);
    expect(at(0, 0)?.text).toBe("Name");
    expect(at(1, 0)?.text).toBe("Alpha");
    expect(at(1, 1)?.text).toBe("$1,234.50");
    expect(at(1, 2)?.text).toBe("3/15/2023");
    expect(at(2, 2)?.text).toBe("25.60%");
    expect(at(1, 1)?.numeric).toBe(true);
    expect(at(3, 2)?.text).toBe("TRUE");
    expect(at(4, 0)?.error).toBe("#DIV/0!");
    expect(at(4, 2)?.text).toBe("inline");
    expect(at(1, 1)?.cf?.styleOverride?.fill).toBe("#ffc7ce");
    expect(at(2, 1)?.cf?.styleOverride?.fill).toBeUndefined();
    expect(at(1, 2)?.cf?.scaleFill).toBe("#00ff00");
    expect(at(2, 2)?.cf?.scaleFill).toBe("#ffffff");
    expect(h.styles()[at(0, 0)!.style]?.font.bold).toBe(true);
    const g = s.geometry();
    expect(g.colWidths[0]).toBe(140);
    expect(g.rowHeights[1]).toBe(40);
    expect(g.freeze).toEqual({ rows: 1, cols: 1 });
    expect(g.showGridlines).toBe(false);
    expect(g.merges).toEqual([{ r0: 5, c0: 0, r1: 6, c1: 1 }]);
    expect(s.used).toEqual({ rows: 7, cols: 3 });
    expect(s.hyperlinks().map((l) => [l.r, l.target, l.internal])).toEqual([[2, "https://example.com/x", false], [3, "Hidden!A1", true]]);
    expect(s.cellInfo(3, 1).formula).toBe("SUM(B2:B3)");
    expect(s.find("beta")).toEqual([{ r: 2, c: 0, text: "Beta" }]);
  });

  it("reads CSV", async () => {
    const h = (await engine.open({ name: "d.csv", bytes: new TextEncoder().encode('a,b\n1,"x,y"\n') })) as SheetHandle;
    const c = h.sheet(0).window(0, 5, 0, 5);
    expect(c.map((x) => x.text)).toEqual(["a", "b", "1", "x,y"]);
    expect(c[2]?.numeric).toBe(true);
  });
});

describe("slides", () => {
  it("inherits from master/layout and reports structure", async () => {
    const h = (await engine.open({ name: "a.pptx", bytes: pptx() })) as SlidesHandle;
    expect(h.slideCount).toBe(3);
    expect(h.slideSize).toEqual({ w: 720, h: 540 });
    expect(h.slideInfo(0).title).toBe("Welcome to ViewDocs");
    expect(h.slideInfo(0).transition).toBe("fade");
    expect(h.slideInfo(1).hidden).toBe(true);
    expect(h.clickCount(0)).toBe(2);
    const scene = await h.renderScene(0);
    expect(scene.background).toBe("#f0f0f0");
    const title = scene.items.find((i) => i.type === "text" && i.text.includes("Welcome"));
    expect(title && title.type === "text" && [title.font.size, title.font.bold, title.font.family, title.color]).toEqual([40, true, "Georgia", "#44546a"]);
    const bullet = scene.items.find((i) => i.type === "text" && i.text === "•");
    expect(bullet).toBeDefined();
    expect(scene.items.some((i) => i.type === "rect" && i.fill === "#4472c4")).toBe(true); // master decoration
    expect(scene.items.some((i) => i.type === "path" && i.fill === "#ff8800")).toBe(true);
    expect(scene.items.some((i) => i.type === "image")).toBe(true);
    const links = await h.links(0);
    expect(links.some((l) => l.kind === "url" && l.target === "https://example.org/")).toBe(true);
    const hit = await h.hitTest(0, 100 + 10, 394 + 20);
    expect(hit?.shapeId).toBe(4);
    expect((await h.find("oval"))[0]?.index).toBe(0);
    expect((await h.outline()).map((o) => o.title)).toEqual(["Welcome to ViewDocs", "Hidden slide", "Slide 3"]);
    const t = await h.renderScene(2);
    expect(t.items.filter((i) => i.type === "text").map((i) => (i.type === "text" ? i.text : ""))).toEqual(["H1", "H2", "r1c1", "r1c2"]);
  });
});
