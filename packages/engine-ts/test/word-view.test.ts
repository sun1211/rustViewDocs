// Word view features: table styles and borders, VML drawings, character formatting, symbol characters and glyph
// fallback, nested and hyperlink fields, odd/even headers, page numbering, page colour, list labels, border groups.
import { describe, expect, it } from "vitest";
import { zlibSync } from "fflate";
import type { Bitmap, WordHandle } from "@viewdocs/core";
import { FontDb } from "../src/fonts/font-db.js";
import { parseTrueType } from "../src/fonts/truetype.js";
import { PACK, openBytes, pixel } from "./helpers.js";
import { zip } from "./fixtures/ooxml.js";

const X = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
const EMU = 12700;
const NS = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:w10="urn:schemas-microsoft-com:office:word"';
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const rels = (items: [string, string, string, boolean?][]): string =>
  `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${items.map(([id, t, target, ext]) => `<Relationship Id="${id}" Type="${REL}/${t}" Target="${target}"${ext ? ' TargetMode="External"' : ""}/>`).join("")}</Relationships>`;

/** A solid-colour 4 × 4 PNG. */
function png([r, g, b]: [number, number, number]): Uint8Array {
  // CRC-32 for the chunk trailers
  const table = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
  const crc = (buf: Uint8Array): number => { let c = 0xffffffff; for (const x of buf) c = table[(c ^ x) & 255]! ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
  const chunk = (type: string, data: Uint8Array): Uint8Array => {
    // Length, type, data, CRC of type + data
    const out = new Uint8Array(12 + data.length), dv = new DataView(out.buffer);
    dv.setUint32(0, data.length); out.set(new TextEncoder().encode(type), 4); out.set(data, 8);
    dv.setUint32(8 + data.length, crc(out.subarray(4, 8 + data.length)));
    return out;
  };
  // 4 × 4 RGB, every row with filter byte 0
  const ihdr = new Uint8Array([0, 0, 0, 4, 0, 0, 0, 4, 8, 2, 0, 0, 0]);
  const raw = new Uint8Array(4 * 13);
  for (let y = 0; y < 4; y++) for (let x = 0; x < 4; x++) raw.set([r, g, b], y * 13 + 1 + x * 3);
  return Uint8Array.from([137, 80, 78, 71, 13, 10, 26, 10, ...chunk("IHDR", ihdr), ...chunk("IDAT", zlibSync(raw)), ...chunk("IEND", new Uint8Array(0))]);
}

/** Parts and relationships of a test package. */
interface Pack { body: string; sect?: string; parts?: Record<string, string | Uint8Array>; rels?: [string, string, string, boolean?][] }

/** A .docx: US Letter, 1" margins, the body, optional section extras, parts and document relationships. */
function pack(p: Pack): Uint8Array {
  // Content types cover the PNGs; extra parts may replace the defaults
  // (the section extras go first in sectPr, where header and footer references belong)
  return zip({
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/></Types>`,
    "_rels/.rels": rels([["rId1", "officeDocument", "word/document.xml"]]),
    "word/document.xml": `${X}<w:document ${NS}><w:body>${p.body}<w:sectPr>${p.sect ?? ""}<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720"/></w:sectPr></w:body></w:document>`,
    "word/_rels/document.xml.rels": rels(p.rels ?? []),
    ...(p.parts ?? {}),
  });
}

/** Opens a package; renders its first page at 1 pt per pixel. */
async function open(p: Pack): Promise<{ h: WordHandle; b: Bitmap }> {
  const h = (await openBytes("v.docx", pack(p))) as WordHandle;
  return { h, b: await h.render({ page: 0, scale: 1 }) };
}

/** A paragraph of text with optional paragraph and run properties. */
const para = (t: string, ppr = "", rpr = ""): string => `<w:p>${ppr ? `<w:pPr>${ppr}</w:pPr>` : ""}<w:r>${rpr ? `<w:rPr>${rpr}</w:rPr>` : ""}<w:t xml:space="preserve">${t}</w:t></w:r></w:p>`;
/** A text run of the first page. */
const runOf = (h: WordHandle, text: string, page = 0): { x: number; y: number; w: number; h: number } => h.textRuns(page).find((r) => r.text === text)!.rect;
/** True when a pixel is near the colour. */
const near = (px: [number, number, number, number], [r, g, b]: [number, number, number], tol = 40): boolean => Math.abs(px[0] - r) < tol && Math.abs(px[1] - g) < tol && Math.abs(px[2] - b) < tol;

describe("word tables", () => {
  /** A 2 × 2 table, 2 × 216 pt wide, with the given table properties, cell properties of cell (0,0) and row properties. */
  const table = (tblPr: string, tcPr00 = "", trPr = "", texts = ["a", "b", "c", "d"]): string => {
    const cell = (t: string, pr = ""): string => `<w:tc><w:tcPr><w:tcW w:w="4320" w:type="dxa"/>${pr}</w:tcPr>${para(t)}</w:tc>`;
    return `<w:tbl><w:tblPr>${tblPr}</w:tblPr><w:tblGrid><w:gridCol w:w="4320"/><w:gridCol w:w="4320"/></w:tblGrid><w:tr>${trPr ? `<w:trPr>${trPr}</w:trPr>` : ""}${cell(texts[0]!, tcPr00)}${cell(texts[1]!)}</w:tr><w:tr>${cell(texts[2]!)}${cell(texts[3]!)}</w:tr></w:tbl>`;
  };

  it("[F-WORD-35] draws each border edge with its own colour and width, and none where it is nil", async () => {
    // Red 3 pt outer top, blue 3 pt inside vertical, no inside horizontal, no left
    const borders = '<w:tblBorders><w:top w:val="single" w:sz="24" w:color="FF0000"/><w:left w:val="nil"/><w:insideV w:val="single" w:sz="24" w:color="0000FF"/><w:insideH w:val="nil"/></w:tblBorders>';
    const { h, b } = await open({ body: table(borders) });
    const a = runOf(h, "a"), c = runOf(h, "c");
    // Top edge is red across the table; the column divider (72 + 216) is blue; nothing between the rows or at the left
    expect(near(pixel(b, 150, Math.round(a.y - 1)), [255, 0, 0], 80)).toBe(true);
    expect(near(pixel(b, 288, Math.round(c.y + 2)), [0, 0, 255], 80)).toBe(true);
    expect(pixel(b, 150, Math.round((a.y + a.h + c.y) / 2))).toEqual([255, 255, 255, 255]);
    expect(pixel(b, 72, Math.round(c.y + 4))).toEqual([255, 255, 255, 255]);
  });

  it("[F-WORD-35] applies a table style: header row shading and text colour, banded rows", async () => {
    // A style with a blue header row (white text) and light first bands; the table uses header row + banding
    const styles = `${X}<w:styles ${NS}><w:style w:type="table" w:styleId="Fancy"><w:name w:val="Fancy"/><w:tblStylePr w:type="firstRow"><w:rPr><w:color w:val="FFFFFF"/></w:rPr><w:tcPr><w:shd w:val="clear" w:fill="1F4E79"/></w:tcPr></w:tblStylePr><w:tblStylePr w:type="band1Horz"><w:tcPr><w:shd w:val="clear" w:fill="DDEBF7"/></w:tcPr></w:tblStylePr></w:style></w:styles>`;
    const rows = [0, 1, 2].map((i) => `<w:tr><w:tc><w:tcPr><w:tcW w:w="8640" w:type="dxa"/></w:tcPr>${para(`row${i}`)}</w:tc></w:tr>`).join("");
    const tbl = `<w:tbl><w:tblPr><w:tblStyle w:val="Fancy"/><w:tblLook w:firstRow="1" w:lastRow="0" w:firstColumn="0" w:lastColumn="0" w:noHBand="0" w:noVBand="1"/></w:tblPr><w:tblGrid><w:gridCol w:w="8640"/></w:tblGrid>${rows}</w:tbl>`;
    const { h, b } = await open({ body: tbl, parts: { "word/styles.xml": styles } });
    // Header: dark blue fill to the right of its text; row 1 (first band): light blue; row 2 (second band): white
    const at = (t: string): [number, number, number, number] => { const r = runOf(h, t); return pixel(b, 400, Math.round(r.y + r.h / 2)); };
    expect(near(at("row0"), [0x1f, 0x4e, 0x79])).toBe(true);
    expect(near(at("row1"), [0xdd, 0xeb, 0xf7], 12)).toBe(true);
    expect(at("row2")).toEqual([255, 255, 255, 255]);
    // White header text on the dark fill: some pixels of the header text are near-white inside the dark run box
    const r0 = runOf(h, "row0");
    let light = 0;
    for (let x = Math.round(r0.x); x < r0.x + r0.w; x++) for (let y = Math.round(r0.y); y < r0.y + r0.h; y++) if (pixel(b, x, y)[0] > 200) light++;
    expect(light).toBeGreaterThan(5);
  });

  it("[F-WORD-35] honours cell margins, vertical alignment, exact row heights and table alignment", async () => {
    // 36 pt left cell margin; first row exactly 100 pt with its first cell aligned to the bottom; table centred, 2 × 108 pt
    const tbl = `<w:tbl><w:tblPr><w:jc w:val="center"/><w:tblCellMar><w:left w:w="720" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid><w:gridCol w:w="2160"/><w:gridCol w:w="2160"/></w:tblGrid><w:tr><w:trPr><w:trHeight w:val="2000" w:hRule="exact"/></w:trPr><w:tc><w:tcPr><w:vAlign w:val="bottom"/></w:tcPr>${para("low")}</w:tc><w:tc>${para("high")}</w:tc></w:tr><w:tr><w:tc>${para("next")}</w:tc><w:tc>${para("x")}</w:tc></w:tr></w:tbl>`;
    const { h } = await open({ body: tbl });
    // Centred: (468 - 216) / 2 = 126 pt in from the left margin, then the 36 pt cell margin
    expect(runOf(h, "high").x).toBeCloseTo(72 + 126 + 108 + 36, 0);
    // Bottom-aligned text ends near the bottom of the 100 pt row; the next row starts right after it
    const low = runOf(h, "low"), high = runOf(h, "high");
    expect(low.y - high.y).toBeGreaterThan(70);
    expect(runOf(h, "next").y - high.y).toBeCloseTo(100, 0);
  });
});

describe("word VML drawings", () => {
  /** A w:pict paragraph around VML markup. */
  const pict = (vml: string): string => `<w:p><w:r><w:pict>${vml}</w:pict></w:r></w:p>`;
  const media = { "word/media/blue.png": png([0, 0, 255]) };
  const imgRel: [string, string, string][] = [["rId40", "image", "media/blue.png"]];

  it("[F-WORD-36] draws an inline VML picture and an OLE object's preview", async () => {
    // A 100 × 50 pt picture inline, then an embedded object shown by its VML preview picture
    const pic = pict('<v:shape style="width:100pt;height:50pt"><v:imagedata r:id="rId40"/></v:shape>');
    const obj = '<w:p><w:r><w:object><v:shape style="width:60pt;height:60pt"><v:imagedata r:id="rId40"/></v:shape><o:OLEObject Type="Embed" ProgID="Equation.3"/></w:object></w:r></w:p>';
    const { h, b } = await open({ body: pic + obj, parts: media, rels: imgRel });
    expect(near(pixel(b, 72 + 50, 72 + 25), [0, 0, 255])).toBe(true);
    // The object's picture sits in the next paragraph, below the first picture
    let blueBelow = false;
    for (let y = 72 + 60; y < 72 + 150; y++) if (near(pixel(b, 72 + 30, y), [0, 0, 255])) blueBelow = true;
    expect(blueBelow).toBe(true);
    expect(h.warnings.find((w) => w.code === "object-not-drawn")).toBeUndefined();
  });

  it("[F-WORD-36] places an absolutely positioned VML text box with its fill and text", async () => {
    // A yellow text box at (300, 400) on the page, 150 × 60 pt
    const box = '<v:shape type="#_x0000_t202" style="position:absolute;margin-left:300pt;margin-top:400pt;width:150pt;height:60pt;mso-position-horizontal-relative:page;mso-position-vertical-relative:page" fillcolor="#ffff00" stroked="f"><v:textbox><w:txbxContent>' + para("In the box") + "</w:txbxContent></v:textbox></v:shape>";
    const { h, b } = await open({ body: pict(box) });
    const r = runOf(h, "In the box");
    expect(r.x).toBeCloseTo(300 + 7.2, 0);
    expect(r.y).toBeGreaterThanOrEqual(400);
    expect(near(pixel(b, 440, 450), [255, 255, 0])).toBe(true);
  });

  it("[F-WORD-36] maps a VML group's coordinate space onto its box", async () => {
    // A 200 × 100 pt group with coordsize 2000 × 1000: a red rectangle at (1000, 500) 1000 × 500 fills the lower-right quarter
    const grp = '<v:group style="position:absolute;margin-left:100pt;margin-top:300pt;width:200pt;height:100pt;mso-position-horizontal-relative:page;mso-position-vertical-relative:page" coordsize="2000,1000"><v:rect style="left:1000;top:500;width:1000;height:500" fillcolor="red" stroked="f"/><v:oval style="left:0;top:0;width:1000;height:500" fillcolor="#00ff00" stroked="f"/></v:group>';
    const { b } = await open({ body: pict(grp) });
    expect(near(pixel(b, 100 + 150, 300 + 75), [255, 0, 0])).toBe(true);
    expect(near(pixel(b, 100 + 50, 300 + 25), [0, 255, 0])).toBe(true);
    expect(pixel(b, 100 + 150, 300 + 25)).toEqual([255, 255, 255, 255]);
  });

  it("[F-WORD-36] draws a horizontal rule across the text width and a line between two points", async () => {
    // A full-width grey rule, then a red line from (100, 500) to (300, 500) on the page
    const hr = pict('<v:rect style="width:0;height:3pt" o:hr="t" o:hrstd="t" o:hralign="center" fillcolor="#a0a0a0" stroked="f"/>');
    const line = pict('<v:line style="position:absolute;mso-position-horizontal-relative:page;mso-position-vertical-relative:page" from="100pt,500pt" to="300pt,500pt" strokecolor="red" strokeweight="3pt"/>');
    const { b } = await open({ body: hr + line });
    // The rule spans the text width (72 … 540); find its row near the top
    let ruleY = -1;
    for (let y = 72; y < 100 && ruleY < 0; y++) if (near(pixel(b, 80, y), [0xa0, 0xa0, 0xa0], 20)) ruleY = y;
    expect(ruleY).toBeGreaterThan(0);
    expect(near(pixel(b, 530, ruleY), [0xa0, 0xa0, 0xa0], 20)).toBe(true);
    expect(near(pixel(b, 200, 500), [255, 0, 0], 80)).toBe(true);
  });

  it("[F-WORD-36] draws a washed-out picture watermark from the header on every page", async () => {
    // Word's picture watermark: a VML picture behind the text, centred on the margins, with washout
    const wm = '<w:p><w:r><w:pict><v:shape id="PowerPlusWaterMarkObject1" style="position:absolute;margin-left:0;margin-top:0;width:200pt;height:200pt;z-index:-251657216;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin"><v:imagedata r:id="rId41" gain="19661f" blacklevel="22938f"/></v:shape></w:pict></w:r></w:p>';
    const header = `${X}<w:hdr ${NS}>${wm}</w:hdr>`;
    const body = para("page one") + '<w:p><w:r><w:br w:type="page"/></w:r></w:p>' + para("page two");
    const h = (await openBytes("w.docx", pack({ body, sect: '<w:headerReference w:type="default" r:id="rId42"/>', parts: { "word/header1.xml": header, "word/_rels/header1.xml.rels": rels([["rId41", "image", "media/blue.png"]]), "word/media/blue.png": png([0, 0, 255]) }, rels: [["rId42", "header", "header1.xml"]] }))) as WordHandle;
    expect(h.pageCount).toBe(2);
    // Centre of the text area (306, 396): a faint blue, lighter than the picture itself, on both pages
    for (const page of [0, 1]) {
      const px = pixel(await h.render({ page, scale: 1 }), 306, 396);
      expect(px[2]).toBeGreaterThan(200);
      expect(px[0]).toBeGreaterThan(120);
      expect(px[0]).toBeLessThan(250);
    }
  });
});

describe("word character formatting and symbols", () => {
  it("[F-WORD-37] draws small capitals smaller than capitals, and widens spaced and scaled text", async () => {
    // The same word as capitals, small capitals, 4 pt spaced and 200 % wide
    const body = para("Hello", "", "<w:caps/>") + para("Hello", "", "<w:smallCaps/>") + para("spaced", "", '<w:spacing w:val="80"/>') + para("spaced") + para("wide", "", '<w:w w:val="200"/>') + para("wide");
    const { h } = await open({ body });
    // Each paragraph is one run; pairs are told apart by order (the formatted one first)
    const runs = h.textRuns(0);
    const [caps, small] = runs.filter((r) => r.text === "HELLO");
    expect(caps!.rect.w).toBeGreaterThan(small!.rect.w);
    const [sp, plain] = runs.filter((r) => r.text === "spaced");
    expect(sp!.rect.w - plain!.rect.w).toBeCloseTo(4 * 6, 0);
    const [wide, normal] = runs.filter((r) => r.text === "wide");
    expect(wide!.rect.w / normal!.rect.w).toBeCloseTo(2, 1);
  });

  it("[F-WORD-37] raises and lowers text by w:position", async () => {
    // A raised word (12 pt up) is drawn higher than the same word on the baseline: compare the top of their ink
    const plain = await open({ body: para("Raised") });
    const up = await open({ body: para("Raised", "", '<w:position w:val="24"/>') });
    const topInk = (b: Bitmap): number => { for (let y = 40; y < 120; y++) for (let x = 72; x < 140; x++) if (pixel(b, x, y)[0] < 128) return y; return -1; };
    const lift = topInk(plain.b) - topInk(up.b);
    expect(lift).toBeGreaterThanOrEqual(11);
    expect(lift).toBeLessThanOrEqual(13);
  });

  it("[F-WORD-37] uses the theme's body and heading fonts", async () => {
    // The theme's minor font is Times New Roman (drawn with Liberation Serif), narrower than Calibri's substitute
    const theme = `${X}<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:themeElements><a:fontScheme><a:majorFont><a:latin typeface="Arial"/></a:majorFont><a:minorFont><a:latin typeface="Times New Roman"/></a:minorFont></a:fontScheme></a:themeElements></a:theme>`;
    const text = "Mmmmmmmm wwwwwww";
    const themed = await open({ body: para(text, "", '<w:rFonts w:asciiTheme="minorHAnsi" w:hAnsiTheme="minorHAnsi"/>'), parts: { "word/theme/theme1.xml": theme }, rels: [["rId50", "theme", "theme/theme1.xml"]] });
    const plain = await open({ body: para(text, "", '<w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman"/>') });
    expect(runOf(themed.h, text).w).toBeCloseTo(runOf(plain.h, text).w, 1);
  });

  it("[F-WORD-37] shows Symbol and Wingdings characters as the Unicode they stand for", async () => {
    // w:sym in Symbol (alpha) and Wingdings (0xFC: check mark, U+2713 per Unicode's Wingdings table), and a Wingdings bullet
    const syms = '<w:p><w:r><w:sym w:font="Symbol" w:char="F061"/><w:sym w:font="Wingdings" w:char="F0FC"/><w:t>!</w:t></w:r></w:p>';
    const numbering = `${X}<w:numbering ${NS}><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/><w:lvlText w:val=""/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr><w:rPr><w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings"/></w:rPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>`;
    const item = para("item", '<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>');
    const { h } = await open({ body: syms + item, parts: { "word/numbering.xml": numbering } });
    const text = h.textRuns(0).map((r) => r.text);
    expect(text).toContain("α✓!");
    expect(text.some((t) => t.startsWith("▪"))).toBe(true);
    // A bullet font that was mapped to Unicode is not reported as a substituted font
    expect(h.warnings.find((w) => w.code === "fonts-substituted")?.count ?? 0).toBeLessThanOrEqual(1);
  });

  it("[F-WORD-41] draws characters a face lacks from another face, and lookalikes when no face has them", () => {
    // Carlito has no ■; Liberation Sans does. ✔ and ☐ come from the bundled Noto Sans Symbols 2, ∈ from Noto Sans Math
    const db = new FontDb();
    db.add(PACK);
    const carlito = parseTrueType(PACK.find((f) => f.family === "Carlito" && f.style === "regular")!.bytes);
    expect(carlito.glyphId(0x25a0)).toBe(0);
    const square = db.glyphFallback(0x25a0, carlito, false, false)!;
    expect(square.glyph).toBeGreaterThan(0);
    for (const cp of [0x2714, 0x2610, 0x2208]) expect(db.glyphFallback(cp, carlito, false, false)!.font.glyphId(cp)).toBeGreaterThan(0);
    // Without the symbol faces (a host that registers only text fonts) √ stands in for ✔
    const textOnly = new FontDb();
    textOnly.add(PACK.filter((f) => !f.family.startsWith("Noto")));
    const check = textOnly.glyphFallback(0x2714, carlito, false, false)!;
    expect(check.glyph).toBe(check.font.glyphId(0x221a));
    // Measuring borrows the same advance the drawing uses: never zero, never the notdef's
    expect(db.measure("■", { family: "Carlito", size: 10, bold: false, italic: false })).toBeCloseTo(square.font.advance(square.glyph) * 10 / square.font.unitsPerEm, 3);
  });
});

describe("word fields, sections, lists and borders", () => {
  it("[F-WORD-38] links the entries of a table of contents (nested HYPERLINK and PAGEREF fields)", async () => {
    // TOC field → entry paragraph with a HYPERLINK \l field whose result holds a tab and a PAGEREF \h field; the heading is on page 1
    const fc = (t: string): string => `<w:r><w:fldChar w:fldCharType="${t}"/></w:r>`, it_ = (t: string): string => `<w:r><w:instrText xml:space="preserve">${t}</w:instrText></w:r>`;
    const entry = `<w:p>${fc("begin")}${it_(" TOC \\o \"1-3\" \\h ")}${fc("separate")}${fc("begin")}${it_(' HYPERLINK \\l "_Toc1" ')}${fc("separate")}<w:r><w:t>Introduction</w:t></w:r><w:r><w:tab/></w:r>${fc("begin")}${it_(" PAGEREF _Toc1 \\h ")}${fc("separate")}<w:r><w:t>1</w:t></w:r>${fc("end")}${fc("end")}</w:p><w:p>${fc("end")}</w:p>`;
    const web = `<w:p>${fc("begin")}${it_(' HYPERLINK "https://example.org/" ')}${fc("separate")}<w:r><w:t>site</w:t></w:r>${fc("end")}</w:p>`;
    const heading = '<w:p><w:bookmarkStart w:id="0" w:name="_Toc1"/><w:r><w:t>Heading</w:t></w:r><w:bookmarkEnd w:id="0"/></w:p>';
    const { h } = await open({ body: entry + web + heading });
    const links = h.links(0);
    // The entry and its page number go to the bookmark's page; the web link stays a URL
    expect(links.filter((l) => l.target.kind === "page")).toHaveLength(2);
    expect(links.some((l) => l.target.kind === "url" && l.target.url === "https://example.org/")).toBe(true);
    // Every field closed: the text after the TOC is still plain
    expect(h.textRuns(0).map((r) => r.text)).toContain("Heading");
  });

  it("[F-WORD-39] uses even-page headers, restarts page numbers in roman numerals, and paints the page colour", async () => {
    // Two pages; odd/even headers; numbering starts at 4 in lower roman; yellow page colour
    const hdr = (t: string): string => `${X}<w:hdr ${NS}>${para(t)}</w:hdr>`;
    const ftr = `${X}<w:ftr ${NS}><w:p><w:fldSimple w:instr=" PAGE "><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p></w:ftr>`;
    const body = para("one") + '<w:p><w:r><w:br w:type="page"/></w:r></w:p>' + para("two");
    const bytes = zip({
      "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>`,
      "_rels/.rels": rels([["rId1", "officeDocument", "word/document.xml"]]),
      "word/document.xml": `${X}<w:document ${NS}><w:background w:color="FFFF99"/><w:body>${body}<w:sectPr><w:headerReference w:type="default" r:id="rId2"/><w:headerReference w:type="even" r:id="rId3"/><w:footerReference w:type="default" r:id="rId4"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720"/><w:pgNumType w:fmt="lowerRoman" w:start="4"/></w:sectPr></w:body></w:document>`,
      "word/_rels/document.xml.rels": rels([["rId2", "header", "h1.xml"], ["rId3", "header", "h2.xml"], ["rId4", "footer", "f1.xml"], ["rId5", "settings", "settings.xml"]]),
      "word/h1.xml": hdr("ODD HEADER"), "word/h2.xml": hdr("EVEN HEADER"), "word/f1.xml": ftr,
      "word/settings.xml": `${X}<w:settings ${NS}><w:evenAndOddHeaders/></w:settings>`,
    });
    const h = (await openBytes("s.docx", bytes)) as WordHandle;
    // Page 1 shows number iv (even → even header), page 2 shows v (odd → default header)
    const t0 = h.textRuns(0).map((r) => r.text), t1 = h.textRuns(1).map((r) => r.text);
    expect(t0).toContain("iv"); expect(t0).toContain("EVEN HEADER");
    expect(t1).toContain("v"); expect(t1).toContain("ODD HEADER");
    // The page colour fills the page outside the text
    expect(near(pixel(await h.render({ page: 0, scale: 1 }), 20, 20), [255, 255, 0x99], 8)).toBe(true);
  });

  it("[F-WORD-39] shows the page count in the body (regression: it read 0 before pagination finished)", async () => {
    // "of N" on page one of a two-page document
    const body = '<w:p><w:r><w:t xml:space="preserve">of </w:t></w:r><w:fldSimple w:instr=" NUMPAGES "><w:r><w:t>9</w:t></w:r></w:fldSimple></w:p><w:p><w:r><w:br w:type="page"/></w:r></w:p>' + para("two");
    const { h } = await open({ body });
    expect(h.pageCount).toBe(2);
    expect(h.textRuns(0).map((r) => r.text)).toContain("of 2");
  });

  it("[F-WORD-39] draws floating objects anchored in a header", async () => {
    // A red rectangle shape anchored in the header at (400, 20) on the page
    const shape = `<w:p><w:r><w:drawing><wp:anchor behindDoc="0"><wp:positionH relativeFrom="page"><wp:posOffset>${400 * EMU}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>${20 * EMU}</wp:posOffset></wp:positionV><wp:extent cx="${50 * EMU}" cy="${20 * EMU}"/><wp:wrapNone/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="${50 * EMU}" cy="${20 * EMU}"/></a:xfrm><a:prstGeom prst="rect"/><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>`;
    const { b } = await open({ body: para("body"), sect: '<w:headerReference w:type="default" r:id="rId60"/>', parts: { "word/header1.xml": `${X}<w:hdr ${NS}>${shape}</w:hdr>` }, rels: [["rId60", "header", "header1.xml"]] });
    expect(near(pixel(b, 425, 30), [255, 0, 0])).toBe(true);
  });

  it("[F-WORD-40] formats list labels from their level and follows the level's separator", async () => {
    // A red bold "1." label followed by a space (not a tab)
    const numbering = `${X}<w:numbering ${NS}><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:suff w:val="space"/><w:rPr><w:b/><w:color w:val="FF0000"/></w:rPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>`;
    const { h, b } = await open({ body: para("alpha", '<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>'), parts: { "word/numbering.xml": numbering } });
    const r = h.textRuns(0).find((t) => t.text.endsWith("alpha"))!;
    expect(r.text).toBe("1. alpha");
    // Red ink in the label (its first few points)
    let red = 0;
    for (let x = Math.round(r.rect.x); x < r.rect.x + 8; x++) for (let y = Math.round(r.rect.y); y < r.rect.y + r.rect.h; y++) if (near(pixel(b, x, y), [255, 0, 0], 90)) red++;
    expect(red).toBeGreaterThan(3);
  });

  it("[F-WORD-40] draws consecutive bordered paragraphs as one box", async () => {
    // Two paragraphs with the same red box border and 12 pt between them: no line between them, the sides unbroken
    const box = '<w:pBdr><w:top w:val="single" w:sz="12" w:color="FF0000"/><w:left w:val="single" w:sz="12" w:color="FF0000"/><w:bottom w:val="single" w:sz="12" w:color="FF0000"/><w:right w:val="single" w:sz="12" w:color="FF0000"/></w:pBdr><w:spacing w:after="240"/>';
    const { h, b } = await open({ body: para("first", box) + para("second", box) });
    const f = runOf(h, "first"), s = runOf(h, "second");
    const gapY = Math.round((f.y + f.h + s.y) / 2);
    expect(pixel(b, 300, gapY)).toEqual([255, 255, 255, 255]);
    // The left side runs on through the gap: a fully red pixel within a pixel or two of the box edge (the rule is moved onto whole pixels, so its exact column varies)
    expect([68, 69, 70, 71].some((x) => near(pixel(b, x, gapY), [255, 0, 0], 40))).toBe(true);
  });
});
