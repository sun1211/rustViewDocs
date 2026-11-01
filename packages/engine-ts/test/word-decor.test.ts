// Page decorations of Word documents: page borders, line numbers, drop caps and watermarks.
import { describe, expect, it } from "vitest";
import type { Bitmap, WordHandle } from "@viewdocs/core";
import { openBytes, pixel } from "./helpers.js";
import { docxBody } from "./fixtures/ooxml.js";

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
});
