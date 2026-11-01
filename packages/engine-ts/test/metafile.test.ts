// EMF and WMF pictures (WordCraft metafile): records → paths, bitmaps and text, drawn in documents and slides.
import { describe, expect, it } from "vitest";
import type { Bitmap, SlidesHandle, WordHandle } from "@viewdocs/core";
import { parseMetafile } from "../src/image/metafile.js";
import { openBytes, pixel } from "./helpers.js";
import { zip } from "./fixtures/ooxml.js";
import { pptxOf } from "./fixtures/slides.js";
import { sampleEmf, sampleWmf } from "./fixtures/metafile.js";

const X = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/** Dominant channel of a pixel. */
const tone = (b: Bitmap, x: number, y: number): string => { const [r, g, bl] = pixel(b, x, y); return r > 200 && g < 80 && bl < 80 ? "red" : g > 150 && r < 80 && bl < 80 ? "green" : bl > 200 && r < 80 && g < 80 ? "blue" : r > 230 && g > 230 && bl > 230 ? "white" : "other"; };

/** A docx showing a picture part inline at 200 × 200 pt. */
function docWith(name: string, bytes: Uint8Array): Uint8Array {
  // One inline 200 × 200 pt picture whose image relationship points at the metafile part
  const NS = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"';
  const pic = `<w:p><w:r><w:drawing><wp:inline><wp:extent cx="${200 * 12700}" cy="${200 * 12700}"/><a:graphic><a:graphicData><pic:pic xmlns:pic="p"><pic:blipFill><a:blip r:embed="rId5"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>`;
  // Package with the document, its relationships and the picture part
  return zip({
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>`,
    "_rels/.rels": `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/officeDocument" Target="word/document.xml"/></Relationships>`,
    "word/document.xml": `${X}<w:document ${NS}><w:body>${pic}</w:body></w:document>`,
    "word/_rels/document.xml.rels": `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId5" Type="${REL}/image" Target="media/${name}"/></Relationships>`,
    [`word/media/${name}`]: bytes,
  });
}

describe("metafiles", () => {
  it("[F-WORD-32] parses EMF records into paths, a bitmap and text inside the frame", () => {
    // EMF frame size, item kinds in record order, and the text run
    const pic = parseMetafile(sampleEmf())!;
    // 100 mm frame = 283.46 pt
    expect(pic.width).toBeCloseTo(283.46, 1);
    expect(pic.items.map((i) => i.kind)).toEqual(["path", "path", "bitmap", "text"]);
    const text = pic.items.find((i) => i.kind === "text");
    expect(text && text.kind === "text" && text.text).toBe("Hi");
    // Not a metafile, or truncated: no picture, no exception
    expect(parseMetafile(new Uint8Array(40))).toBeUndefined();
    expect(parseMetafile(sampleEmf().subarray(0, 90))).toBeUndefined();
  });

  it("[F-WORD-32] draws an EMF picture in a document", async () => {
    const h = (await openBytes("e.docx", docWith("image1.emf", sampleEmf()))) as WordHandle;
    const b = await h.render({ page: 0, scale: 1 });
    // The picture fills 200 × 200 pt from the margin: red top-left quarter, blue/green bitmap bottom-right
    expect(tone(b, 72 + 50, 72 + 50)).toBe("red");
    expect(tone(b, 72 + 120, 72 + 150)).toBe("blue");
    expect(tone(b, 72 + 175, 72 + 150)).toBe("green");
    expect(h.warnings.find((w) => w.code === "image-skipped")).toBeUndefined();
  });

  it("[F-WORD-32] draws a placeable WMF picture in a document", async () => {
    const h = (await openBytes("w.docx", docWith("image1.wmf", sampleWmf()))) as WordHandle;
    // Placeable WMF: 72 × 72 pt stretched to 200 × 200 pt, green top-left quarter
    const b = await h.render({ page: 0, scale: 1 });
    expect(tone(b, 72 + 50, 72 + 50)).toBe("green");
    expect(tone(b, 72 + 150, 72 + 150)).toBe("white");
  });

  it("[F-SLIDES-18] draws EMF pictures on slides", async () => {
    // A picture at (100, 100) pt, 200 pt square, whose blip is the EMF
    const pic = `<p:pic><p:nvPicPr><p:cNvPr id="3" name="Logo"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId5"/></p:blipFill><p:spPr><a:xfrm><a:off x="${100 * 12700}" y="${100 * 12700}"/><a:ext cx="${200 * 12700}" cy="${200 * 12700}"/></a:xfrm></p:spPr></p:pic>`;
    const h = (await openBytes("s.pptx", pptxOf([{ tree: pic, rels: [["rId5", "image", "../media/logo.emf"]], parts: { "ppt/media/logo.emf": sampleEmf() } }]))) as SlidesHandle;
    const b = await h.render({ slide: 0, scale: 1 });
    expect(tone(b, 150, 150)).toBe("red");
    expect(tone(b, 100 + 175, 100 + 150)).toBe("green");
  });
});
