// Word view features, second round: floating tables and frames, underline styles, hyphenation, automatic spacing,
// the document grid, VML paths and flips, picture flips, linked and clipped text boxes, turned text in the text layer,
// and Word's symbol fonts drawn with the bundled symbol faces.
import { describe, expect, it } from "vitest";
import { zlibSync } from "fflate";
import { positionAt, selectionRects, type Bitmap, type WordHandle } from "@viewdocs/core";
import { FontDb } from "../src/fonts/font-db.js";
import { parseTrueType } from "../src/fonts/truetype.js";
import { PACK, openBytes, pixel } from "./helpers.js";
import { zip } from "./fixtures/ooxml.js";

const X = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
const EMU = 12700;
const NS = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office"';
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const rels = (items: [string, string, string][]): string =>
  `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${items.map(([id, t, target]) => `<Relationship Id="${id}" Type="${REL}/${t}" Target="${target}"/>`).join("")}</Relationships>`;

/** A w × h PNG whose pixel colours come from `at(x, y)`. */
function png(w: number, h: number, at: (x: number, y: number) => [number, number, number]): Uint8Array {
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
  // RGB rows, each with filter byte 0
  const ihdr = new Uint8Array(13), hv = new DataView(ihdr.buffer);
  hv.setUint32(0, w); hv.setUint32(4, h); ihdr[8] = 8; ihdr[9] = 2;
  const raw = new Uint8Array((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) raw.set(at(x, y), y * (w * 3 + 1) + 1 + x * 3);
  return Uint8Array.from([137, 80, 78, 71, 13, 10, 26, 10, ...chunk("IHDR", ihdr), ...chunk("IDAT", zlibSync(raw)), ...chunk("IEND", new Uint8Array(0))]);
}

/** A test package: body, section extras, extra parts and document relationships. */
interface Pack { body: string; sect?: string; margins?: number; parts?: Record<string, string | Uint8Array>; rels?: [string, string, string][] }

/** A .docx on US Letter (margins in twips, default 1"). */
function pack(p: Pack): Uint8Array {
  // The right margin narrows the text column for the line-breaking tests
  const m = p.margins ?? 1440;
  // Content types cover PNGs; extra parts may replace defaults (settings, styles, numbering)
  return zip({
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/></Types>`,
    "_rels/.rels": rels([["rId1", "officeDocument", "word/document.xml"]]),
    "word/document.xml": `${X}<w:document ${NS}><w:body>${p.body}<w:sectPr>${p.sect ?? ""}<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="${m}" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>`,
    "word/_rels/document.xml.rels": rels(p.rels ?? []),
    ...(p.parts ?? {}),
  });
}

/** Opens a package and renders page 1 at 1 pt per pixel. */
async function open(p: Pack): Promise<{ h: WordHandle; b: Bitmap }> {
  const h = (await openBytes("v2.docx", pack(p))) as WordHandle;
  return { h, b: await h.render({ page: 0, scale: 1 }) };
}

/** A paragraph with optional paragraph and run properties. */
const para = (t: string, ppr = "", rpr = ""): string => `<w:p>${ppr ? `<w:pPr>${ppr}</w:pPr>` : ""}<w:r>${rpr ? `<w:rPr>${rpr}</w:rPr>` : ""}<w:t xml:space="preserve">${t}</w:t></w:r></w:p>`;
/** The text run with exactly this text on a page. */
const runOf = (h: WordHandle, text: string, page = 0): { x: number; y: number; w: number; h: number } => h.textRuns(page).find((r) => r.text === text)!.rect;
/** True when a pixel is near a colour. */
const near = (px: [number, number, number, number], [r, g, b]: [number, number, number], tol = 50): boolean => Math.abs(px[0] - r) < tol && Math.abs(px[1] - g) < tol && Math.abs(px[2] - b) < tol;
/** Rows in a column range that contain a reddish pixel. */
function redRows(b: Bitmap, x0: number, x1: number, y0: number, y1: number): number[] {
  const rows: number[] = [];
  // A row counts once, whatever number of red pixels it has
  for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) { const [r, g, bl] = pixel(b, x, y); if (r > 180 && g < 110 && bl < 110) { rows.push(y); break; } }
  return rows;
}
/** settings.xml with the given children. */
const settings = (inner: string): string => `${X}<w:settings ${NS}>${inner}</w:settings>`;

describe("word floating tables and frames", () => {
  // Each case puts the floating object first and a body paragraph after it: the body must not move down for it
  it("[F-WORD-42] positions a floating table by its tblpPr, outside the text flow", async () => {
    // A one-cell table at (300, 400) on the page, then a body paragraph that stays at the top margin
    const tbl = `<w:tbl><w:tblPr><w:tblpPr w:horzAnchor="page" w:vertAnchor="page" w:tblpX="6000" w:tblpY="8000"/></w:tblPr><w:tblGrid><w:gridCol w:w="2880"/></w:tblGrid><w:tr><w:tc>${para("floating cell")}</w:tc></w:tr></w:tbl>`;
    const { h } = await open({ body: tbl + para("after") });
    const cell = runOf(h, "floating cell");
    expect(cell.x).toBeCloseTo(300 + 5.4, 0);
    expect(cell.y).toBeGreaterThanOrEqual(400);
    expect(runOf(h, "after").y).toBeLessThan(90);
  });

  // Wrapping: the table claims its box on the page and the paragraph's lines go around it
  it("[F-WORD-42] wraps text around a floating table", async () => {
    // A 150 pt table at the left margin of the next paragraph; its lines start after the table and its distance
    const tbl = `<w:tbl><w:tblPr><w:tblpPr w:horzAnchor="margin" w:vertAnchor="text" w:tblpX="0" w:tblpY="0" w:rightFromText="180"/></w:tblPr><w:tblGrid><w:gridCol w:w="3000"/></w:tblGrid><w:tr><w:trPr><w:trHeight w:val="2000"/></w:trPr><w:tc>${para("t")}</w:tc></w:tr></w:tbl>`;
    const words = Array.from({ length: 120 }, (_, i) => `w${i}`).join(" ");
    const { h } = await open({ body: tbl + para(words) });
    const lines = h.textRuns(0).filter((r) => r.text.startsWith("w"));
    expect(lines[0]!.rect.x).toBeGreaterThan(72 + 150 + 8);
    expect(lines[lines.length - 1]!.rect.x).toBeCloseTo(72, 0);
  });

  // Frames: Word stores one w:framePr per paragraph; identical ones form one frame
  it("[F-WORD-42] draws consecutive paragraphs with the same text frame as one positioned frame", async () => {
    // Two framed paragraphs, 144 pt wide at (216, 500) on the page, then a body paragraph
    const fp = '<w:framePr w:w="2880" w:hAnchor="page" w:vAnchor="page" w:x="4320" w:y="10000" w:wrap="around"/>';
    const { h } = await open({ body: para("frame one", fp) + para("frame two", fp) + para("body text") });
    // Both paragraphs sit in the frame, one below the other; the body paragraph stays at the top margin
    const one = runOf(h, "frame one"), two = runOf(h, "frame two");
    expect(one.x).toBeCloseTo(216, 0);
    expect(one.y).toBeGreaterThanOrEqual(500);
    expect(two.y).toBeGreaterThan(one.y);
    expect(two.x).toBeCloseTo(216, 0);
    expect(runOf(h, "body text").y).toBeLessThan(90);
  });
});

describe("word underlines, hyphenation, spacing and grid", () => {
  it("[F-WORD-43] draws underline styles in their own colour", async () => {
    // A red double underline under black text: two red rows below the baseline; a red wavy one: red over several rows
    const { h, b } = await open({ body: para("Doubled", "", '<w:u w:val="double" w:color="FF0000"/><w:sz w:val="48"/>') + para("Waved", "", '<w:u w:val="wave" w:color="FF0000"/><w:sz w:val="48"/>') });
    const d = runOf(h, "Doubled"), w = runOf(h, "Waved");
    const dRows = redRows(b, Math.round(d.x + 5), Math.round(d.x + d.w - 5), Math.round(d.y), Math.round(d.y + d.h + 6));
    // Two separate bars: the red rows have a gap between them
    expect(dRows.length).toBeGreaterThanOrEqual(2);
    expect(dRows.some((y, i) => i > 0 && y - dRows[i - 1]! > 1)).toBe(true);
    expect(redRows(b, Math.round(w.x + 5), Math.round(w.x + w.w - 5), Math.round(w.y), Math.round(w.y + w.h + 6)).length).toBeGreaterThanOrEqual(2);
  });

  it("[F-WORD-44] hyphenates automatically when the document asks for it, and at soft hyphens always", async () => {
    // A narrow 1.5" column of long words; automatic hyphenation on in the settings
    const text = Array.from({ length: 8 }, () => "information responsibility").join(" ");
    const narrow = 12240 - 1440 - 2160;
    const on = await open({ body: para(text), margins: narrow, parts: { "word/settings.xml": settings("<w:autoHyphenation/>") }, rels: [["rId9", "settings", "settings.xml"]] });
    const off = await open({ body: para(text, "<w:suppressAutoHyphens/>"), margins: narrow, parts: { "word/settings.xml": settings("<w:autoHyphenation/>") }, rels: [["rId9", "settings", "settings.xml"]] });
    expect(on.h.textRuns(0).some((r) => r.text.endsWith("-"))).toBe(true);
    expect(off.h.textRuns(0).some((r) => r.text.endsWith("-"))).toBe(false);
    // A soft hyphen breaks the word there with a visible hyphen, and is invisible otherwise
    const soft = '<w:p><w:r><w:t xml:space="preserve">aaaaaaaaaa bbbbbbbbbbb extra</w:t></w:r><w:r><w:softHyphen/></w:r><w:r><w:t>ordinarily</w:t></w:r></w:p>';
    const s = await open({ body: soft + para("wide line extra") + '<w:p><w:r><w:t>un</w:t></w:r><w:r><w:softHyphen/></w:r><w:r><w:t>broken</w:t></w:r></w:p>', margins: narrow });
    const texts = s.h.textRuns(0).map((r) => r.text);
    expect(texts.some((t) => t.endsWith("extra-"))).toBe(true);
    expect(texts).toContain("unbroken");
  });

  it("[F-WORD-44] never breaks a word where its formatting changes (regression: run boundaries were break points)", async () => {
    // Many short words, then "Bold" in bold directly followed by "face": wherever the line ends, the word stays whole
    const filler = Array.from({ length: 30 }, (_, i) => `w${i}`).join(" ");
    for (let n = 0; n < 6; n++) {
      const body = `<w:p><w:r><w:t xml:space="preserve">${filler.slice(0, filler.length - n * 4)} </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>Bold</w:t></w:r><w:r><w:t>face end</w:t></w:r></w:p>`;
      const { h } = await open({ body, margins: 12240 - 1440 - 2880 });
      // The line holding "Bold" holds "face" right after it
      expect(h.textRuns(0).some((r) => r.text.includes("Boldface"))).toBe(true);
    }
  });

  it("[F-WORD-44] gives automatic paragraph spacing, none at the top of a container or between list items", async () => {
    // Two paragraphs with automatic spacing before and after: 0 above the first, 14 + 14 pt between them
    const auto = '<w:spacing w:before="0" w:beforeAutospacing="1" w:after="0" w:afterAutospacing="1"/>';
    const { h } = await open({ body: para("first", auto) + para("second", auto) });
    const a = runOf(h, "first"), b2 = runOf(h, "second");
    expect(a.y).toBeLessThan(72 + 3);
    expect(b2.y - a.y - a.h).toBeCloseTo(28, 0);
  });

  it("[F-WORD-44] snaps lines to the section's document grid", async () => {
    // A 30 pt line grid: consecutive single-spaced lines are 30 pt apart; a paragraph off the grid is not
    const grid = '<w:docGrid w:type="lines" w:linePitch="600"/>';
    const { h } = await open({ body: para("one") + para("two") + para("free", '<w:snapToGrid w:val="0"/>') + para("next", '<w:snapToGrid w:val="0"/>'), sect: grid });
    expect(runOf(h, "two").y - runOf(h, "one").y).toBeCloseTo(30, 0);
    expect(runOf(h, "next").y - runOf(h, "free").y).toBeLessThan(20);
  });
});

describe("word VML paths, flips and linked boxes", () => {
  /** A VML shape in a w:pict paragraph. */
  const pict = (vml: string): string => `<w:p><w:r><w:pict>${vml}</w:pict></w:r></w:p>`;
  const place = "position:absolute;margin-left:100pt;margin-top:200pt;width:100pt;height:100pt;mso-position-horizontal-relative:page;mso-position-vertical-relative:page";

  it("[F-WORD-45] draws a VML path in its coordinate space, through shapetype formulas, and flipped", async () => {
    // A triangle (top-right corner, bottom-right, bottom-left) from an explicit path; then the same from a
    // shapetype whose first point is a formula of the adjust value; then mirrored left-right
    const tri = `<v:shape style="${place}" coordsize="21600,21600" path="m21600,0l21600,21600,0,21600xe" fillcolor="red" stroked="f"/>`;
    const typed = `<v:shapetype id="_x0000_t5" coordsize="21600,21600" adj="21600" path="m@0,0l21600,21600,0,21600xe"><v:formulas><v:f eqn="val #0"/></v:formulas></v:shapetype><v:shape type="#_x0000_t5" style="${place}" fillcolor="red" stroked="f"/>`;
    const flipped = `<v:shape style="${place};flip:x" coordsize="21600,21600" path="m21600,0l21600,21600,0,21600xe" fillcolor="red" stroked="f"/>`;
    for (const [vml, rightRed] of [[tri, true], [typed, true], [flipped, false]] as const) {
      const { b } = await open({ body: pict(vml) });
      // Inside the triangle (near the filled corner) red; across the diagonal white
      expect(near(pixel(b, rightRed ? 190 : 110, 280), [255, 0, 0])).toBe(true);
      expect(pixel(b, rightRed ? 110 : 190, 215)).toEqual([255, 255, 255, 255]);
    }
  });

  it("[F-WORD-45] mirrors a flipped picture", async () => {
    // A picture red on its left half and blue on its right, flipped horizontally: blue now on the left
    const img = png(4, 4, (x) => (x < 2 ? [255, 0, 0] : [0, 0, 255]));
    const pic = `<w:p><w:r><w:drawing><wp:inline><wp:extent cx="${100 * EMU}" cy="${50 * EMU}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:blipFill><a:blip r:embed="rId7"/></pic:blipFill><pic:spPr><a:xfrm flipH="1"><a:off x="0" y="0"/><a:ext cx="${100 * EMU}" cy="${50 * EMU}"/></a:xfrm></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>`;
    const { b } = await open({ body: pic, parts: { "word/media/p.png": img }, rels: [["rId7", "image", "media/p.png"]] });
    expect(near(pixel(b, 72 + 15, 72 + 25), [0, 0, 255])).toBe(true);
    expect(near(pixel(b, 72 + 85, 72 + 25), [255, 0, 0])).toBe(true);
  });

  /** A text box shape anchored on the page with an optional story or link to a story. */
  const box = (x: number, y: number, w: number, h: number, inner: string, extra = ""): string =>
    `<w:p><w:r><w:drawing><wp:anchor behindDoc="0"><wp:positionH relativeFrom="page"><wp:posOffset>${x * EMU}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>${y * EMU}</wp:posOffset></wp:positionV><wp:extent cx="${w * EMU}" cy="${h * EMU}"/><wp:wrapNone/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="${w * EMU}" cy="${h * EMU}"/></a:xfrm><a:prstGeom prst="rect"/><a:noFill/></wps:spPr>${inner}<wps:bodyPr ${extra}/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>`;

  it("[F-WORD-46] continues a story from one linked text box into the next", async () => {
    // The first box (40 pt tall) holds the story's start; the linked second box, elsewhere on the page, the rest
    const story = ["alpha", "beta", "gamma", "delta", "epsilon"].map((t) => para(t)).join("");
    const first = box(100, 100, 200, 40, `<wps:txbx id="1"><w:txbxContent>${story}</w:txbxContent></wps:txbx>`);
    const second = box(100, 400, 200, 200, '<wps:linkedTxbx id="1" seq="1"/>');
    const { h } = await open({ body: first + second });
    // Lines that fit the first box stay there; the rest continue at the top of the second box
    expect(runOf(h, "alpha").y).toBeLessThan(140);
    expect(runOf(h, "epsilon").y).toBeGreaterThanOrEqual(400);
    expect(h.textRuns(0).filter((r) => r.text === "alpha")).toHaveLength(1);
    expect(h.warnings.find((w) => w.code === "feature-not-supported")).toBeUndefined();
  });

  it("[F-WORD-46] clips text at a text box's edge unless the box grows to fit it", async () => {
    // Five lines in a 30 pt tall box: nothing drawn below the box; with spAutoFit the lines show
    const story = `<wps:txbx><w:txbxContent>${["one", "two", "three", "four", "five"].map((t) => para(t, "", '<w:sz w:val="28"/>')).join("")}</w:txbxContent></wps:txbx>`;
    const ink = (b: Bitmap): number => { let n = 0; for (let y = 140; y < 220; y++) for (let x = 100; x < 200; x++) if (pixel(b, x, y)[0] < 128) n++; return n; };
    const clipped = await open({ body: box(100, 100, 200, 30, story) });
    const grown = await open({ body: box(100, 100, 200, 30, story, "").replace("<wps:bodyPr />", "<wps:bodyPr><a:spAutoFit/></wps:bodyPr>") });
    expect(ink(clipped.b)).toBe(0);
    expect(ink(grown.b)).toBeGreaterThan(20);
  });

  it("[F-WORD-47] selects turned text in its own direction", async () => {
    // Vertical text (vert270) in a 40 × 200 box: the run records its turn, and a selection of it is tall, not wide
    const { h } = await open({ body: box(100, 100, 40, 200, `<wps:txbx><w:txbxContent>${para("Sideways text")}</w:txbxContent></wps:txbx>`, 'vert="vert270"') });
    const runs = h.textRuns(0);
    const i = runs.findIndex((r) => r.text === "Sideways text");
    expect(runs[i]!.turn?.deg).toBe(270);
    const [sel] = selectionRects({ page: 0, run: i, offset: 0 }, { page: 0, run: i, offset: "Sideways text".length }, () => runs);
    expect(sel!.rect.h).toBeGreaterThan(sel!.rect.w * 2);
    expect(sel!.rect.x).toBeGreaterThanOrEqual(99);
    expect(sel!.rect.x + sel!.rect.w).toBeLessThanOrEqual(141);
    // A click below where the text starts (it reads upwards from the bottom, 7.2 pt in) lands at its start; one in the
    // the middle of the text (half its length above that start) lands inside it
    expect(positionAt(0, runs, { x: 120, y: 297 })).toEqual({ page: 0, run: i, offset: 0 });
    const mid = positionAt(0, runs, { x: 120, y: 300 - 7.2 - runs[i]!.rect.w / 2 })!;
    expect(mid.offset).toBeGreaterThan(0);
    expect(mid.offset).toBeLessThan("Sideways text".length);
  });
});

describe("word symbol fonts", () => {
  it("[F-WORD-48] maps Wingdings 2/3 and Webdings and text set in a symbol font, drawn with the bundled symbol faces", async () => {
    // w:sym in Wingdings 2 (0x50: check mark), Webdings (0x61: check mark) and a run typed in Wingdings ("J" smiley)
    const body = '<w:p><w:r><w:sym w:font="Wingdings 2" w:char="F050"/><w:sym w:font="Webdings" w:char="F061"/></w:r></w:p>' + para("J", "", '<w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings"/>');
    const { h } = await open({ body });
    const texts = h.textRuns(0).map((r) => r.text);
    // Unicode's tables: Wingdings 2 0x50 is U+1F5F8 (light check mark), Webdings 0x61 is U+2714, Wingdings 0x4A is U+263A
    expect(texts).toContain("\u{1F5F8}\u2714");
    expect(texts).toContain("\u263a");
    // Symbol fonts are mapped, not substituted: no font report for them
    expect(h.warnings.find((w) => w.code === "fonts-substituted")).toBeUndefined();
    // ✔ and ☑ have real glyphs in the bundled Noto Sans Symbols 2 (no lookalike needed)
    const db = new FontDb();
    db.add(PACK);
    const carlito = parseTrueType(PACK.find((f) => f.family === "Carlito" && f.style === "regular")!.bytes);
    for (const cp of [0x2714, 0x2611, 0x1f5f8]) expect(db.glyphFallback(cp, carlito, false, false)!.font.glyphId(cp)).toBeGreaterThan(0);
  });
});
