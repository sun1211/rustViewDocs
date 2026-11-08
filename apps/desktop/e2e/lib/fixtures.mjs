// The documents the end-to-end tests open. All are created here (no proprietary files): the engine's own OOXML test
// builders give the baseline documents, and the builders below add what the scenarios need (headings and links,
// comments, notes, odd file names). Run through vite-node because the engine fixtures are TypeScript.
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { strFromU8, strToU8, unzipSync, zipSync } from "fflate";
import { docx, docxFeatures, pptx, xlsx, xlsxFeatures } from "../../../../packages/engine-ts/test/fixtures/ooxml.js";
import { encryptAgile } from "../../../../packages/engine-ts/test/fixtures/binary.js";
import { buildPdf, simplePdf } from "../../../../packages/engine-ts/test/fixtures/pdf.js";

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
  // About ninety pages: proves that only the pages near the viewport exist as elements
  put("long", "Long report.docx", docx({ paragraphs: 1500 }));
  put("tall", "Tall sheet.xlsx", tall());
  put("stale", "Stale values.xlsx", stale());
  put("guide", "Style guide.docx", guide());
  put("budget", "Budget 2026.xlsx", budget());
  put("sheetFeatures", "Chart and links.xlsx", xlsx());
  put("calc", "Calculator.xlsx", xlsxFeatures());
  put("deck", "Pitch deck.pptx", deckWithNotes());
  put("secret", "Secret.docx", encryptAgile(docx({ paragraphs: 4 }), "ViewDocs1"));
  // PDF: the manual, an AES-128 protected file (same password as the Word one), a file whose xref offsets are wrong (opens
  // after a repair), a header with nothing behind it, and a PDF saved under a .docx name (routed by content)
  put("manual", "Field manual.pdf", manualPdf());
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
