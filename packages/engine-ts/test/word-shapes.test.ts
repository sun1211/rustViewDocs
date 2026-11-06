// Word text boxes, shapes and groups (wps / wpg / wpc), mc:AlternateContent and contextual spacing.
import { describe, expect, it } from "vitest";
import { zlibSync } from "fflate";
import type { Bitmap, WordHandle } from "@viewdocs/core";
import { openBytes, pixel } from "./helpers.js";
import { zip } from "./fixtures/ooxml.js";

const X = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
const EMU = 12700;
const NS = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:v="urn:schemas-microsoft-com:vml"';
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const URI = "http://schemas.microsoft.com/office/word/2010";
const rels = (items: [string, string, string, boolean?][]): string =>
  `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${items.map(([id, t, target, ext]) => `<Relationship Id="${id}" Type="${REL}/${t}" Target="${target}"${ext ? ' TargetMode="External"' : ""}/>`).join("")}</Relationships>`;

/** A solid-colour PNG (8-bit RGB, no filtering) of w × h pixels. */
function png(w: number, h: number, [r, g, b]: [number, number, number]): Uint8Array {
  // CRC-32 over a chunk's type and data (table built on the fly; the images here are tiny)
  const table = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
  const crc = (buf: Uint8Array): number => { let c = 0xffffffff; for (const x of buf) c = table[(c ^ x) & 255]! ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
  const chunk = (type: string, data: Uint8Array): Uint8Array => {
    // A PNG chunk is length, type, data, then the CRC of type + data (all big-endian)
    const out = new Uint8Array(12 + data.length), dv = new DataView(out.buffer);
    dv.setUint32(0, data.length); out.set(new TextEncoder().encode(type), 4); out.set(data, 8);
    dv.setUint32(8 + data.length, crc(out.subarray(4, 8 + data.length)));
    return out;
  };
  // Header: size, 8 bits, colour type 2 (RGB); raster: one filter byte (0) then the pixels per row
  const ihdr = new Uint8Array(13), hv = new DataView(ihdr.buffer);
  hv.setUint32(0, w); hv.setUint32(4, h); ihdr[8] = 8; ihdr[9] = 2;
  const raw = new Uint8Array((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) raw.set([r, g, b], y * (w * 3 + 1) + 1 + x * 3);
  const parts = [new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", ihdr), chunk("IDAT", zlibSync(raw)), chunk("IEND", new Uint8Array(0))];
  return Uint8Array.from(parts.flatMap((p) => [...p]));
}

/** Options of one anchored shape. */
interface Box {
  /** Position on the page and size, in points. */
  x: number; y: number; w: number; h: number;
  /** Text box content (w:p elements); no text story when absent. */
  text?: string; fill?: string; prst?: string; bodyPr?: string; xfrm?: string; spExtra?: string;
}

/** A wps:wsp shape. */
const wsp = (b: Box, ox = 0, oy = 0): string =>
  `<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm${b.xfrm ?? ""}><a:off x="${ox * EMU}" y="${oy * EMU}"/><a:ext cx="${b.w * EMU}" cy="${b.h * EMU}"/></a:xfrm><a:prstGeom prst="${b.prst ?? "rect"}"><a:avLst/></a:prstGeom>${b.fill ? `<a:solidFill><a:srgbClr val="${b.fill}"/></a:solidFill>` : "<a:noFill/>"}<a:ln><a:noFill/></a:ln>${b.spExtra ?? ""}</wps:spPr>${b.text ? `<wps:txbx><w:txbxContent>${b.text}</w:txbxContent></wps:txbx>` : ""}<wps:bodyPr ${b.bodyPr ?? ""}/></wps:wsp>`;

/** A w:drawing anchored on the page at the box's position, holding `graphic` (a wps:wsp or a wpg:wgp). */
const anchored = (b: { x: number; y: number; w: number; h: number }, graphic: string, kind: "Shape" | "Group" = "Shape", wrap = "<wp:wrapNone/>"): string =>
  `<w:drawing><wp:anchor behindDoc="0"><wp:positionH relativeFrom="page"><wp:posOffset>${b.x * EMU}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>${b.y * EMU}</wp:posOffset></wp:positionV><wp:extent cx="${b.w * EMU}" cy="${b.h * EMU}"/>${wrap}<a:graphic><a:graphicData uri="${URI}/wordprocessing${kind}">${graphic}</a:graphicData></a:graphic></wp:anchor></w:drawing>`;

/** A paragraph holding one run with the given run content. */
const run = (inner: string, ppr = ""): string => `<w:p>${ppr ? `<w:pPr>${ppr}</w:pPr>` : ""}<w:r>${inner}</w:r></w:p>`;
/** A paragraph of plain text. */
const para = (t: string, ppr = ""): string => `<w:p>${ppr ? `<w:pPr>${ppr}</w:pPr>` : ""}<w:r><w:t xml:space="preserve">${t}</w:t></w:r></w:p>`;

/** A .docx around `body` on US Letter with 1" margins, with optional extra parts and document relationships. */
function pack(body: string, extra: Record<string, string | Uint8Array> = {}, docRels: [string, string, string, boolean?][] = []): Uint8Array {
  // Package: content types, the package relationship, the document with its page setup, its relationships, then any extra parts
  // (extras come last so a test can replace a default part, such as the styles)
  return zip({
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/></Types>`,
    "_rels/.rels": rels([["rId1", "officeDocument", "word/document.xml"]]),
    "word/document.xml": `${X}<w:document ${NS}><w:body>${body}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>`,
    "word/_rels/document.xml.rels": rels(docRels),
    ...extra,
  });
}

/** Opens a document and renders its first page at 1 pt per pixel. */
async function open(bytes: Uint8Array): Promise<{ h: WordHandle; b: Bitmap }> {
  const h = (await openBytes("shapes.docx", bytes)) as WordHandle;
  return { h, b: await h.render({ page: 0, scale: 1 }) };
}

/** Bounding box of the pixels in a region that are not near-white. */
function inkBox(b: Bitmap, x0: number, y0: number, x1: number, y1: number): { x0: number; y0: number; x1: number; y1: number } | undefined {
  let box: { x0: number; y0: number; x1: number; y1: number } | undefined;
  // Grow the box over every pixel that is not near-white; nothing found leaves it undefined
  for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) {
    const [r, g, bl] = pixel(b, x, y);
    // Near-white counts as background (the page, antialiasing fringes aside)
    if (r > 200 && g > 200 && bl > 200) continue;
    box = box ? { x0: Math.min(box.x0, x), y0: Math.min(box.y0, y), x1: Math.max(box.x1, x), y1: Math.max(box.y1, y) } : { x0: x, y0: y, x1: x, y1: y };
  }
  return box;
}

describe("word text boxes, shapes and groups", () => {
  it("[F-WORD-33] draws an anchored text box: its fill, and its text inside the insets", async () => {
    // A yellow 300 × 100 pt text box at (100, 200) on the page
    const box: Box = { x: 100, y: 200, w: 300, h: 100, fill: "FFFF00", text: para("Hello box") };
    const { h, b } = await open(pack(run(anchored(box, wsp(box)))));
    // The fill covers the box away from the text, and nothing is drawn outside it
    const [r, g, bl] = pixel(b, 380, 290);
    expect(r > 220 && g > 220 && bl < 80).toBe(true);
    expect(pixel(b, 90, 250)).toEqual([255, 255, 255, 255]);
    // The text sits inside the default insets (0.1" left, 0.05" top) and is in the text layer once
    const hits = h.textRuns(0).filter((t) => t.text === "Hello box");
    expect(hits).toHaveLength(1);
    expect(hits[0]!.rect.x).toBeCloseTo(100 + 7.2, 0);
    expect(hits[0]!.rect.y).toBeGreaterThanOrEqual(200 + 3.6 - 0.5);
    expect(hits[0]!.rect.y).toBeLessThan(200 + 30);
  });

  it("[F-WORD-33] reads the Choice of mc:AlternateContent, not its VML fallback, so text appears once", async () => {
    // The same text box twice: as the wps Choice and as the VML Fallback Word writes for old readers
    const box: Box = { x: 100, y: 200, w: 300, h: 60, text: para("Only once") };
    const vml = `<w:pict><v:shape type="#_x0000_t202"><v:textbox><w:txbxContent>${para("Only once")}</w:txbxContent></v:textbox></v:shape></w:pict>`;
    const alt = `<mc:AlternateContent><mc:Choice Requires="wps">${anchored(box, wsp(box))}</mc:Choice><mc:Fallback>${vml}</mc:Fallback></mc:AlternateContent>`;
    const { h } = await open(pack(run(alt)));
    expect(h.textRuns(0).filter((t) => t.text === "Only once")).toHaveLength(1);
    // The Fallback is not read as an unsupported object either
    expect(h.warnings.find((w) => w.code === "object-not-drawn")).toBeUndefined();
  });

  it("[F-WORD-33] takes the Fallback when a Choice needs a namespace the reader does not know", async () => {
    // A paragraph-level alternate: the Choice requires an unknown feature, so the Fallback text is shown
    const alt = '<mc:AlternateContent><mc:Choice Requires="zzz"><w:r><w:t>from choice</w:t></w:r></mc:Choice><mc:Fallback><w:r><w:t>from fallback</w:t></w:r></mc:Fallback></mc:AlternateContent>';
    const { h } = await open(pack(`<w:p>${alt}</w:p>`));
    const text = h.textRuns(0).map((t) => t.text).join(" ");
    expect(text).toContain("from fallback");
    expect(text).not.toContain("from choice");
  });

  it("[F-WORD-33] maps a group's child space onto its frame (scale and offset)", async () => {
    // A 200 × 100 pt frame whose children live in a 400 × 200 space: the red child at (200, 100) 200 × 100 lands at (100, 50) 100 × 50
    const child: Box = { x: 0, y: 0, w: 200, h: 100, fill: "FF0000" };
    const grp = `<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="${200 * EMU}" cy="${100 * EMU}"/><a:chOff x="0" y="0"/><a:chExt cx="${400 * EMU}" cy="${200 * EMU}"/></a:xfrm></wpg:grpSpPr>${wsp(child, 200, 100)}</wpg:wgp>`;
    const { b } = await open(pack(run(anchored({ x: 150, y: 300, w: 200, h: 100 }, grp, "Group"))));
    // Frame origin (150, 300): red inside the lower-right quarter of the frame, white in the upper-left
    const inside = pixel(b, 150 + 150, 300 + 75), outside = pixel(b, 150 + 50, 300 + 25);
    expect(inside[0] > 200 && inside[1] < 60 && inside[2] < 60).toBe(true);
    expect(outside).toEqual([255, 255, 255, 255]);
  });

  it("[F-WORD-33] draws pictures that are members of a group, and text boxes next to them", async () => {
    // A group of a 40 × 40 blue picture and a text box; the picture is a wpg:pic with a relationship in the document part
    const pic = `<pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="p"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId20"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="${40 * EMU}" cy="${40 * EMU}"/></a:xfrm><a:prstGeom prst="rect"/></pic:spPr></pic:pic>`;
    const text: Box = { x: 0, y: 0, w: 160, h: 40, text: para("Next to it") };
    const grp = `<wpg:wgp><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="${200 * EMU}" cy="${40 * EMU}"/><a:chOff x="0" y="0"/><a:chExt cx="${200 * EMU}" cy="${40 * EMU}"/></a:xfrm></wpg:grpSpPr>${pic}${wsp(text, 40, 0)}</wpg:wgp>`;
    const { h, b } = await open(pack(run(anchored({ x: 100, y: 100, w: 200, h: 40 }, grp, "Group")), { "word/media/blue.png": png(4, 4, [0, 0, 255]) }, [["rId20", "image", "media/blue.png"]]));
    // Blue picture at the frame origin; the text starts after it, inside its own box (40 pt in, plus the inset)
    const [r, g, bl] = pixel(b, 120, 120);
    expect(bl > 200 && r < 60 && g < 60).toBe(true);
    const run0 = h.textRuns(0).find((t) => t.text === "Next to it")!;
    expect(run0.rect.x).toBeCloseTo(100 + 40 + 7.2, 0);
    expect(h.warnings.find((w) => w.code === "image-skipped")).toBeUndefined();
  });

  it("[F-WORD-33] anchors the text to the top, middle or bottom of the box", async () => {
    // The same 40 pt tall box with three vertical anchors: the text's y rises with the anchor from top to bottom
    const ys: number[] = [];
    for (const anchor of ["t", "ctr", "b"]) {
      const box: Box = { x: 100, y: 100, w: 200, h: 100, text: para("Anchored"), bodyPr: `anchor="${anchor}"` };
      const { h } = await open(pack(run(anchored(box, wsp(box)))));
      ys.push(h.textRuns(0).find((t) => t.text === "Anchored")!.rect.y);
    }
    // Top < middle < bottom, with the bottom text ending near the box's bottom edge (200 pt) minus its inset
    expect(ys[0]!).toBeLessThan(ys[1]!);
    expect(ys[1]!).toBeLessThan(ys[2]!);
    expect(ys[2]!).toBeGreaterThan(200 - 3.6 - 20);
  });

  it("[F-WORD-33] wraps text at the box width unless wrap is none", async () => {
    // A long sentence in a 120 pt box: wrapped into several lines by default, kept on one line with wrap="none"
    const long = Array.from({ length: 12 }, (_, i) => `word${i}`).join(" ");
    const wrapped: Box = { x: 100, y: 100, w: 120, h: 200, text: para(long) };
    const none: Box = { ...wrapped, bodyPr: 'wrap="none"' };
    const a = await open(pack(run(anchored(wrapped, wsp(wrapped)))));
    const c = await open(pack(run(anchored(none, wsp(none)))));
    // Wrapped: the words are spread over several lines (runs); not wrapped: all twelve stay on one line
    expect(a.h.textRuns(0).filter((t) => t.text.startsWith("word")).length).toBeGreaterThan(2);
    expect(c.h.textRuns(0).filter((t) => t.text.startsWith("word"))).toHaveLength(1);
  });

  it("[F-WORD-33] keeps hyperlinks inside a text box clickable", async () => {
    // An external hyperlink in the box: its relationship comes from the document part
    const link = '<w:p><w:hyperlink r:id="rId30"><w:r><w:t>the site</w:t></w:r></w:hyperlink></w:p>';
    const box: Box = { x: 100, y: 100, w: 200, h: 40, text: link };
    const { h } = await open(pack(run(anchored(box, wsp(box))), {}, [["rId30", "hyperlink", "https://example.com/", true]]));
    const links = h.links(0);
    expect(links).toHaveLength(1);
    expect(links[0]!.target).toEqual({ kind: "url", url: "https://example.com/" });
    // The click region is where the text is drawn, inside the box
    expect(links[0]!.rect.x).toBeGreaterThanOrEqual(100);
    expect(links[0]!.rect.y).toBeGreaterThanOrEqual(100);
  });

  it("[F-WORD-33] shows live page numbers inside a text box", async () => {
    // The same text box with a PAGE field on two pages (a page break between): it reads 1 on the first and 2 on the second
    const box: Box = { x: 100, y: 100, w: 100, h: 30, text: '<w:p><w:fldSimple w:instr="PAGE"><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p>' };
    const body = run(anchored(box, wsp(box))) + run('<w:br w:type="page"/>') + run(anchored(box, wsp(box)));
    const h = (await openBytes("p.docx", pack(body))) as WordHandle;
    expect(h.pageCount).toBe(2);
    expect(h.textRuns(0).map((t) => t.text)).toContain("1");
    expect(h.textRuns(1).map((t) => t.text)).toContain("2");
  });

  it("[F-WORD-33] turns vertical text (vert270) and rotated boxes", async () => {
    // A 40 × 200 box whose text runs bottom to top: the ink is taller than wide, inside the box's columns
    const box: Box = { x: 100, y: 100, w: 40, h: 200, text: para("Rotated label"), bodyPr: 'vert="vert270"' };
    const { b } = await open(pack(run(anchored(box, wsp(box)))));
    const ink = inkBox(b, 90, 90, 160, 320)!;
    expect(ink).toBeDefined();
    expect(ink.y1 - ink.y0).toBeGreaterThan((ink.x1 - ink.x0) * 2);
    expect(ink.x0).toBeGreaterThanOrEqual(100);
    expect(ink.x1).toBeLessThanOrEqual(140);
    // A box turned 90° (rot in 60000ths of a degree): a wide box becomes a tall one, text along with it
    const wide: Box = { x: 100, y: 100, w: 200, h: 40, text: para("Turned box"), xfrm: ` rot="${90 * 60000}"` };
    const turned = await open(pack(run(anchored(wide, wsp(wide)))));
    const ink2 = inkBox(turned.b, 100, 20, 320, 320)!;
    // The 200 × 40 box centred on (200, 120) turned a quarter turn spans 40 × 200 around the same centre
    expect(ink2.y1 - ink2.y0).toBeGreaterThan((ink2.x1 - ink2.x0) * 2);
  });

  it("[F-WORD-33] draws a horizontal line whose frame has no height", async () => {
    // A line shape: 200 pt wide, 0 pt high, 3 pt red
    const line = `<wps:wsp><wps:cNvCnPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="${200 * EMU}" cy="0"/></a:xfrm><a:prstGeom prst="line"><a:avLst/></a:prstGeom><a:ln w="38100"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></wps:spPr><wps:bodyPr/></wps:wsp>`;
    const { b } = await open(pack(run(anchored({ x: 100, y: 400, w: 200, h: 0 }, line))));
    // Red along the line, none beside it
    const on = pixel(b, 200, 400);
    expect(on[0] > 200 && on[1] < 60).toBe(true);
    expect(pixel(b, 200, 410)).toEqual([255, 255, 255, 255]);
  });

  it("[F-WORD-33] numbers list items inside a text box with the document's numbering", async () => {
    // Two items of numbering 1 (decimal "%1.") inside a text box
    const item = (t: string): string => `<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>${t}</w:t></w:r></w:p>`;
    const box: Box = { x: 100, y: 100, w: 300, h: 100, text: item("alpha") + item("beta") };
    const numbering = `${X}<w:numbering ${NS}><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>`;
    const { h } = await open(pack(run(anchored(box, wsp(box))), { "word/numbering.xml": numbering }));
    // Labels are part of the line text: "1.<tab>alpha" then "2.<tab>beta"
    const text = h.textRuns(0).map((t) => t.text);
    expect(text.some((t) => t.startsWith("1.") && t.endsWith("alpha"))).toBe(true);
    expect(text.some((t) => t.startsWith("2.") && t.endsWith("beta"))).toBe(true);
  });

  it("[F-WORD-14] a paragraph holding only floating objects is as tall as its paragraph mark", async () => {
    // The first paragraph has a 40 pt mark and only an anchored box; the next paragraph starts below one 40 pt line
    const box: Box = { x: 300, y: 500, w: 50, h: 20, fill: "00FF00" };
    const first = `<w:p><w:pPr><w:rPr><w:sz w:val="80"/></w:rPr></w:pPr><w:r>${anchored(box, wsp(box))}</w:r></w:p>`;
    const { h } = await open(pack(first + para("Below")));
    // Top margin 72 pt + a line of 40 pt text (at least 40 pt tall) puts the next line at 112 pt or lower
    expect(h.textRuns(0).find((t) => t.text === "Below")!.rect.y).toBeGreaterThanOrEqual(72 + 40);
  });

  it("[F-WORD-33] stops at nested text boxes, reports them and keeps rendering (hostile)", async () => {
    // Text boxes nested ten deep, each inside a paragraph of the one before: the reader follows only a few levels
    let inner = para("deepest");
    for (let i = 0; i < 10; i++) {
      const box: Box = { x: 0, y: 0, w: 200, h: 100, text: inner };
      inner = run(anchored(box, wsp(box)));
    }
    const { h, b } = await open(pack(inner + para("still here")));
    expect(b.width).toBeGreaterThan(0);
    // The outer paragraph still renders and the dropped levels are reported
    expect(h.textRuns(0).map((t) => t.text)).toContain("still here");
    expect(h.warnings.find((w) => w.code === "object-not-drawn")).toBeDefined();
  });

  it("[F-WORD-33] caps the number of text boxes read from one group (hostile)", async () => {
    // A group of 400 text boxes: only the first 256 are read, the rest reported and skipped
    const kids = Array.from({ length: 400 }, (_, i) => wsp({ x: 0, y: 0, w: 20, h: 10, text: para(`n${i}`) }, (i % 20) * 10, Math.floor(i / 20) * 10)).join("");
    const grp = `<wpg:wgp><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="${200 * EMU}" cy="${200 * EMU}"/><a:chOff x="0" y="0"/><a:chExt cx="${200 * EMU}" cy="${200 * EMU}"/></a:xfrm></wpg:grpSpPr>${kids}</wpg:wgp>`;
    const { h } = await open(pack(run(anchored({ x: 100, y: 100, w: 200, h: 200 }, grp, "Group"))));
    // Reading order is document order, so the first boxes survive the cap and the last ones do not
    const names = h.textRuns(0).map((t) => t.text);
    expect(names).toContain("n0");
    expect(names).not.toContain("n399");
    expect(h.warnings.find((w) => w.code === "object-not-drawn")).toBeDefined();
  });
});

describe("word contextual spacing", () => {
  /** styles.xml with a list style (contextual spacing) and a plain style, both with 20 pt after. */
  const styles = `${X}<w:styles ${NS}><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Item"><w:name w:val="Item"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="400"/><w:contextualSpacing/></w:pPr></w:style><w:style w:type="paragraph" w:styleId="Plain"><w:name w:val="Plain"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="400"/></w:pPr></w:style></w:styles>`;
  /** Distance between the first lines of two consecutive paragraphs in the given styles. */
  async function gap(first: string, second: string): Promise<number> {
    const body = para("one", `<w:pStyle w:val="${first}"/>`) + para("two", `<w:pStyle w:val="${second}"/>`);
    const { h } = await open(pack(body, { "word/styles.xml": styles }));
    // The gap between the two baselines is line height plus whatever spacing survives between the paragraphs
    const y = (t: string): number => h.textRuns(0).find((r) => r.text === t)!.rect.y;
    return y("two") - y("one");
  }

  it("[F-WORD-34] drops the space between neighbours of the same style that ask for it", async () => {
    // Same list style twice: no 20 pt gap. The same spacing without the flag keeps it.
    const tight = await gap("Item", "Item"), loose = await gap("Plain", "Plain");
    expect(loose - tight).toBeCloseTo(20, 0);
    expect(tight).toBeLessThan(20);
  });

  it("[F-WORD-34] keeps the space between paragraphs of different styles", async () => {
    // A list item followed by a different style: the item's own space after stays (it only yields to its own style)
    const mixed = await gap("Item", "Plain"), loose = await gap("Plain", "Plain");
    expect(mixed).toBeCloseTo(loose, 0);
  });
});
