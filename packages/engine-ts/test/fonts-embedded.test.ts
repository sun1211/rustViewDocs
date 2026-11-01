// Fonts embedded in documents: obfuscated .odttf in docx, .fntdata (EOT or sfnt) in pptx, scoped per document.
import { describe, expect, it } from "vitest";
import type { SlidesHandle, WordHandle } from "@viewdocs/core";
import { engine, LIMITS, PACK } from "./helpers.js";
import { zip } from "./fixtures/ooxml.js";
import { pptxOf } from "./fixtures/slides.js";
import { deobfuscateFont, embeddedSfnt, fontKey } from "../src/fonts/embedded.js";

const X = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
const NS = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"';
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const rels = (items: [string, string, string][]): string => `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${items.map(([id, t, target]) => `<Relationship Id="${id}" Type="${REL}/${t}" Target="${target}"/>`).join("")}</Relationships>`;
/** The bundled Carlito Regular, re-used as the "embedded" face under another family name. */
const CARLITO = PACK.find((f) => f.family === "Carlito" && f.style === "regular")!.bytes;
const GUID = "{0F1E2D3C-4B5A-6978-8796-A5B4C3D2E1F0}";

/** A docx whose font table embeds Carlito as "Fancy Embedded" (obfuscated with GUID) and uses it in a paragraph. */
function docxWithFont(): Uint8Array {
  // Obfuscation is its own inverse: XOR the first 32 bytes with the reversed GUID bytes
  const odttf = deobfuscateFont(CARLITO, fontKey(GUID)!);
  // A paragraph in the embedded family, the font table entry with its key, and the obfuscated part
  return zip({
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>`,
    "_rels/.rels": rels([["rId1", "officeDocument", "word/document.xml"]]),
    "word/document.xml": `${X}<w:document ${NS}><w:body><w:p><w:r><w:rPr><w:rFonts w:ascii="Fancy Embedded" w:hAnsi="Fancy Embedded"/></w:rPr><w:t>Embedded face</w:t></w:r></w:p></w:body></w:document>`,
    "word/_rels/document.xml.rels": rels([["rId3", "fontTable", "fontTable.xml"]]),
    "word/fontTable.xml": `${X}<w:fonts ${NS}><w:font w:name="Fancy Embedded"><w:embedRegular r:id="rId1" w:fontKey="${GUID}"/></w:font></w:fonts>`,
    "word/_rels/fontTable.xml.rels": rels([["rId1", "font", "fonts/font1.odttf"]]),
    "word/fonts/font1.odttf": odttf,
  });
}

/** Wraps a font in a minimal uncompressed Embedded OpenType header (version 2.1). */
function eot(font: Uint8Array): Uint8Array {
  // Header: total size, font size, version 2.1, magic 0x504C at offset 34; the font follows the 82-byte header
  const head = new Uint8Array(82), dv = new DataView(head.buffer);
  dv.setUint32(0, 82 + font.length, true); dv.setUint32(4, font.length, true); dv.setUint32(8, 0x00020001, true); dv.setUint16(34, 0x504c, true);
  const out = new Uint8Array(82 + font.length);
  out.set(head); out.set(font, 82);
  return out;
}

describe("embedded fonts", () => {
  it("[F-WORD-25] de-obfuscates the GUID key byte order like Word", () => {
    // The key is the GUID's bytes in reverse order of the hex digits
    expect(Array.from(fontKey(GUID)!.subarray(0, 4))).toEqual([0xf0, 0xe1, 0xd2, 0xc3]);
    expect(fontKey("{not-a-guid}")).toBeUndefined();
  });

  it("[F-WORD-25] uses a docx's embedded font for that document only", async () => {
    const e = await engine();
    const h = (await e.open({ name: "f.docx", bytes: docxWithFont(), limits: LIMITS })) as WordHandle;
    // The family is not reported missing, and the text is measured with the embedded (Carlito) metrics
    expect(h.missingFonts).not.toContain("Fancy Embedded");
    const run = h.textRuns(0).find((r) => r.text === "Embedded face")!;
    expect(run.rect.w).toBeGreaterThan(40);
    // Another document on the same engine does not see it
    const other = (await e.open({ name: "g.docx", bytes: docxWithFont().slice(), limits: LIMITS })) as WordHandle;
    expect(other.missingFonts).not.toContain("Fancy Embedded");
    const plain = (await e.open({ name: "p.docx", bytes: zip({
      "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>`,
      "_rels/.rels": rels([["rId1", "officeDocument", "word/document.xml"]]),
      "word/document.xml": `${X}<w:document ${NS}><w:body><w:p><w:r><w:rPr><w:rFonts w:ascii="Fancy Embedded"/></w:rPr><w:t>x</w:t></w:r></w:p></w:body></w:document>`,
    }), limits: LIMITS })) as WordHandle;
    expect(plain.missingFonts).toContain("Fancy Embedded");
  });

  it("[F-SLIDES-15] loads .fntdata faces (EOT or plain) and reports undecodable ones", async () => {
    const tree = `<p:sp><p:nvSpPr><p:cNvPr id="2" name="T"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="6000000" cy="1000000"/></a:xfrm></p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:rPr><a:latin typeface="Deck Embedded"/></a:rPr><a:t>Deck text</a:t></a:r></a:p></p:txBody></p:sp>`;
    const bytes = pptxOf([{ tree }]);
    // Add the font list and parts to the presentation (pptxOf builds the rest)
    const { unzipSync, zipSync, strToU8, strFromU8 } = await import("fflate");
    const files = unzipSync(bytes);
    const pres = strFromU8(files["ppt/presentation.xml"]!).replace("</p:presentation>", `<p:embeddedFontLst><p:embeddedFont><p:font typeface="Deck Embedded"/><p:regular r:id="rId90"/><p:bold r:id="rId91"/></p:embeddedFont></p:embeddedFontLst></p:presentation>`);
    files["ppt/presentation.xml"] = strToU8(pres);
    files["ppt/_rels/presentation.xml.rels"] = strToU8(strFromU8(files["ppt/_rels/presentation.xml.rels"]!).replace("</Relationships>", `<Relationship Id="rId90" Type="${REL}/font" Target="fonts/font1.fntdata"/><Relationship Id="rId91" Type="${REL}/font" Target="fonts/font2.fntdata"/></Relationships>`));
    files["ppt/fonts/font1.fntdata"] = eot(CARLITO);
    // A "compressed" EOT whose payload is not a font: skipped with a warning
    files["ppt/fonts/font2.fntdata"] = eot(new Uint8Array(64).fill(7));
    const h = (await (await engine()).open({ name: "d.pptx", bytes: zipSync(files), limits: LIMITS })) as SlidesHandle;
    await h.render({ slide: 0, scale: 0.25 });
    expect(h.missingFonts).not.toContain("Deck Embedded");
    expect(h.warnings.find((w) => w.code === "font-not-loaded")?.count).toBe(1);
    expect(embeddedSfnt(new Uint8Array(10))).toBeUndefined();
  });
});
