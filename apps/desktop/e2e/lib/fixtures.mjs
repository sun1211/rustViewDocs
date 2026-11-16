// The documents the end-to-end tests open. All are created here (no proprietary files): the engine's own OOXML test
// builders give the baseline documents, and the builders below add what the scenarios need (headings and links,
// comments, notes, odd file names). Run through vite-node because the engine fixtures are TypeScript.
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { strFromU8, strToU8, unzipSync, zipSync } from "fflate";
import { docx, docxFeatures, pptx, xlsx, xlsxFeatures } from "../../../../packages/engine-ts/test/fixtures/ooxml.js";
import { photoDeck, photoDocx, scanPdf } from "../../../../packages/engine-ts/test/fixtures/photos.js";
import { encryptAgile } from "../../../../packages/engine-ts/test/fixtures/binary.js";
import { buildPdf, simplePdf } from "../../../../packages/engine-ts/test/fixtures/pdf.js";
import { at as figAt, box as figBox, dropShadow, figBytes, figDoc, fig, frame as figFrame, gradient as figGradient, rect as figRect, rgba as figRgba, solid as figSolid, strokeOf, textNode } from "../../../../packages/engine-ts/test/fixtures/design.js";
import { boxed as figmaBox, figZip, g as figmaGuid, oneCanvas, pathBlob, rectPath, solid as figmaSolid } from "../../../../packages/engine-ts/test/fixtures/figma.js";
import { artboard, box, circle, clipGroup, effect, fill, gradient, layer, node, path, png, b64, poly, red, rgb, solid, stroke, text, vectorBytes, vectorDoc } from "../../../../packages/engine-ts/test/fixtures/vector.js";

const XML = '<?xml version="1.0" encoding="UTF-8"?>';
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"';
const NS_S = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"';

/** `<Relationships>` with the given [id, type, target, external?] rows. */
function rels(rows) {
  const items = rows.map(([id, type, target, external]) => `<Relationship Id="${id}" Type="${REL}/${type}" Target="${target}"${external ? ' TargetMode="External"' : ""}/>`);
  return `${XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${items.join("")}</Relationships>`;
}

/** Escapes text for XML. */
const esc = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

// ---- Word ------------------------------------------------------------------------------------------------------

/** A guide with a three-level outline, links of every kind, many pages, a bookmark target and a landscape last section. */
function guide() {
  // 1. Small builders: paragraphs, headings that can start a page, filler text and hyperlinks
  const p = (text, style = "") => `<w:p>${style ? `<w:pPr><w:pStyle w:val="${style}"/></w:pPr>` : ""}<w:r><w:t xml:space="preserve">${esc(text)}</w:t></w:r></w:p>`;
  const heading = (text, level, pageBreak) => `<w:p><w:pPr><w:pStyle w:val="Heading${level}"/>${pageBreak ? "<w:pageBreakBefore/>" : ""}</w:pPr><w:r><w:t>${esc(text)}</w:t></w:r></w:p>`;
  const filler = (n, tag) => Array.from({ length: n }, (_, i) => p(`${tag} paragraph ${i + 1}: the quick brown fox jumps over the lazy dog while the committee reviews the budget forecast.`)).join("");
  const link = (rid, text) => `<w:hyperlink r:id="${rid}"><w:r><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr><w:t>${esc(text)}</w:t></w:r></w:hyperlink>`;
  const links = `<w:p><w:r><w:t xml:space="preserve">Links: </w:t></w:r>${link("rId10", "web page")}<w:r><w:t xml:space="preserve"> · </w:t></w:r>${link("rId11", "mail us")}<w:r><w:t xml:space="preserve"> · </w:t></w:r>${link("rId12", "script")}<w:r><w:t xml:space="preserve"> · </w:t></w:r>${link("rId13", "local file")}<w:r><w:t xml:space="preserve"> · </w:t></w:r><w:hyperlink w:anchor="appendix"><w:r><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr><w:t>jump to appendix</w:t></w:r></w:hyperlink></w:p>`;
  // 2. The body: three outline levels with page breaks (many pages), a portrait section that ends, then a landscape one
  const body = [
    heading("Introduction", 1, false), links, heading("Purpose", 2, false), filler(8, "Purpose"), heading("Scope", 2, false), filler(6, "Scope"),
    heading("Limits", 3, false), filler(10, "Limits"),
    heading("Method", 1, true), filler(25, "Method"),
    heading("Results", 1, true), heading("Summary", 2, false), filler(25, "Results"),
    heading("Discussion", 1, true), filler(25, "Discussion"),
    // The portrait section ends here; the rest is landscape
    `<w:p><w:pPr><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:pPr></w:p>`,
    `<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:bookmarkStart w:id="1" w:name="appendix"/><w:r><w:t>Appendix</w:t></w:r><w:bookmarkEnd w:id="1"/></w:p>`, filler(6, "Appendix"),
    `<w:sectPr><w:pgSz w:w="15840" w:h="12240" w:orient="landscape"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>`,
  ].join("");
  // 3. Heading styles with outline levels, so the outline sidebar has a tree
  const heads = [["Heading1", "heading 1", 0, 36], ["Heading2", "heading 2", 1, 30], ["Heading3", "heading 3", 2, 26]];
  const styles = `${XML}<w:styles ${NS_W}>${heads.map(([id, name, lvl, sz]) => `<w:style w:type="paragraph" w:styleId="${id}"><w:name w:val="${name}"/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="120"/><w:outlineLvl w:val="${lvl}"/></w:pPr><w:rPr><w:b/><w:sz w:val="${sz}"/></w:rPr></w:style>`).join("")}</w:styles>`;
  // 4. Package the parts; the relationships carry the four kinds of external link
  return zipSync({
    "[Content_Types].xml": strToU8(`${XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>`),
    "_rels/.rels": strToU8(rels([["rId1", "officeDocument", "word/document.xml"]])),
    "word/_rels/document.xml.rels": strToU8(rels([["rId2", "styles", "styles.xml"], ["rId10", "hyperlink", "https://example.com/guide", true], ["rId11", "hyperlink", "mailto:team@example.com", true], ["rId12", "hyperlink", "javascript:alert(1)", true], ["rId13", "hyperlink", "file:///etc/passwd", true]])),
    "word/styles.xml": strToU8(styles),
    "word/document.xml": strToU8(`${XML}<w:document ${NS_W}><w:body>${body}</w:body></w:document>`),
  });
}

// ---- Excel -----------------------------------------------------------------------------------------------------

/** A sales workbook: frozen header, formats, formulas with cached values, a comment, two links and a hidden sheet. */
function budget() {
  // 1. A header row and 80 data rows: text, four quarters and a SUM with its cached value
  const regions = ["North", "South", "East", "West"];
  const header = ["Region", "Product", "Q1", "Q2", "Q3", "Q4", "Total"];
  const cols = "ABCDEFG";
  const rows = [`<row r="1">${header.map((h, c) => `<c r="${cols[c]}1" s="1" t="inlineStr"><is><t>${h}</t></is></c>`).join("")}</row>`];
  for (let r = 2; r <= 81; r++) {
    const q = [0, 1, 2, 3].map((i) => 1000 + ((r * 37 + i * 91) % 900) + i * 50);
    const cells = [
      `<c r="A${r}" t="inlineStr"><is><t>${regions[r % 4]}</t></is></c>`,
      `<c r="B${r}" t="inlineStr"><is><t>Product ${String.fromCharCode(65 + (r % 6))}</t></is></c>`,
      ...q.map((v, i) => `<c r="${cols[2 + i]}${r}" s="2"><v>${v}</v></c>`),
      `<c r="G${r}" s="3"><f>SUM(C${r}:F${r})</f><v>${q.reduce((a, b) => a + b, 0)}</v></c>`,
    ];
    rows.push(`<row r="${r}">${cells.join("")}</row>`);
  }
  // 2. Sheet 1 freezes the header, sets the column widths and links one cell inside the workbook and one outside
  const sheet1 = `${XML}<worksheet ${NS_S}><sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews><sheetFormatPr defaultRowHeight="15"/><cols><col min="1" max="2" width="14" customWidth="1"/><col min="3" max="7" width="12" customWidth="1"/></cols><sheetData>${rows.join("")}</sheetData><hyperlinks><hyperlink ref="B2" location="Notes!A2"/><hyperlink ref="A3" r:id="rId5"/></hyperlinks></worksheet>`;
  // 3. A visible Notes sheet and a hidden Archive sheet
  const sheet2 = `${XML}<worksheet ${NS_S}><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Notes</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>Figures are in US dollars.</t></is></c></row></sheetData></worksheet>`;
  const sheet3 = `${XML}<worksheet ${NS_S}><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Archived figures</t></is></c></row></sheetData></worksheet>`;
  // 4. Styles: a bold white-on-blue header, thousands separators and a dollar format for the totals
  const styles = `${XML}<styleSheet ${NS_S}><numFmts count="1"><numFmt numFmtId="164" formatCode="&quot;$&quot;#,##0"/></numFmts><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><color rgb="FFFFFFFF"/><name val="Calibri"/></font></fonts><fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FF1A73E8"/></patternFill></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="4"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="2" borderId="0" xfId="0" applyFont="1" applyFill="1"/><xf numFmtId="3" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/><xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/></cellXfs></styleSheet>`;
  const comments = `${XML}<comments ${NS_S}><authors><author>Finance</author></authors><commentList><comment ref="C2" authorId="0"><text><r><t>Includes the January correction</t></r></text></comment></commentList></comments>`;
  // 5. Package the workbook, its relationships, the sheets, the styles and the comment on C2
  return zipSync({
    "[Content_Types].xml": strToU8(`${XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>${[1, 2, 3].map((n) => `<Override PartName="/xl/worksheets/sheet${n}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>`).join("")}<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/xl/comments1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml"/></Types>`),
    "_rels/.rels": strToU8(rels([["rId1", "officeDocument", "xl/workbook.xml"]])),
    "xl/workbook.xml": strToU8(`${XML}<workbook ${NS_S}><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/><sheet name="Notes" sheetId="2" r:id="rId2"/><sheet name="Archive" sheetId="3" state="hidden" r:id="rId3"/></sheets></workbook>`),
    "xl/_rels/workbook.xml.rels": strToU8(rels([["rId1", "worksheet", "worksheets/sheet1.xml"], ["rId2", "worksheet", "worksheets/sheet2.xml"], ["rId3", "worksheet", "worksheets/sheet3.xml"], ["rId4", "styles", "styles.xml"]])),
    "xl/worksheets/_rels/sheet1.xml.rels": strToU8(rels([["rId5", "hyperlink", "https://example.com/budget", true], ["rId6", "comments", "../comments1.xml"]])),
    "xl/worksheets/sheet1.xml": strToU8(sheet1),
    "xl/worksheets/sheet2.xml": strToU8(sheet2),
    "xl/worksheets/sheet3.xml": strToU8(sheet3),
    "xl/styles.xml": strToU8(styles),
    "xl/comments1.xml": strToU8(comments),
  });
}

/** A workbook whose formula cell stores an out-of-date result (999 for =A1*2 with A1 = 5), to show what recalculation changes. */
function stale() {
  // 1. A1 holds 5 and B1 is =A1*2 with a stored result of 999, which is out of date
  const sheet = `${XML}<worksheet ${NS_S}><sheetData><row r="1"><c r="A1"><v>5</v></c><c r="B1"><f>A1*2</f><v>999</v></c></row></sheetData></worksheet>`;
  // 2. A minimal one-sheet package
  return zipSync({
    "[Content_Types].xml": strToU8(`${XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>`),
    "_rels/.rels": strToU8(rels([["rId1", "officeDocument", "xl/workbook.xml"]])),
    "xl/workbook.xml": strToU8(`${XML}<workbook ${NS_S}><sheets><sheet name="Stale" sheetId="1" r:id="rId1"/></sheets></workbook>`),
    "xl/_rels/workbook.xml.rels": strToU8(rels([["rId1", "worksheet", "worksheets/sheet1.xml"]])),
    "xl/worksheets/sheet1.xml": strToU8(sheet),
  });
}

/** Text far wider than the formula bar: a long sentence, a long formula and a three-line cell, each ending in a marker to look for. */
const LONG_TEXT_END = "END-OF-TEXT";
const LONG_FORMULA_END = "END-OF-FORMULA";
function longText() {
  // 1. A1: 14 repeats of a sentence (about 630 characters) and a marker at the very end
  const sentence = "The quick brown fox jumps over the lazy dog. ";
  const long = `${sentence.repeat(14)}${LONG_TEXT_END}`;
  // 2. A2: a formula with a long string literal; its stored result is the same literal
  const literal = `${sentence.repeat(6)}${LONG_FORMULA_END}`;
  // 3. A3: three lines in one cell (Alt+Enter in Excel), kept as real line breaks
  const sheet = `${XML}<worksheet ${NS_S}><sheetData>`
    + `<row r="1"><c r="A1" t="inlineStr"><is><t>${long}</t></is></c></row>`
    + `<row r="2"><c r="A2" t="str"><f>IF(TRUE,"${literal}","")</f><v>${literal}</v></c></row>`
    + `<row r="3"><c r="A3" t="inlineStr"><is><t xml:space="preserve">first line\nsecond line\nthird line</t></is></c></row>`
    + `</sheetData></worksheet>`;
  // 4. A minimal one-sheet package
  return zipSync({
    "[Content_Types].xml": strToU8(`${XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>`),
    "_rels/.rels": strToU8(rels([["rId1", "officeDocument", "xl/workbook.xml"]])),
    "xl/workbook.xml": strToU8(`${XML}<workbook ${NS_S}><sheets><sheet name="Long" sheetId="1" r:id="rId1"/></sheets></workbook>`),
    "xl/_rels/workbook.xml.rels": strToU8(rels([["rId1", "worksheet", "worksheets/sheet1.xml"]])),
    "xl/worksheets/sheet1.xml": strToU8(sheet),
  });
}

/** A sheet with 200,000 rows of a label and two numbers: proves that only the visible cells are ever loaded. */
function tall() {
  // 1. 200,000 rows of a label and two numbers, written as one XML string
  const rows = [];
  for (let r = 1; r <= 200000; r++) rows.push(`<row r="${r}"><c r="A${r}" t="inlineStr"><is><t>Item ${r}</t></is></c><c r="B${r}"><v>${r * 3}</v></c><c r="C${r}"><v>${(r * 7) % 1000}</v></c></row>`);
  // 2. A minimal one-sheet package
  return zipSync({
    "[Content_Types].xml": strToU8(`${XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>`),
    "_rels/.rels": strToU8(rels([["rId1", "officeDocument", "xl/workbook.xml"]])),
    "xl/workbook.xml": strToU8(`${XML}<workbook ${NS_S}><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>`),
    "xl/_rels/workbook.xml.rels": strToU8(rels([["rId1", "worksheet", "worksheets/sheet1.xml"]])),
    "xl/worksheets/sheet1.xml": strToU8(`${XML}<worksheet ${NS_S}><sheetData>${rows.join("")}</sheetData></worksheet>`),
  });
}

// ---- PowerPoint ------------------------------------------------------------------------------------------------

/** The engine's three-slide deck (one hidden, a transition, click animations) with speaker notes on slides 1 and 3. */
function deckWithNotes() {
  // 1. Start from the engine's own test deck
  const files = unzipSync(pptx());
  const notes = (text) => `${XML}<p:notes xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="${REL}" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="Notes"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>${esc(text)}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>`;
  const addNotes = (slideNumber, text) => {
    // 1. Link the slide to its notes part
    const relsPath = `ppt/slides/_rels/slide${slideNumber}.xml.rels`;
    const current = strFromU8(files[relsPath] ?? strToU8(rels([])));
    files[relsPath] = strToU8(current.replace("</Relationships>", `<Relationship Id="rId77" Type="${REL}/notesSlide" Target="../notesSlides/notesSlide${slideNumber}.xml"/></Relationships>`));
    // 2. Add the notes part itself
    files[`ppt/notesSlides/notesSlide${slideNumber}.xml`] = strToU8(notes(text));
    // 3. Declare the content type of the notes part
    const ct = strFromU8(files["[Content_Types].xml"]);
    files["[Content_Types].xml"] = strToU8(ct.replace("</Types>", `<Override PartName="/ppt/notesSlides/notesSlide${slideNumber}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"/></Types>`));
  };
  // 2. Notes on slides 1 and 3 only; slide 2 has none
  addNotes(1, "Open with the customer problem, then show the demo. Keep this slide under two minutes.");
  addNotes(3, "The chart shows the quarterly trend; mention the table first.");
  // 3. Repack the changed parts
  return zipSync(files);
}

// ---- PDF -------------------------------------------------------------------------------------------------------

/**
 * A five-page field manual: Helvetica text (the word "torque" four times on every page, so find has a known count), a red
 * square on page 1, a landscape fourth page, a two-level outline whose last entry uses a named destination, and on page 1
 * five link annotations (web, mail, script, local file, jump to the appendix) plus a script action that must be ignored.
 */
/**
 * A Figma `.fig` file: the screen "Splash" (300 × 200) holds a red square, two instances of the component "Chip" (one with its fill overridden to blue, one with its
 * square hidden through a component property) and the word "Hello" with the glyph layout the editor stores; "Chip" (40 × 40, a green square) is the second screen.
 */
function figmaFile() {
  const geom = (blob) => [{ windingRule: "NONZERO", commandsBlob: blob }];
  // Blobs: 0 is a 300 x 200 rectangle, 1 a 40 x 40 one, 2 a glyph (a box 0.5 em wide and 0.7 em tall)
  const blobs = [rectPath(300, 200), rectPath(40, 40), pathBlob([[1, 0, 0], [2, 0.5, 0], [2, 0.5, 0.7], [2, 0, 0.7], [0]])];
  const square = (id, parent, x, y, c, extra = {}) => figmaBox(id, parent, "ROUNDED_RECTANGLE", x, y, 40, 40, { fillPaints: [c], fillGeometry: geom(1), ...extra });
  // Five glyphs, one per letter, 12 points apart on the baseline
  const glyphs = [0, 12, 24, 36, 48].map((x, i) => ({ commandsBlob: 2, position: { x, y: 25 }, fontSize: 20, firstCharacter: i }));
  const hello = figmaBox(14, 10, "TEXT", 20, 100, 120, 30, {
    name: "Greeting", fillPaints: [figmaSolid(0, 0, 0)], fontSize: 20, fontName: { family: "Inter", style: "Regular" }, textData: { characters: "Hello" },
    derivedTextData: { glyphs, baselines: [{ position: { x: 0, y: 25 }, width: 60, lineY: 0, lineHeight: 30, firstCharacter: 0, endCharacter: 5 }], logicalIndexToCharacterOffsetMap: [0, 12, 24, 36, 48] },
  });
  // An instance of the component at x
  const chip = (id, x, extra) => figmaBox(id, 10, "INSTANCE", x, 20, 40, 40, { symbolData: { symbolID: figmaGuid(40), ...extra.symbol }, ...extra.node });
  return figZip(oneCanvas([
    figmaBox(10, 1, "FRAME", 0, 0, 300, 200, { name: "Splash", fillPaints: [figmaSolid(255, 255, 255)], fillGeometry: geom(0) }, "!"),
    square(11, 10, 20, 20, figmaSolid(255, 0, 0)),
    chip(12, 100, { symbol: { symbolOverrides: [{ guidPath: { guids: [figmaGuid(41)] }, fillPaints: [figmaSolid(0, 0, 255)] }] }, node: {} }),
    chip(13, 160, { symbol: {}, node: { componentPropAssignments: [{ defID: figmaGuid(500), value: { boolValue: false } }] } }),
    hello,
    figmaBox(40, 1, "SYMBOL", 400, 0, 40, 40, { name: "Chip" }, "\""),
    square(41, 40, 0, 0, figmaSolid(0, 255, 0), { componentPropRefs: [{ defID: figmaGuid(500), componentPropNodeField: "VISIBLE" }] }),
  ], blobs), { name: "Wallet screens" });
}

/**
 * The design file used by the end-to-end suite: document page "Specs" holds "Wide" (800 × 300) and page "App" holds the screens "Home" (390 × 844: a gradient, a card with a drop shadow, an ellipse, a donut,
 * an inside stroke, a subtracted boolean, a frosted panel over stripes, text) and "Detail" (390 × 600 with an instance and text). The tall screens come last: the viewer scrolls to the top of a short last page only when it can.
 */
function designFile() {
  const text = (x, y, w, h, s, size, c = figSolid(255, 255, 255)) => textNode(x, y, w, h, s, size, c);
  // Prepare home
  const home = figFrame(0, 0, 390, 844, { name: "Home", clip: true, fills: [figGradient("linear", [[0, figRgba(0, 0, 96)], [1, figRgba(255, 204, 0)]], [0.5, 0], [0.5, 1], [0, 0])] }, [
    text(20, 30, 340, 36, "Trail guide", 28),
    text(20, 76, 340, 24, "Find the trail head", 18),
    figRect(20, 120, 350, 160, figSolid(255, 255, 255), { name: "Card", corners: { radii: [24, 24, 24, 24], smoothing: 0 }, effects: [dropShadow(figRgba(0, 0, 0, 0.5), 0, 14, 24)] }),
    figBox("ellipse", 30, 310, 100, 100, { fills: [figSolid(255, 0, 0)], start: 0, sweep: Math.PI * 2, inner: 0 }),
    figBox("ellipse", 150, 310, 100, 100, { fills: [figSolid(0, 160, 0)], start: 0, sweep: Math.PI * 2, inner: 0.5 }),
    figBox("rectangle", 270, 310, 100, 100, { strokes: [figSolid(0, 0, 0)], stroke: strokeOf(10, "inside") }),
    figBox("booleanOp", 30, 440, 100, 100, { op: "subtract", fills: [figSolid(255, 0, 255)] }, [figRect(0, 0, 60, 60, figSolid(0, 0, 0)), figRect(30, 30, 60, 60, figSolid(0, 0, 0))]),
    figRect(0, 580, 195, 80, figSolid(255, 0, 0), { name: "Left stripe" }),
    figRect(195, 580, 195, 80, figSolid(0, 0, 255), { name: "Right stripe" }),
    figRect(60, 580, 270, 80, figSolid(255, 255, 255, 0.1), { name: "Frost", effects: [{ type: "backgroundBlur", radius: 40, blur_type: "uniform", visible: true }] }),
  ]);
  // Prepare detail
  const detail = figFrame(420, 0, 390, 600, { name: "Detail", fills: [figSolid(240, 240, 240)] }, [
    text(20, 30, 340, 36, "Trail details", 28, figSolid(0, 0, 0)),
    fig("instance", { transform: figAt(20, 100), width: 160, height: 120, component: 99, fills: [figSolid(0, 120, 200)] }, [figRect(10, 10, 40, 40, figSolid(255, 255, 0))]),
  ]);
  // Prepare wide
  const wide = figFrame(0, 0, 800, 300, { name: "Wide", fills: [figSolid(30, 30, 60)] }, [text(40, 40, 400, 40, "Reference", 32)]);
  return figBytes(figDoc([{ name: "Specs", background: figRgba(255, 255, 255), children: [wide] }, { name: "App", background: figRgba(30, 30, 30), children: [home, detail] }], { name: "Trail app" }));
}

/**
 * The vector poster used by the end-to-end suite: three artboards ("Front" 600 × 800, "Back" 800 × 600, "Notes" 400 × 400). Front has a
 * gradient sky, a red disc, a clipped panel, an outer glow, a multiply blend and text ("Torque specification" three times); Back has a
 * radial repeat of squares, a flag envelope, a blend of two keys and an embedded image; Notes has one word ("Reference") and a dashed frame.
 */
function posterVector() {
  const quad = png(2, 2, (x, y) => (y === 0 ? (x === 0 ? [255, 0, 0, 255] : [0, 255, 0, 255]) : x === 0 ? [0, 0, 255, 255] : [255, 255, 255, 255]));
  // Prepare blue
  const blue = fill(solid(rgb(0, 0, 255)));
  const front = [
    // Sky: yellow at the bottom, navy at the top (angle 90 runs upward); a red disc; a green panel clipped to a circle
    node({ type: "path", path: poly([[0, 0], [600, 0], [600, 800], [0, 800]]) }, [fill(gradient("Linear", [[0, rgb(255, 204, 0)], [1, rgb(0, 0, 96)]], 90))]),
    path(circle(300, 400, 80), [fill(solid(rgb(255, 0, 0)))]),
    clipGroup(path(circle(100, 650, 50), []), [box(0, 600, 200, 700, [fill(solid(rgb(0, 200, 0)))])]),
    // A white square with a magenta outer glow, a yellow rectangle under a cyan multiply rectangle
    box(450, 100, 530, 180, [fill(solid(rgb(255, 255, 255)))], { appearance: { items: [fill(solid(rgb(255, 255, 255)))], effects: [effect("stylize.outerGlow", { blur: 20, opacity: 100, mode: "normal", color: "#ff00ff" })] } }),
    box(40, 40, 240, 140, [fill(solid(rgb(255, 255, 0)))]),
    box(120, 80, 320, 180, [fill(solid(rgb(0, 255, 255)))], { blend: "Multiply" }),
    text(40, 280, "Torque specification", 36, rgb(255, 255, 255)),
    text(40, 340, "Check the torque value twice", 24, rgb(255, 255, 255)),
    text(40, 380, "Torque is in newton metres", 24, rgb(255, 255, 255)),
  ];
  // Prepare back
  const back = [
    box(0, 0, 800, 600, [fill(solid(rgb(30, 30, 60)))]),
    node({ type: "repeat", kind: { type: "radial", instances: 6, radius: 120, center: [200, 300], startAngle: 0, endAngle: 360 }, source: [box(180, 160, 220, 200, [fill(solid(rgb(255, 128, 0)))])] }),
    node({ type: "envelope", content: [box(440, 80, 760, 160, [fill(solid(rgb(0, 255, 0)))])], kind: { type: "warp", style: "flag", bend: 100, h: 0, v: 0, horizontal: true }, fidelity: 50 }),
    node({ type: "blend", children: [box(440, 300, 480, 340, [fill(solid(rgb(255, 0, 0)))]), box(700, 300, 740, 340, [blue])], spec: { spacing: { steps: 4 } } }),
    node({ type: "image", key: "pic", width: 2, height: 2, xf: [50, 0, 0, 50, 460, 420] }),
  ];
  const notes = [
    box(20, 20, 380, 380, [stroke(solid(rgb(0, 0, 0)), 4, { dash: { pattern: [12, 8], offset: 0 } })]),
    text(60, 200, "Reference", 40, rgb(0, 0, 0)),
  ];
  return vectorBytes(vectorDoc({
    title: "Field poster",
    artboards: [artboard(0, 0, 600, 800, "Front"), artboard(700, 0, 1500, 600, "Back"), artboard(1600, 0, 2000, 400, "Notes")],
    layers: [layer(front), layer(back.map((n) => shiftNode(n, 700))), layer(notes.map((n) => shiftNode(n, 1600)))],
    images: { pic: { mime: "image/png", data: b64(quad) } },
  }));
}

/** The node with its coordinates moved right by `dx` (artboards sit side by side in the document: Back at x = 700, Notes at 1600). */
function shiftNode(n, dx) {
  // Shift every point, handle, matrix translation and centre in the plain JSON object
  const move = (v) => {
    if (Array.isArray(v)) return v.map(move);
    // Handle the special case first
    if (v && typeof v === "object") {
      const out = {};
      for (const [k, x] of Object.entries(v)) {
        if (k === "p" || k === "in" || k === "out") out[k] = [x[0] + dx, x[1]];
        else if (k === "xf" && Array.isArray(x) && x.length === 6) out[k] = [x[0], x[1], x[2], x[3], x[4] + dx, x[5]];
        else if (k === "center" && Array.isArray(x)) out[k] = [x[0] + dx, x[1]];
        else out[k] = move(x);
      }
      return out;
    }
    // The result of the steps above
    return v;
  };
  // The result of the steps above
  return move(n);
}

function manualPdf() {
  // 1. Page geometry: four portrait Letter pages and one landscape page (the fourth)
  const titles = ["Introduction", "Scope", "Procedures", "Reference tables", "Appendix"];
  const size = (i) => (i === 3 ? [792, 612] : [612, 792]);
  // 2. Content of one page: a bold heading, four body lines with "torque", and on page 1 the link labels and the red square
  const content = (i) => {
    // The page height places everything from the top edge down (PDF y runs upwards)
    const [, h] = size(i);
    const lines = [`BT /F2 28 Tf 72 ${h - 92} Td (${titles[i]}) Tj ET`];
    for (let k = 0; k < 4; k++) lines.push(`BT /F1 12 Tf 72 ${h - 132 - k * 20} Td (Tighten the bolt to the torque value in table ${i + 1}.) Tj ET`);
    // Page 1 only: blue link labels, one per line, and a red square for the colour check
    if (i === 0) {
      ["web page", "mail us", "script", "local file", "jump to appendix"].forEach((label, k) => lines.push(`0 0 1 rg BT /F1 12 Tf 72 ${560 - k * 24} Td (${label}) Tj ET`));
      lines.push("1 0 0 rg 400 560 100 60 re f");
    }
    return lines.join("\n");
  };
  // 3. A link annotation over the label on line `k` with the given action dictionary
  const link = (k, action) => `<< /Type /Annot /Subtype /Link /Rect [72 ${556 - k * 24} 200 ${574 - k * 24}] /Border [0 0 0] /A << ${action} >> >>`;
  // 4. The objects: catalog (outline and a name tree), page tree with inherited fonts, pages, contents, fonts, links, outline, info
  const defs = {
    1: "<< /Type /Catalog /Pages 2 0 R /Outlines 30 0 R /Names << /Dests << /Names [(appendix) [7 0 R /XYZ 0 792 0]] >> >> >>",
    2: "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R 6 0 R 7 0 R] /Count 5 /Resources << /Font << /F1 13 0 R /F2 14 0 R >> >> >>",
    13: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    14: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
    15: link(0, "/S /URI /URI (https://example.com/manual)"),
    16: link(1, "/S /URI /URI (mailto:team@example.com)"),
    17: link(2, "/S /URI /URI (javascript:alert\\(1\\))"),
    18: link(3, "/S /URI /URI (file:///etc/passwd)"),
    19: link(4, "/S /GoTo /D (appendix)"),
    // A document script is never run and never becomes a link
    20: "<< /Type /Annot /Subtype /Link /Rect [300 300 400 330] /A << /S /JavaScript /JS (app.alert\\(1\\)) >> >>",
    // The outline: Introduction (with Scope inside), Procedures, and Appendix by name
    30: "<< /Type /Outlines /First 31 0 R /Last 34 0 R /Count 4 >>",
    31: (c) => `<< /Title ${c.text("Introduction")} /Parent 30 0 R /First 32 0 R /Last 32 0 R /Count 1 /Next 33 0 R /Dest [3 0 R /Fit] >>`,
    32: (c) => `<< /Title ${c.text("Scope")} /Parent 31 0 R /Dest [4 0 R /Fit] >>`,
    33: (c) => `<< /Title ${c.text("Procedures")} /Parent 30 0 R /Prev 31 0 R /Next 34 0 R /Dest [5 0 R /Fit] >>`,
    34: (c) => `<< /Title ${c.text("Appendix")} /Parent 30 0 R /Prev 33 0 R /Dest (appendix) >>`,
    40: (c) => `<< /Title ${c.text("Field manual")} /Author ${c.text("Maintenance team")} >>`,
  };
  // 5. Five pages with their content streams; only the first carries annotations
  for (let i = 0; i < 5; i++) {
    const [w, h] = size(i);
    defs[3 + i] = `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${w} ${h}] /Contents ${8 + i} 0 R${i === 0 ? " /Annots [15 0 R 16 0 R 17 0 R 18 0 R 19 0 R 20 0 R]" : ""} >>`;
    defs[8 + i] = (c) => c.stream("", content(i), true);
  }
  return buildPdf(defs, { root: 1, info: 40 });
}

// ---- Other formats and damaged files ---------------------------------------------------------------------------

/** Writes every fixture into `dir` and returns name → path. */
export function writeFixtures(dir) {
  const out = {};
  const put = (key, name, bytes) => { out[key] = join(dir, name); writeFileSync(out[key], bytes); };
  put("report", "Quarterly report.docx", docx({ paragraphs: 120 }));
  put("features", "Review draft.docx", docxFeatures());
  // Photo documents (performance round 3): pictures drawn reduced (thumbnails), resampled (page scale) and enlarged, so the digest
  // pins the pixels of every image path; small pictures keep the run short (the 12 MP versions are the probes' job)
  put("photoReport", "Photo report.docx", photoDocx({ count: 3, w: 1200, h: 800 }));
  // Eight pages, so that pages far from the first are not mounted (the viewer mounts the pages near the one in view)
  put("photoLong", "Photo long.docx", photoDocx({ count: 8, w: 800, h: 600 }));
  put("photoPng", "Photo png.docx", photoDocx({ count: 2, w: 300, h: 200, format: "png" }));
  put("photoDeck", "Photo deck.pptx", photoDeck({ count: 4, w: 1600, h: 1200, fadeMs: 1000 }));
  put("scanPdf", "Scan.pdf", scanPdf({ count: 2, w: 500, h: 650 }));
  put("scanFlate", "Scan flate.pdf", scanPdf({ count: 2, w: 400, h: 520, filter: "flate" }));
  // About ninety pages: proves that only the pages near the viewport exist as elements
  put("long", "Long report.docx", docx({ paragraphs: 1500 }));
  put("tall", "Tall sheet.xlsx", tall());
  put("stale", "Stale values.xlsx", stale());
  put("longText", "Long text.xlsx", longText());
  put("guide", "Style guide.docx", guide());
  put("budget", "Budget 2026.xlsx", budget());
  put("sheetFeatures", "Chart and links.xlsx", xlsx());
  put("calc", "Calculator.xlsx", xlsxFeatures());
  put("deck", "Pitch deck.pptx", deckWithNotes());
  put("secret", "Secret.docx", encryptAgile(docx({ paragraphs: 4 }), "ViewDocs1"));
  // PDF: the manual, an AES-128 protected file (same password as the Word one), a file whose xref offsets are wrong (opens
  // after a repair), a header with nothing behind it, and a PDF saved under a .docx name (routed by content)
  put("manual", "Field manual.pdf", manualPdf());
  // VectorCraft documents (kind "vector")
  put("poster", "Field poster.vectorcraft", posterVector());
  // FigCraft documents (kind "design")
  put("design", "Trail app.figcraft", designFile());
  // A Figma file (kind "design", format "fig")
  put("figma", "Wallet screens.fig", figmaFile());
  put("designBare", "Bare design.figcraft", figBytes(figDoc([{ children: [figFrame(0, 0, 200, 200, { name: "Only", fills: [figSolid(255, 0, 0)] })] }]), { zip: false }));
  put("designBroken", "Broken.figcraft", zipSync({ "other.txt": strToU8("no document here") }));
  put("designNewer", "Newer.figcraft", figBytes({ ...figDoc([{ children: [] }]), version: 2 }));
  put("designAsDocx", "Actually a design.docx", figBytes(figDoc([{ children: [figFrame(0, 0, 200, 200, { name: "Only", fills: [figSolid(255, 0, 0)] })] }])));
  put("vecPacked", "Packed art.vectorcraft", vectorBytes(vectorDoc({ title: "Packed", layers: [layer([box(20, 20, 180, 180, [red]), text(30, 120, "Packed art", 30, rgb(255, 255, 255))])] }), { gzip: true }));
  put("vecOld", "Old art.drawcraft", vectorBytes(vectorDoc({ format: "drawcraft", version: 1, layers: [layer([box(20, 20, 180, 180, [fill(solid(rgb(0, 0, 255)))])])] })));
  put("vecBroken", "Broken.vectorcraft", strToU8('{"format":"vectorcraft","version":4,"document":{"artboards":['));
  put("vecNewer", "Newer.vectorcraft", vectorBytes(vectorDoc({ version: 9, layers: [layer([])] })));
  put("vecAsDocx", "Actually vector.docx", vectorBytes(vectorDoc({ layers: [layer([box(20, 20, 180, 180, [red])])] })));
  put("pdfSecret", "Secret.pdf", simplePdf({ text: "Secret PDF page", encrypt: { kind: "aesv2", user: "ViewDocs1", owner: "owner-secret" } }));
  put("pdfRepaired", "Repaired.pdf", simplePdf({ text: "Repaired page", xref: "badoffsets" }));
  put("pdfBroken", "Broken.pdf", strToU8("%PDF-1.7\nthis file starts like a PDF but holds no objects at all\n"));
  put("pdfAsDocx", "Actually a PDF.docx", simplePdf({ text: "Routed by content" }));
  put("broken", "Broken.docx", strToU8("this is not a zip file at all, just text"));
  put("empty", "Empty.docx", new Uint8Array(0));
  // An old binary PowerPoint (OLE signature): refused with the "save in the current format" message
  put("legacy", "Old deck.ppt", Uint8Array.from([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1, ...new Array(600).fill(0)]));
  // The extension lies: a workbook saved as .docx is routed by its content
  put("renamed", "Actually a workbook.docx", budget());
  put("text", "Notes.txt", strToU8("First line of a plain text file.\nSecond line.\n\nA new paragraph after a blank line.\n"));
  put("markdown", "Readme.md", strToU8("# Project\n\nSome **bold** text and a list:\n\n- one\n- two\n\n## Details\n\nMore text.\n"));
  put("html", "Page.html", strToU8("<html><body><h1>Web page</h1><p>Hello <b>world</b> from HTML.</p></body></html>"));
  put("rtf", "Memo.rtf", strToU8("{\\rtf1\\ansi\\deff0 {\\fonttbl{\\f0 Arial;}}\\f0\\fs24 Plain memo with {\\b bold} words.\\par Second paragraph.}"));
  put("csv", "Data.csv", strToU8("Name,Amount,Date\nAlpha,10,2026-01-01\nBeta,20,2026-02-01\nGamma,30,2026-03-01\n"));
  put("tsv", "Data.tsv", strToU8("Name\tAmount\nAlpha\t10\nBeta\t20\n"));
  return out;
}
