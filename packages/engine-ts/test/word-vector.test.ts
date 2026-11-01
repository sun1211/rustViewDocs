// Charts and SmartArt inside Word documents (WordCraft layout of w:drawing graphic frames; shared chart renderer).
import { describe, expect, it } from "vitest";
import type { Bitmap, WordHandle } from "@viewdocs/core";
import { scalePath, translatePath } from "../src/scene/offset.js";
import { openBytes, pixel } from "./helpers.js";
import { zip } from "./fixtures/ooxml.js";

const X = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
const EMU = 12700;
const NS = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"';
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const rels = (items: [string, string, string][]): string =>
  `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${items.map(([id, t, target]) => `<Relationship Id="${id}" Type="${t.includes(":") ? t : `${REL}/${t}`}" Target="${target}"/>`).join("")}</Relationships>`;

/** A pie chart part with three slices. */
const PIE = `${X}<c:chartSpace xmlns:c="c" xmlns:a="a"><c:chart><c:plotArea><c:pieChart><c:ser><c:val><c:numRef><c:numCache><c:ptCount val="3"/><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>2</c:v></c:pt><c:pt idx="2"><c:v>3</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:pieChart></c:plotArea></c:chart></c:chartSpace>`;

/** A document with an inline 300 × 200 pt chart and a SmartArt anchored on the page at (300, 520) pt. */
function vectorDoc(): Uint8Array {
  // An inline pie chart in the first paragraph
  const inline = `<w:p><w:r><w:drawing><wp:inline><wp:extent cx="${300 * EMU}" cy="${200 * EMU}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rId5"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>`;
  // A SmartArt anchored on the page; its saved drawing is one green box with text
  const anchored = `<w:p><w:r><w:drawing><wp:anchor behindDoc="0"><wp:positionH relativeFrom="page"><wp:posOffset>${300 * EMU}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>${520 * EMU}</wp:posOffset></wp:positionV><wp:extent cx="${200 * EMU}" cy="${100 * EMU}"/><wp:wrapNone/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:relIds xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" r:dm="rId6" r:lo="rId7" r:qs="rId8" r:cs="rId9"/></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r><w:r><w:t>After the diagram</w:t></w:r></w:p>`;
  const drawing = `<dsp:drawing xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" ${NS}><dsp:spTree><dsp:sp><dsp:nvSpPr><dsp:cNvPr id="0" name=""/><dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="${200 * EMU}" cy="${100 * EMU}"/></a:xfrm><a:prstGeom prst="rect"/><a:solidFill><a:srgbClr val="00AA00"/></a:solidFill></dsp:spPr><dsp:txBody><a:bodyPr anchor="ctr"/><a:p><a:pPr algn="ctr"/><a:r><a:rPr sz="1200"/><a:t>Plan</a:t></a:r></a:p></dsp:txBody></dsp:sp></dsp:spTree></dsp:drawing>`;
  // Package: document, chart part, diagram data and drawing (the drawing relationship uses Microsoft's type)
  return zip({
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>`,
    "_rels/.rels": rels([["rId1", "officeDocument", "word/document.xml"]]),
    "word/document.xml": `${X}<w:document ${NS}><w:body>${inline}${anchored}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>`,
    "word/_rels/document.xml.rels": rels([["rId5", "chart", "charts/chart1.xml"], ["rId6", "diagramData", "diagrams/data1.xml"], ["rId10", "http://schemas.microsoft.com/office/2007/relationships/diagramDrawing", "diagrams/drawing1.xml"]]),
    "word/charts/chart1.xml": PIE,
    "word/diagrams/data1.xml": `<dgm:dataModel xmlns:dgm="d"><dgm:ptLst/></dgm:dataModel>`,
    "word/diagrams/drawing1.xml": drawing,
  });
}

/** A chart anchored at the left margin (150 × 150 pt) with the given wrap element, then a long paragraph. */
function wrapDoc(wrap: string): Uint8Array {
  // One long paragraph of numbered words after the anchored chart
  const words = Array.from({ length: 160 }, (_, i) => `word${i}`).join(" ");
  const anchored = `<w:p><w:r><w:drawing><wp:anchor behindDoc="0" distL="0" distR="${9 * EMU}" distT="0" distB="0"><wp:positionH relativeFrom="margin"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="${150 * EMU}" cy="${150 * EMU}"/>${wrap}<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rId5"/></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r><w:r><w:t xml:space="preserve">${words}</w:t></w:r></w:p>`;
  // Package: the document and the chart part it references
  return zip({
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>`,
    "_rels/.rels": rels([["rId1", "officeDocument", "word/document.xml"]]),
    "word/document.xml": `${X}<w:document ${NS}><w:body>${anchored}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>`,
    "word/_rels/document.xml.rels": rels([["rId5", "chart", "charts/chart1.xml"]]),
    "word/charts/chart1.xml": PIE,
  });
}

/** Pixels in a box that are not white. */
function coloured(b: Bitmap, x0: number, y0: number, x1: number, y1: number): number {
  let n = 0;
  for (let y = y0; y < y1; y += 2) for (let x = x0; x < x1; x += 2) { const [r, g, bl] = pixel(b, x, y); if (r < 230 || g < 230 || bl < 230) n++; }
  return n;
}

describe("word vector objects", () => {
  it("[F-WORD-27] draws an inline chart where the picture would go", async () => {
    const h = (await openBytes("v.docx", vectorDoc())) as WordHandle;
    const b = await h.render({ page: 0, scale: 1 });
    // The pie fills the middle of the 300 × 200 pt frame that starts at the top-left margin (72, 72)
    expect(coloured(b, 72 + 110, 72 + 60, 72 + 190, 72 + 140)).toBeGreaterThan(1000);
    expect(h.warnings.find((w) => w.code === "image-skipped")).toBeUndefined();
  });

  it("[F-WORD-27] draws SmartArt from its saved drawing at the anchor position", async () => {
    const h = (await openBytes("v.docx", vectorDoc())) as WordHandle;
    const b = await h.render({ page: 0, scale: 1 });
    // Green box at the page position, with its text in the text layer
    const [r, g, bl] = pixel(b, 310, 530);
    expect(g > 150 && r < 60 && bl < 60).toBe(true);
    expect(h.textRuns(0).map((t) => t.text)).toEqual(expect.arrayContaining(["Plan", "After the diagram"]));
  });

  it("[F-WORD-14] wraps text around a square-wrapped floating object", async () => {
    const h = (await openBytes("w.docx", wrapDoc("<wp:wrapSquare wrapText=\"bothSides\"/>"))) as WordHandle;
    const runs = h.textRuns(0).filter((r) => r.text.startsWith("word"));
    // Lines beside the 150 pt box start after it and its 9 pt distance; lines below it start at the margin
    const beside = runs.filter((r) => r.rect.y + r.rect.h <= 72 + 150);
    const below = runs.filter((r) => r.rect.y >= 72 + 150);
    expect(beside.length).toBeGreaterThan(3);
    expect(beside.every((r) => r.rect.x >= 72 + 150 + 9 - 0.5)).toBe(true);
    expect(below.length).toBeGreaterThan(3);
    expect(below.every((r) => Math.abs(r.rect.x - 72) < 0.5)).toBe(true);
    // The chart itself is drawn in the box
    const b = await h.render({ page: 0, scale: 1 });
    expect(coloured(b, 72 + 40, 72 + 40, 72 + 110, 72 + 110)).toBeGreaterThan(300);
  });

  it("[F-WORD-14] leaves text alone for objects that do not wrap", async () => {
    const h = (await openBytes("w.docx", wrapDoc("<wp:wrapNone/>"))) as WordHandle;
    // Without wrapping the first line starts at the margin, under the object
    expect(h.textRuns(0)[0]?.rect.x).toBeCloseTo(72, 0);
  });

  it("[F-WORD-27] moves and scales path data without touching arc flags", () => {
    // Arc radii and flags stay; end points move
    expect(translatePath("M0 0 A10 10 0 1 1 20 0 Z", 5, 7)).toBe("M 5 7 A 10 10 0 1 1 25 7 Z");
    // Relative commands do not move
    expect(translatePath("m1 1 l2 2", 5, 5)).toBe("m 1 1 l 2 2");
    // Scaling doubles coordinates and radii but keeps the flags
    expect(scalePath("M2 2 A10 10 0 0 1 20 0", 2)).toBe("M 4 4 A 20 20 0 0 1 40 0");
  });
});
