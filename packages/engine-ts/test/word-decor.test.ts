// Page decorations of Word documents: page borders, line numbers, drop caps and watermarks.
import { describe, expect, it } from "vitest";
import type { Bitmap, WordHandle } from "@viewdocs/core";
import { openBytes, pixel } from "./helpers.js";
import { docxBody, zip } from "./fixtures/ooxml.js";

/** True when the pixel is mostly red. */
const isRed = (b: Bitmap, x: number, y: number): boolean => { const [r, g, bl] = pixel(b, x, y); return r > 180 && g < 90 && bl < 90; };
/** A paragraph of plain text. */
const p = (t: string, ppr = ""): string => `<w:p>${ppr ? `<w:pPr>${ppr}</w:pPr>` : ""}<w:r><w:t xml:space="preserve">${t}</w:t></w:r></w:p>`;

describe("word page decorations", () => {
  it("[F-WORD-28] draws page borders from the page edge or around the text", async () => {
    // From the page edge: 24 pt in on every side, 3 pt red
    const edge = (await openBytes("a.docx", docxBody(p("Bordered page"), '<w:pgBorders w:offsetFrom="page"><w:top w:val="single" w:sz="24" w:space="24" w:color="FF0000"/><w:left w:val="single" w:sz="24" w:space="24" w:color="FF0000"/><w:bottom w:val="single" w:sz="24" w:space="24" w:color="FF0000"/><w:right w:val="single" w:sz="24" w:space="24" w:color="FF0000"/></w:pgBorders>'))) as WordHandle;
    const b = await edge.render({ page: 0, scale: 1 });
    expect(isRed(b, 24, 400)).toBe(true);
    expect(isRed(b, 612 - 24, 400)).toBe(true);
    expect(isRed(b, 300, 24)).toBe(true);
    expect(isRed(b, 300, 792 - 24)).toBe(true);
    // Around the text (the schema default): 4 pt outside the left margin
    const text = (await openBytes("a.docx", docxBody(p("Bordered text"), '<w:pgBorders><w:left w:val="single" w:sz="24" w:space="4" w:color="FF0000"/></w:pgBorders>'))) as WordHandle;
    const t = await text.render({ page: 0, scale: 1 });
    expect(isRed(t, 72 - 4, 400)).toBe(true);
    expect(isRed(t, 24, 400)).toBe(false);
  });

  it("[F-WORD-29] numbers lines in the left margin, skipping suppressed paragraphs", async () => {
    // Five one-line paragraphs; the third suppresses numbering; every line is counted (countBy 1)
    const body = ["One", "Two", "Skipped", "Three", "Four"].map((t, i) => p(t, i === 2 ? "<w:suppressLineNumbers/>" : "")).join("");
    const h = (await openBytes("n.docx", docxBody(body, '<w:lnNumType w:countBy="1" w:distance="360"/>'))) as WordHandle;
    const b = await h.render({ page: 0, scale: 2 });
    // Ink in the margin band (between the page edge and the 18 pt gap before the text) beside a line
    const inkBeside = (text: string): boolean => {
      const r = h.textRuns(0).find((x) => x.text === text)!;
      for (let y = r.rect.y * 2; y < (r.rect.y + r.rect.h) * 2; y++) for (let x = 20 * 2; x < (72 - 18) * 2; x++) if (pixel(b, x, y)[0] < 128) return true;
      return false;
    };
    expect(["One", "Two", "Three", "Four"].map(inkBeside)).toEqual([true, true, true, true]);
    expect(inkBeside("Skipped")).toBe(false);
    // countBy 2: only even numbers are shown
    const even = (await openBytes("n.docx", docxBody(body, '<w:lnNumType w:countBy="2"/>'))) as WordHandle;
    const eb = await even.render({ page: 0, scale: 2 });
    const inkAt = (text: string): boolean => {
      const r = even.textRuns(0).find((x) => x.text === text)!;
      for (let y = r.rect.y * 2; y < (r.rect.y + r.rect.h) * 2; y++) for (let x = 20 * 2; x < (72 - 18) * 2; x++) if (pixel(eb, x, y)[0] < 128) return true;
      return false;
    };
    expect(["One", "Two", "Three", "Four"].map(inkAt)).toEqual([false, true, false, true]);
  });

  it("[F-WORD-30] drops a capital letter through three lines and wraps text beside it", async () => {
    // Word stores the cap as its own framed paragraph (here 40 pt), then the paragraph it introduces
    const cap = '<w:p><w:pPr><w:framePr w:dropCap="drop" w:lines="3" w:hSpace="72" w:wrap="around" w:vAnchor="text" w:hAnchor="text"/></w:pPr><w:r><w:rPr><w:sz w:val="80"/><w:color w:val="FF0000"/></w:rPr><w:t>W</w:t></w:r></w:p>';
    const words = Array.from({ length: 120 }, (_, i) => `w${i}`).join(" ");
    const h = (await openBytes("d.docx", docxBody(cap + p(words)))) as WordHandle;
    const runs = h.textRuns(0);
    // No separate paragraph for the letter; the first three lines start after the cap, later lines at the margin
    expect(runs.some((r) => r.text === "W")).toBe(false);
    expect(runs.slice(0, 3).every((r) => r.rect.x > 72 + 25)).toBe(true);
    expect(runs.slice(4).every((r) => Math.abs(r.rect.x - 72) < 0.5)).toBe(true);
    // The red letter is drawn at the start of the paragraph
    const b = await h.render({ page: 0, scale: 2 });
    let red = 0;
    for (let y = 72 * 2; y < 120 * 2; y++) for (let x = 72 * 2; x < 110 * 2; x++) { const [r, g] = pixel(b, x, y); if (r > 180 && g < 90) red++; }
    expect(red).toBeGreaterThan(200);
  });

  it("[F-WORD-30] hangs a margin drop cap left of the text without indenting it", async () => {
    // A two-line margin cap (28 pt)
    const cap = '<w:p><w:pPr><w:framePr w:dropCap="margin" w:lines="2"/></w:pPr><w:r><w:rPr><w:sz w:val="56"/><w:color w:val="FF0000"/></w:rPr><w:t>M</w:t></w:r></w:p>';
    const h = (await openBytes("d.docx", docxBody(cap + p("Margin cap paragraph text")))) as WordHandle;
    // The text keeps the margin; the red letter is drawn in the left margin
    expect(h.textRuns(0)[0]?.rect.x).toBeCloseTo(72, 0);
    const b = await h.render({ page: 0, scale: 2 });
    let red = 0;
    for (let y = 72 * 2; y < 110 * 2; y++) for (let x = 20 * 2; x < 72 * 2; x++) { const [r, g] = pixel(b, x, y); if (r > 180 && g < 90) red++; }
    expect(red).toBeGreaterThan(100);
  });

  it("[F-WORD-31] draws Word's text watermark from the header behind every page", async () => {
    const h = (await openBytes("w.docx", watermarkDoc(true))) as WordHandle;
    expect(h.warnings.find((w) => w.code === "object-not-drawn")).toBeUndefined();
    // Diagonal: grey ink near the page centre and along the rising diagonal, none in the corners of the text area
    const b = await h.render({ page: 0, scale: 1 });
    const grey = (x: number, y: number, r: number): number => { let n = 0; for (let yy = y - r; yy < y + r; yy++) for (let xx = x - r; xx < x + r; xx++) { const [pr, pg, pb] = pixel(b, xx, yy); if (pr < 245 && Math.abs(pr - pg) < 12 && Math.abs(pg - pb) < 12) n++; } return n; };
    expect(grey(306, 396, 40)).toBeGreaterThan(200);
    expect(grey(306 + 120, 396 - 120, 30)).toBeGreaterThan(50);
    expect(grey(100, 120, 20)).toBe(0);
    // Horizontal: ink across the centre line, none far above it
    const flat = await ((await openBytes("w.docx", watermarkDoc(false))) as WordHandle).render({ page: 0, scale: 1 });
    let mid = 0, above = 0;
    for (let x = 120; x < 490; x += 2) { if (pixel(flat, x, 396)[0] < 245) mid++; if (pixel(flat, x, 300)[0] < 245) above++; }
    expect(mid).toBeGreaterThan(20);
    expect(above).toBe(0);
  });
});

/** A document whose default header holds Word's "DRAFT" watermark (diagonal or horizontal). */
function watermarkDoc(diagonal: boolean): Uint8Array {
  const X = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
  const NS = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:v="urn:schemas-microsoft-com:vml"';
  const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
  // Word's shape: absolute, centred on the margins, 412 × 165 pt, rotated 315° when diagonal, half transparent silver
  const style = `position:absolute;margin-left:0;margin-top:0;width:412pt;height:165pt;${diagonal ? "rotation:315;" : ""}z-index:-251657216;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin`;
  const header = `${X}<w:hdr ${NS}><w:p><w:r><w:pict><v:shape id="PowerPlusWaterMarkObject1" style="${style}" fillcolor="silver" stroked="f"><v:fill opacity=".5"/><v:textpath style="font-family:&quot;Calibri&quot;;font-size:1pt" string="DRAFT"/></v:shape></w:pict></w:r></w:p></w:hdr>`;
  // The document's section points its default header at the part holding the watermark shape
  return zip({
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>`,
    "_rels/.rels": `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/officeDocument" Target="word/document.xml"/></Relationships>`,
    "word/document.xml": `${X}<w:document ${NS}><w:body><w:p><w:r><w:t>Body text</w:t></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rId7"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720"/></w:sectPr></w:body></w:document>`,
    "word/_rels/document.xml.rels": `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId7" Type="${REL}/header" Target="header1.xml"/></Relationships>`,
    "word/header1.xml": header,
  });
}
