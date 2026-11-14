// The documents the integration and end-to-end tests open (the library: `make-fixtures.mjs` is the command line). All are created here (no proprietary files): the engine's own test
// builders give the baseline documents, and the builders below add what the scenarios need. Run through vite-node, because the engine
// fixtures are TypeScript, so this file runs through vite-node (see `make-fixtures.mjs`).
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { strToU8, zipSync } from "fflate";
import { docx, pptx, xlsx } from "../../../../packages/engine-ts/test/fixtures/ooxml.js";
import { encryptAgile } from "../../../../packages/engine-ts/test/fixtures/binary.js";
import { buildPdf, simplePdf } from "../../../../packages/engine-ts/test/fixtures/pdf.js";
import { at as figAt, box as figBox, figBytes, figDoc, fig, frame as figFrame, gradient as figGradient, rect as figRect, rgba as figRgba, solid as figSolid, textNode } from "../../../../packages/engine-ts/test/fixtures/design.js";
import { boxed as figmaBox, figZip, oneCanvas, pathBlob, rectPath, solid as figmaSolid } from "../../../../packages/engine-ts/test/fixtures/figma.js";
import { artboard, box, circle, fill, gradient, layer, node, path, poly, rgb, solid, text, vectorBytes, vectorDoc } from "../../../../packages/engine-ts/test/fixtures/vector.js";

/** The password of every protected fixture. */
export const PASSWORD = "DocViewer1";

const XML = '<?xml version="1.0" encoding="UTF-8"?>';
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"';
const NS_S = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"';

/** `<Relationships>` with the given [id, type, target, external?] rows. */
function rels(rows) {
  // One element per row; external targets carry TargetMode="External"
  const items = rows.map(([id, type, target, external]) => `<Relationship Id="${id}" Type="${REL}/${type}" Target="${target}"${external ? ' TargetMode="External"' : ""}/>`);
  return `${XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${items.join("")}</Relationships>`;
}

/** A one-page Word document whose links are every kind core must treat differently: web, mail, script and a local file. */
function linksDocx() {
  // 1. One paragraph with four hyperlinks, each pointing at a relationship of a different scheme
  const link = (rid, label) => `<w:hyperlink r:id="${rid}"><w:r><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr><w:t>${label}</w:t></w:r></w:hyperlink><w:r><w:t xml:space="preserve"> · </w:t></w:r>`;
  const body = `<w:p><w:r><w:t xml:space="preserve">Links: </w:t></w:r>${link("rId10", "web page")}${link("rId11", "mail us")}${link("rId12", "script")}${link("rId13", "local file")}</w:p><w:p><w:r><w:t>The quick brown fox jumps over the lazy dog.</w:t></w:r></w:p>`;
  // 2. A minimal package; the relationships carry the four targets
  return zipSync({
    "[Content_Types].xml": strToU8(`${XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>`),
    "_rels/.rels": strToU8(rels([["rId1", "officeDocument", "word/document.xml"]])),
    "word/_rels/document.xml.rels": strToU8(rels([["rId10", "hyperlink", "https://example.com/guide", true], ["rId11", "hyperlink", "mailto:team@example.com", true], ["rId12", "hyperlink", "javascript:alert(1)", true], ["rId13", "hyperlink", "file:///etc/passwd", true]])),
    "word/document.xml": strToU8(`${XML}<w:document ${NS_W}><w:body>${body}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>`),
  });
}

/** A sheet with 200,000 rows of a label and two numbers: proves that only the visible cells are ever loaded. */
function tallSheet() {
  // 1. The rows as one XML string, then a minimal one-sheet package
  const rows = [];
  for (let r = 1; r <= 200000; r++) rows.push(`<row r="${r}"><c r="A${r}" t="inlineStr"><is><t>Item ${r}</t></is></c><c r="B${r}"><v>${r * 3}</v></c><c r="C${r}"><v>${(r * 7) % 1000}</v></c></row>`);
  // 2. One sheet; the rows hold inline strings and numbers, so there is no shared-string table to load first
  return zipSync({
    "[Content_Types].xml": strToU8(`${XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>`),
    "_rels/.rels": strToU8(rels([["rId1", "officeDocument", "xl/workbook.xml"]])),
    "xl/workbook.xml": strToU8(`${XML}<workbook ${NS_S}><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>`),
    "xl/_rels/workbook.xml.rels": strToU8(rels([["rId1", "worksheet", "worksheets/sheet1.xml"]])),
    "xl/worksheets/sheet1.xml": strToU8(`${XML}<worksheet ${NS_S}><sheetData>${rows.join("")}</sheetData></worksheet>`),
  });
}

/** A five-page field manual: the word "torque" on every page, a two-level outline, and link annotations (web, mail, script, local file). */
function manualPdf() {
  // 1. Page geometry and the text of one page: a heading and four lines that contain the search word
  const titles = ["Introduction", "Scope", "Procedures", "Reference tables", "Appendix"];
  const content = (i) => {
    const lines = [`BT /F2 28 Tf 72 700 Td (${titles[i]}) Tj ET`];
    for (let k = 0; k < 4; k++) lines.push(`BT /F1 12 Tf 72 ${660 - k * 20} Td (Tighten the bolt to the torque value in table ${i + 1}.) Tj ET`);
    // Page 1 only: blue link labels, one per line
    if (i === 0) ["web page", "mail us", "script", "local file"].forEach((label, k) => lines.push(`0 0 1 rg BT /F1 12 Tf 72 ${560 - k * 24} Td (${label}) Tj ET`));
    return lines.join("\n");
  };
  const link = (k, action) => `<< /Type /Annot /Subtype /Link /Rect [72 ${556 - k * 24} 200 ${574 - k * 24}] /Border [0 0 0] /A << ${action} >> >>`;
  // 2. Catalog with an outline, a page tree with shared fonts, the link annotations, and the info dictionary
  const defs = {
    1: "<< /Type /Catalog /Pages 2 0 R /Outlines 30 0 R >>",
    2: "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R 6 0 R 7 0 R] /Count 5 /Resources << /Font << /F1 13 0 R /F2 14 0 R >> >> >>",
    13: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    14: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
    15: link(0, "/S /URI /URI (https://example.com/manual)"),
    16: link(1, "/S /URI /URI (mailto:team@example.com)"),
    17: link(2, "/S /URI /URI (javascript:alert\\(1\\))"),
    18: link(3, "/S /URI /URI (file:///etc/passwd)"),
    30: "<< /Type /Outlines /First 31 0 R /Last 33 0 R /Count 3 >>",
    31: (c) => `<< /Title ${c.text("Introduction")} /Parent 30 0 R /First 32 0 R /Last 32 0 R /Count 1 /Next 33 0 R /Dest [3 0 R /Fit] >>`,
    32: (c) => `<< /Title ${c.text("Scope")} /Parent 31 0 R /Dest [4 0 R /Fit] >>`,
    33: (c) => `<< /Title ${c.text("Procedures")} /Parent 30 0 R /Prev 31 0 R /Dest [5 0 R /Fit] >>`,
    40: (c) => `<< /Title ${c.text("Field manual")} /Author ${c.text("Maintenance team")} >>`,
  };
  // 3. Five pages with their content streams; only the first carries annotations
  for (let i = 0; i < 5; i++) {
    defs[3 + i] = `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents ${8 + i} 0 R${i === 0 ? " /Annots [15 0 R 16 0 R 17 0 R 18 0 R]" : ""} >>`;
    defs[8 + i] = (c) => c.stream("", content(i), true);
  }
  return buildPdf(defs, { root: 1, info: 40 });
}

/** A Figma `.fig` file: the screen "Splash" (300 × 200) with a red square and the word "Hello", and the component "Chip". */
function figmaFile() {
  // 1. Blobs: 0 is a 300 x 200 rectangle, 1 a 40 x 40 one, 2 a glyph box
  const geom = (blob) => [{ windingRule: "NONZERO", commandsBlob: blob }];
  const blobs = [rectPath(300, 200), rectPath(40, 40), pathBlob([[1, 0, 0], [2, 0.5, 0], [2, 0.5, 0.7], [2, 0, 0.7], [0]])];
  const glyphs = [0, 12, 24, 36, 48].map((x, i) => ({ commandsBlob: 2, position: { x, y: 25 }, fontSize: 20, firstCharacter: i }));
  const hello = figmaBox(14, 10, "TEXT", 20, 100, 120, 30, {
    name: "Greeting", fillPaints: [figmaSolid(0, 0, 0)], fontSize: 20, fontName: { family: "Inter", style: "Regular" }, textData: { characters: "Hello" },
    derivedTextData: { glyphs, baselines: [{ position: { x: 0, y: 25 }, width: 60, lineY: 0, lineHeight: 30, firstCharacter: 0, endCharacter: 5 }], logicalIndexToCharacterOffsetMap: [0, 12, 24, 36, 48] },
  });
  // 2. The screen, a red square, the text, and the component the screen could instance
  return figZip(oneCanvas([
    figmaBox(10, 1, "FRAME", 0, 0, 300, 200, { name: "Splash", fillPaints: [figmaSolid(255, 255, 255)], fillGeometry: geom(0) }, "!"),
    figmaBox(11, 10, "ROUNDED_RECTANGLE", 20, 20, 40, 40, { fillPaints: [figmaSolid(255, 0, 0)], fillGeometry: geom(1) }),
    hello,
    figmaBox(40, 1, "SYMBOL", 400, 0, 40, 40, { name: "Chip" }, "\""),
  ], blobs), { name: "Wallet screens" });
}

/** A FigCraft document: two screens, a gradient and some text. */
function designFile() {
  const label = (x, y, w, h, s, size, c = figSolid(255, 255, 255)) => textNode(x, y, w, h, s, size, c);
  // Screen one: a gradient frame with a title, a white card and a red ellipse
  const home = figFrame(0, 0, 390, 844, { name: "Home", clip: true, fills: [figGradient("linear", [[0, figRgba(0, 0, 96)], [1, figRgba(255, 204, 0)]], [0.5, 0], [0.5, 1], [0, 0])] }, [
    label(20, 30, 340, 36, "Trail guide", 28),
    figRect(20, 120, 350, 160, figSolid(255, 255, 255), { name: "Card", corners: { radii: [24, 24, 24, 24], smoothing: 0 } }),
    figBox("ellipse", 30, 310, 100, 100, { fills: [figSolid(255, 0, 0)], start: 0, sweep: Math.PI * 2, inner: 0 }),
  ]);
  // Screen two: a plain frame with a title and an instance of a component that does not exist (the engine must cope with it)
  const detail = figFrame(420, 0, 390, 600, { name: "Detail", fills: [figSolid(240, 240, 240)] }, [
    label(20, 30, 340, 36, "Trail details", 28, figSolid(0, 0, 0)),
    fig("instance", { transform: figAt(20, 100), width: 160, height: 120, component: 99, fills: [figSolid(0, 120, 200)] }, [figRect(10, 10, 40, 40, figSolid(255, 255, 0))]),
  ]);
  return figBytes(figDoc([{ name: "App", background: figRgba(30, 30, 30), children: [home, detail] }], { name: "Trail app" }));
}

/** A VectorCraft poster: two artboards, a gradient sky, a disc and the words "Torque specification". */
function posterVector() {
  // Front artboard: a yellow-to-navy sky, a red disc and the words the search tests look for
  const front = [
    node({ type: "path", path: poly([[0, 0], [600, 0], [600, 800], [0, 800]]) }, [fill(gradient("Linear", [[0, rgb(255, 204, 0)], [1, rgb(0, 0, 96)]], 90))]),
    path(circle(300, 400, 80), [fill(solid(rgb(255, 0, 0)))]),
    text(40, 280, "Torque specification", 36, rgb(255, 255, 255)),
  ];
  // Back artboard: a dark panel with one word
  const back = [box(700, 0, 1500, 600, [fill(solid(rgb(30, 30, 60)))]), text(760, 200, "Reference", 40, rgb(255, 255, 255))];
  return vectorBytes(vectorDoc({ title: "Field poster", artboards: [artboard(0, 0, 600, 800, "Front"), artboard(700, 0, 1500, 600, "Back")], layers: [layer(front), layer(back)] }));
}

/** Writes every fixture into `dir` and returns name → path. */
export function writeFixtures(dir, { big = false } = {}) {
  mkdirSync(dir, { recursive: true });
  const out = {};
  const put = (name, bytes) => { out[name] = join(dir, name); writeFileSync(out[name], bytes); };
  // One document of each kind
  put("sample.docx", docx({ paragraphs: 40 }));
  put("links.docx", linksDocx());
  put("budget.xlsx", xlsx());
  put("deck.pptx", pptx());
  put("manual.pdf", manualPdf());
  put("wallet.fig", figmaFile());
  put("poster.vectorcraft", posterVector());
  put("trail.figcraft", designFile());
  // Password-protected files (Word and PDF share one password)
  put("secret.docx", encryptAgile(docx({ paragraphs: 4 }), PASSWORD));
  put("secret.pdf", simplePdf({ text: "Secret PDF page", encrypt: { kind: "aesv2", user: PASSWORD, owner: "owner-secret" } }));
  // Damaged and mislabelled files: a corrupt package, a PDF with no objects, a workbook saved as .docx (routed by its content), an old binary deck
  put("corrupt.docx", strToU8("this is not a zip file at all, just text"));
  put("broken.pdf", strToU8("%PDF-1.7\nthis file starts like a PDF but holds no objects at all\n"));
  put("renamed.docx", xlsx());
  put("old.ppt", Uint8Array.from([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1, ...new Array(600).fill(0)]));
  // Text-like formats: VS Code's text editor stays their default
  put("notes.md", strToU8("# Project\n\nSome **bold** text and a list:\n\n- one\n- two\n\n## Details\n\nMore text about the torque value.\n"));
  put("data.csv", strToU8("Name,Amount,Date\nAlpha,10,2026-01-01\nBeta,20,2026-02-01\nGamma,30,2026-03-01\n"));
  put("memo.txt", strToU8("First line of a plain text file.\nSecond line.\n\nA new paragraph after a blank line.\n"));
  // The large documents of the performance run: about ninety pages, and a sheet of 200,000 rows
  if (big) {
    put("long.docx", docx({ paragraphs: 1500 }));
    put("tall.xlsx", tallSheet());
  }
  return out;
}


/** Crafted documents that probe the engine's limits (convention §11.2): none may block VS Code, each ends in a typed error or a best-effort result. */
export function writeHostileFixtures(dir) {
  mkdirSync(dir, { recursive: true });
  const out = {};
  const put = (name, bytes) => { out[name] = join(dir, name); writeFileSync(out[name], bytes); };
  const OK_TYPES = `${XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>`;
  const word = (body) => zipSync({ "[Content_Types].xml": strToU8(OK_TYPES), "_rels/.rels": strToU8(rels([["rId1", "officeDocument", "word/document.xml"]])), "word/document.xml": strToU8(body) });
  // 1. A zip bomb: a 96 MiB part of zeros compresses to about 100 KB
  put("bomb.docx", zipSync({ "[Content_Types].xml": strToU8(OK_TYPES), "_rels/.rels": strToU8(rels([["rId1", "officeDocument", "word/document.xml"]])), "word/document.xml": new Uint8Array(96 * 1024 * 1024) }));
  // 2. XML nested a hundred thousand deep
  put("deep.docx", word(`${XML}<w:document ${NS_W}><w:body>${"<w:p>".repeat(100000)}`));
  // 3. An entity bomb in a DOCTYPE
  put("entities.docx", word(`${XML}<!DOCTYPE w:document [<!ENTITY a "AAAAAAAAAAAAAAAAAAAA"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;">]><w:document ${NS_W}><w:body><w:p><w:r><w:t>&c;</w:t></w:r></w:p></w:body></w:document>`));
  // 4. A zip with twenty thousand entries
  const many = { "[Content_Types].xml": strToU8(OK_TYPES), "_rels/.rels": strToU8(rels([["rId1", "officeDocument", "word/document.xml"]])), "word/document.xml": strToU8(`${XML}<w:document ${NS_W}><w:body><w:p><w:r><w:t>many</w:t></w:r></w:p></w:body></w:document>`) };
  for (let i = 0; i < 20000; i++) many[`junk/${i}.xml`] = strToU8("<a/>");
  put("manyparts.docx", zipSync(many));
  // 5. A relationship that climbs out of the package
  put("traversal.docx", zipSync({ "[Content_Types].xml": strToU8(OK_TYPES), "_rels/.rels": strToU8(rels([["rId1", "officeDocument", "../../../etc/passwd"]])), "word/document.xml": strToU8(`${XML}<w:document ${NS_W}><w:body/></w:document>`) }));
  // 6. A sheet cell far past the grid
  put("hugegrid.xlsx", zipSync({
    "[Content_Types].xml": strToU8(`${XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>`),
    "_rels/.rels": strToU8(rels([["rId1", "officeDocument", "xl/workbook.xml"]])),
    "xl/workbook.xml": strToU8(`${XML}<workbook ${NS_S}><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>`),
    "xl/_rels/workbook.xml.rels": strToU8(rels([["rId1", "worksheet", "worksheets/sheet1.xml"]])),
    "xl/worksheets/sheet1.xml": strToU8(`${XML}<worksheet ${NS_S}><sheetData><row r="9999999"><c r="XFD9999999"><v>1</v></c></row><row r="1"><c r="ZZZZ1"><v>2</v></c></row></sheetData></worksheet>`),
  }));
  // 7. A PDF whose page tree contains itself
  put("loop.pdf", buildPdf({ 1: "<< /Type /Catalog /Pages 2 0 R >>", 2: "<< /Type /Pages /Kids [2 0 R 3 0 R] /Count 9999999 >>", 3: "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 99999999 99999999] >>" }, { root: 1 }));
  // 8. Random bytes under a document name, an empty file, and a truncated real document
  const noise = new Uint8Array(200000);
  for (let i = 0; i < noise.length; i++) noise[i] = (i * 2654435761) >>> 24;
  put("noise.fig", noise);
  put("empty.docx", new Uint8Array(0));
  put("cut.docx", docx({ paragraphs: 5 }).slice(0, 700));
  return out;
}
