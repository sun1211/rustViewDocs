// Records the workbooks of `$SRC`'s sheet tests and what v1.0 shows for each: the definition the port is held to.
// Run from the `$SRC` checkout:
//   SHEETS_OUT=<sheets.json> ELECTRON_RUN_AS_NODE=1 <electron> <vite-node.mjs> <this file>
import { writeFileSync } from "node:fs";
import { createRequire } from "node:module";

// The target is named in the environment and must be a JSON file, so no program argument is ever written over
const out = process.env["SHEETS_OUT"];
if (!out?.endsWith(".json")) throw new Error("set SHEETS_OUT to a .json file");
const tests = `${process.cwd()}/packages/engine-ts/test`;
const { xlsx, xlsxFeatures, zip } = await import(`${tests}/fixtures/ooxml.ts`);
const { csv, ods } = await import(`${tests}/fixtures/text-formats.ts`);
const { cfb, xls, xlsb, xlsNote, xlsEncrypted } = await import(`${tests}/fixtures/binary.ts`);
const { openBytes } = await import(`${tests}/helpers.ts`);
// ODF wants its `mimetype` entry first and stored, so that one package is zipped here
const { strToU8, zipSync } = createRequire(`${tests}/helpers.ts`)("fflate");

const X = '<?xml version="1.0" encoding="UTF-8"?>';
const NS = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"';
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG = "http://schemas.openxmlformats.org/package/2006/relationships";

interface Part { name: string; xml: string; type?: string; state?: string; skipPart?: boolean }
const workbook = (parts: Part[], strings?: string): Uint8Array => {
  const files: Record<string, string> = {
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>`,
    "_rels/.rels": `${X}<Relationships xmlns="${PKG}"><Relationship Id="rId1" Type="${REL}/officeDocument" Target="xl/workbook.xml"/></Relationships>`,
    "xl/workbook.xml": `${X}<workbook ${NS}><sheets>${parts.map((p, i) => `<sheet name="${p.name}" sheetId="${i + 1}"${p.state ? ` state="${p.state}"` : ""} r:id="rId${i + 1}"/>`).join("")}</sheets></workbook>`,
    "xl/_rels/workbook.xml.rels": `${X}<Relationships xmlns="${PKG}">${parts.map((p, i) => `<Relationship Id="rId${i + 1}" Type="${REL}/${p.type ?? "worksheet"}" Target="worksheets/sheet${i + 1}.xml"/>`).join("")}${strings ? `<Relationship Id="rId99" Type="${REL}/sharedStrings" Target="sharedStrings.xml"/>` : ""}</Relationships>`,
  };
  parts.forEach((p, i) => { if (!p.skipPart) files[`xl/worksheets/sheet${i + 1}.xml`] = p.xml; });
  if (strings) files["xl/sharedStrings.xml"] = strings;
  return zip(files);
};
const sheet = (body: string): string => `${X}<worksheet ${NS}>${body}</worksheet>`;
const one = (body: string, strings?: string): Uint8Array => workbook([{ name: "Data", xml: sheet(body) }], strings);
const value = (v: number, tab = ""): string => sheet(`${tab ? `<sheetPr><tabColor rgb="${tab}"/></sheetPr>` : ""}<sheetData><row r="1"><c r="A1"><v>${v}</v></c></row></sheetData>`);

// Formulas of every shape, as masters of shared groups: the children show what the parser and printer make of them
const formulas = [
  "A1*2", "$A$1+A$1-$A1", "SUM(A1:B2)", "SUM(C3:A1)", "SUM($A1:B$2)", "SUM(A:B)", "SUM($1:3)", "'My Sheet'!A1&\"a\"\"b\"", "Data!$B$2:C3", "'It''s'!A1", "-(1+2)*3^-2", "(A1+B1)%", "2^3^2", "(2^3)^2", "1-(2-3)", "1-2-3", "A1<>B1", "A1>=1.5e+3", ".5+5.", "1.0E3", "IF(A1,,\"x\")", "NOW()", "_xlfn.STDEV.P(A1:A3)", "{1,2;3,4}", "{-1,\"a\",TRUE}", "TRUE&false", "myName+1", "#REF!+#N/A", "#div/0!", "SUM( A1 , B1 )", "A1:INDEX(B1:B3,2)", "LOG10(100)", "A1B+1", "XFD1048576", "1:1", "A1 B1", "+A1", "--1", "50%%", "Sheet.1!A1", "x_1(2)", "SUM(A1:B2 )*$C:$C",
];
const shared = `<sheetData>${formulas.map((f, i) => {
  const text = f.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const r = i * 3 + 1;
  return `<row r="${r}"><c r="D${r}"><f t="shared" si="${i}">${text}</f><v>0</v></c></row><row r="${r + 2}"><c r="F${r + 2}"><f t="shared" si="${i}"/><v>0</v></c></row>`;
}).join("")}</sheetData>`;

const strings = `${X}<sst ${NS} count="7" uniqueCount="7"><si><t>plain</t></si><si><r><t>rich </t></r><r><rPr><b/></rPr><t>text</t></r></si><si><t>base</t><rPh sb="0" eb="1"><t>ruby</t></rPh></si><si><t xml:space="preserve"> padded &amp; escaped </t></si><si/><si><r><t>only</t></r><rPh><t>x</t></rPh></si><si><t>日本語</t></si></sst>`;
const awkward: Record<string, string> = {
  "no addresses": `<sheetData><row><c t="inlineStr"><is><t>a</t></is></c><c><v>2</v></c></row><row><c><v>3</v></c></row><row r="9"><c><v>4</v></c></row><row><c><v>5</v></c></row></sheetData>`,
  "shared formulas": `<sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><f t="shared" ref="B1:B3" si="0">A1*2</f><v>2</v></c></row><row r="2"><c r="A2"><v>2</v></c><c r="B2"><f t="shared" si="0"/><v>4</v></c></row><row r="3"><c r="A3"><v>3</v></c><c r="B3"><f t="shared" si="0"/><v>6</v></c></row></sheetData>`,
  "row attributes": `<sheetFormatPr defaultRowHeight="18" defaultColWidth="12"/><cols><col min="1" max="3" width="20" customWidth="1"/></cols><sheetData><row r="1" ht="30" customHeight="1"><c r="A1" s="1"><v>1.5</v></c><c r="B1" t="b"><v>1</v></c><c r="C1" t="e"><v>#N/A</v></c><c r="D1" t="d"><v>2024-02-29T00:00:00Z</v></c><c r="E1" t="d"><v>2024-02-29</v></c><c r="F1" t="d"><v>2024-02-29T12:30:15.5+02:00</v></c><c r="G1" t="d"><v>not a date</v></c></row><row r="2" hidden="1" outlineLevel="2" collapsed="1"><c r="A2" t="str"><f>A1&amp;"x"</f><v>1.5x</v></c><c r="B2"><v></v></c><c r="C2"><v>abc</v></c><c r="D2" t="s"><v>5</v></c><c r="E2"><v> 12 </v></c><c r="F2"><v>0x10</v></c></row><row r="3" ht="12" customHeight="0"/></sheetData><mergeCells count="3"><mergeCell ref="A1:B2"/><mergeCell ref="D9:C8"/><mergeCell ref="E1"/></mergeCells><hyperlinks><hyperlink ref="A1:B2" location="Data!B2" tooltip="go"/><hyperlink ref="C1"/></hyperlinks>`,
  "late format": `<sheetViews><sheetView showGridLines="0" showRowColHeaders="0" rightToLeft="1" zoomScale="150"><pane xSplit="2" ySplit="3" state="frozen"/></sheetView></sheetViews><sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>5</v></c></row></sheetData><sheetFormatPr baseColWidth="10" defaultRowHeight="30"/><cols><col min="2" max="3" hidden="1"/><col min="1" max="16384" width="11"/></cols>`,
  "out of grid": `<sheetData><row r="1"><c r="A1"><v>1</v></c></row><row r="2000000"><c r="A1"><v>9</v></c></row><row><c r="A1"><v>10</v></c></row><row r="0"><c r="A1"><v>11</v></c></row><row r="3"><c r="XFE1"><v>12</v></c><c r="Z3"><v>13</v></c></row></sheetData>`,
  "second sheetData": `<sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><sheetData><row r="2"><c r="A2"><v>2</v></c></row></sheetData>`,
  "empty first sheetData": `<sheetData/><sheetData><row r="2"><c r="A2"><v>2</v></c></row></sheetData>`,
  "row elsewhere": `<extLst><ext><row r="1"><c r="A1"><v>7</v></c></row></ext></extLst><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData>`,
};

const csvText = (s: string): Uint8Array => new TextEncoder().encode(s);
const odsOf = (rows: string, autos = ""): Uint8Array => zipSync({
  mimetype: [strToU8("application/vnd.oasis.opendocument.spreadsheet"), { level: 0 }],
  "content.xml": strToU8(`${X}<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/"><office:automatic-styles>${autos}</office:automatic-styles><office:body><office:spreadsheet><table:table table:name="T" table:style-name="ta">${rows}</table:table></office:spreadsheet></office:body></office:document-content>`),
});
const cell = (attrs: string, text = ""): string => `<table:table-cell ${attrs}>${text ? `<text:p>${text}</text:p>` : ""}</table:table-cell>`;
const formulaCell = (f: string): string => cell(`table:formula="${f}" office:value-type="float" office:value="1"`, "1");
const awkwardOds = odsOf(
  `<table:table-columns><table:table-column table:style-name="co" table:number-columns-repeated="3"/></table:table-columns><table:table-column table:visibility="collapse"/>`
  + `<table:table-row table:style-name="ro">${["of:=SUM([.A1:.B2];1)", "of:=[$Sheet1.A1]+[$'My Sheet'.$B$2:.C3]", "of:=[.A1:$Other.B2]", "=1;2", "of:=[bad]+[.A]", "of:=\"[\""].map(formulaCell).join("")}</table:table-row>`
  + `<table:table-row table:visibility="collapse">${cell('office:value-type="date" office:date-value="2024-03-05T06:07:08"', "d")}${cell('office:value-type="date" office:date-value="1900-01-01"')}${cell('office:value-type="time" office:time-value="PT12H30M15.5S"', "t")}${cell('office:value-type="boolean" office:boolean-value="true"', "yes")}${cell('office:value-type="percentage" office:value="0.5"', "50%")}${cell('office:value-type="string" office:string-value="stored"', "shown")}${cell("", "typeless")}</table:table-row>`
  + `<table:table-row table:number-rows-repeated="3"><table:table-cell/></table:table-row>`
  + `<table:table-row table:number-rows-repeated="2">${cell('office:value-type="float" office:value="7" table:number-columns-repeated="3"', "7")}<table:table-cell table:number-columns-spanned="2" table:number-rows-spanned="3" office:value-type="string"><office:annotation><dc:creator> Ada </dc:creator><text:p>a note</text:p></office:annotation><text:p>span</text:p></table:table-cell><table:covered-table-cell/></table:table-row>`,
  `<style:style style:name="co"><style:table-column-properties style:column-width="2.5cm"/></style:style><style:style style:name="ro"><style:table-row-properties style:row-height="0.5in"/></style:style><style:style style:name="ta"><style:table-properties table:display="false"/></style:style>`,
);

// Richer binary workbooks than v1.0's own fixtures, which hold a few cells: every record the readers look at
const cat = (...p: Uint8Array[]): Uint8Array => { const o = new Uint8Array(p.reduce((a, x) => a + x.length, 0)); let i = 0; for (const x of p) { o.set(x, i); i += x.length; } return o; };
const le16 = (n: number): Uint8Array => Uint8Array.of(n & 255, (n >> 8) & 255);
const le32 = (n: number): Uint8Array => Uint8Array.of(n & 255, (n >>> 8) & 255, (n >>> 16) & 255, (n >>> 24) & 255);
const le64 = (v: number): Uint8Array => { const b = new Uint8Array(8); new DataView(b.buffer).setFloat64(0, v, true); return b; };
const zeros = (n: number): Uint8Array => new Uint8Array(n);
const bytes = (...v: number[]): Uint8Array => Uint8Array.from(v);
const ascii = (t: string): Uint8Array => new TextEncoder().encode(t);
const utf16 = (t: string): Uint8Array => cat(...[...Array(t.length).keys()].map((i) => le16(t.charCodeAt(i))));
// RK forms: a signed integer or the high bits of a double, each perhaps divided by 100
const rkInt = (v: number, hundredth = false): Uint8Array => le32(((v << 2) | 2 | (hundredth ? 1 : 0)) >>> 0);
const rkFloat = (v: number, hundredth = false): Uint8Array => le32(((new Uint32Array(le64(v).buffer)[1]! & 0xfffffffc) | (hundredth ? 1 : 0)) >>> 0);

const rec = (type: number, ...data: Uint8Array[]): Uint8Array => { const d = cat(...data); return cat(le16(type), le16(d.length), d); };
const chars = (t: string): Uint8Array => cat(bytes(0), ascii(t));
const short = (t: string): Uint8Array => cat(bytes(t.length, 0), ascii(t));
const bof = (kind: number): Uint8Array => rec(0x809, le16(0x600), le16(kind), zeros(12));
const eof = rec(0x0a);
const font = (height: number, flags: number, colour: number, weight: number, underline: number, name: string): Uint8Array =>
  rec(0x31, le16(height), le16(flags), le16(colour), le16(weight), le16(0), bytes(underline, 0, 0, 0), short(name));
const xf = (fontId: number, format: number, align: number, rotation: number, pattern: number, fore: number): Uint8Array =>
  rec(0xe0, le16(fontId), le16(format), le16(0), bytes(align, rotation), zeros(6), le32((pattern << 26) >>> 0), le16(fore));
function richXls(): Uint8Array {
  // Shared strings that run across two CONTINUE records, one changing from one byte a character to two
  const sst = rec(0xfc, le32(5), le32(5),
    le16(5), bytes(0), ascii("plain"),
    le16(4), bytes(8), le16(1), ascii("rich"), zeros(4),
    le16(3), bytes(4), le32(5), ascii("ext"), zeros(5),
    le16(10), bytes(0), ascii("split"));
  const more = rec(0x3c, bytes(1), utf16("\u00e9t\u00e9 \u6f22"), le16(6), bytes(1), utf16("wi"));
  const last = rec(0x3c, bytes(0), ascii("de!!"));
  const globals = (positions: number[]): Uint8Array => cat(
    bof(5), rec(0x22, le16(1)),
    font(200, 0, 0x7fff, 400, 0, "Arial"), font(240, 2, 10, 700, 1, "Courier"), font(220, 8, 63, 400, 0, "Times"),
    font(180, 0, 8, 400, 0, "Verdana"), font(160, 0, 64, 800, 0, "Impact"),
    rec(0x92, le16(3), bytes(1, 2, 3, 0, 4, 5, 6, 0, 0xab, 0xcd, 0xef, 0)),
    rec(0x41e, le16(164), le16(5), chars("0.000")),
    xf(0, 0, 0, 0, 0, 0), xf(1, 164, 2 | 8 | 0x10, 90, 1, 10), xf(5, 14, 7, 0, 1, 64), xf(2, 9, 3 | 0x20, 0, 0, 10), xf(9, 999, 0x30, 0, 2, 8),
    rec(0x85, le32(positions[0]!), bytes(0, 0), short("First")),
    rec(0x85, le32(positions[1]!), bytes(1, 0), short("Hidden")),
    rec(0x85, le32(positions[2]!), bytes(2, 0), short("Very")),
    rec(0x85, le32(0), bytes(0, 2), short("Chart")),
    sst, more, last, eof);
  const at = (r: number, c: number, x: number): Uint8Array => cat(le16(r), le16(c), le16(x));
  const formula = (r: number, c: number, result: Uint8Array): Uint8Array => rec(0x06, at(r, c, 0), result, zeros(8));
  const special = (kind: number, v: number): Uint8Array => bytes(kind, 0, v, 0, 0, 0, 0xff, 0xff);
  const first = cat(bof(0x10),
    rec(0x23e, le16(0x48), zeros(16)), rec(0x41, le16(2), le16(3), zeros(6)),
    rec(0x7d, le16(1), le16(2), le16(2560), le16(0), le16(0), le16(0)), rec(0x7d, le16(4), le16(4), le16(300), le16(0), le16(1), le16(0)),
    rec(0x208, le16(0), le16(0), le16(3), le16(600), le32(0), le32(0x40)), rec(0x208, le16(2), le16(0), le16(3), le16(0x8000 | 600), le32(0), le32(0x60)),
    ...[0, 1, 2, 3, 4].map((i) => rec(0xfd, at(0, i, 0), le32(i))), rec(0xfd, at(0, 5, 0), le32(77)),
    rec(0x204, at(1, 0, 0), le16(6), chars("inline")),
    rec(0x203, at(1, 1, 1), le64(1234.5)), rec(0x203, at(1, 2, 2), le64(45000.75)),
    rec(0x27e, at(2, 0, 0), rkInt(-7)), rec(0x27e, at(2, 1, 0), rkInt(12345, true)), rec(0x27e, at(2, 2, 0), rkFloat(0.5)), rec(0x27e, at(2, 3, 3), rkFloat(25, true)),
    rec(0xbd, le16(3), le16(1), le16(0), rkInt(1), le16(1), rkInt(2), le16(2), rkInt(3), le16(3)),
    rec(0x205, at(4, 0, 0), bytes(1, 0)), rec(0x205, at(4, 1, 0), bytes(0x07, 1)), rec(0x205, at(4, 2, 0), bytes(0x99, 1)),
    rec(0x201, at(4, 3, 1)), rec(0x201, at(9, 9, 1)), rec(0x201, at(9, 8, 0)),
    formula(5, 0, le64(2.5)), formula(5, 1, special(0, 0)), rec(0x207, le16(4), chars("text")), formula(5, 2, special(1, 1)),
    formula(5, 3, special(2, 0x2a)), formula(5, 4, special(3, 0)), formula(5, 5, special(0, 0)),
    rec(0xe5, le16(2), le16(6), le16(7), le16(0), le16(1), le16(20), le16(20), le16(0), le16(12)),
    xlsNote(1, 0, 4, "first note", "Bo\0"), xlsNote(12, 12, 5, "far note", ""), eof);
  const plain = (text: string): Uint8Array => cat(bof(0x10), rec(0x204, at(0, 0, 0), le16(text.length), chars(text)), eof);
  const sheets = [first, plain("h"), plain("v")];
  let next = globals([0, 0, 0]).length;
  const positions = sheets.map((part) => { const here = next; next += part.length; return here; });
  return cfb({ Workbook: cat(globals(positions), ...sheets) });
}

const brec = (type: number, ...data: Uint8Array[]): Uint8Array => {
  const d = cat(...data);
  const t = type < 128 ? bytes(type) : bytes((type & 0x7f) | 0x80, type >> 7);
  const size: number[] = []; let n = d.length; do { size.push((n & 0x7f) | (n > 0x7f ? 0x80 : 0)); n >>= 7; } while (n);
  return cat(t, Uint8Array.from(size), d);
};
const wide = (t: string): Uint8Array => cat(le32(t.length), utf16(t));
function richXlsb(): Uint8Array {
  const rels = (items: [string, string, string][]): string => `<?xml version="1.0"?><Relationships xmlns="${PKG}">${items.map(([id, type, target]) => `<Relationship Id="${id}" Type="${REL}/${type}" Target="${target}"/>`).join("")}</Relationships>`;
  const workbookBin = cat(brec(0x99, le32(1), zeros(8)),
    ...["One", "Two", "Three"].map((name, i) => brec(0x9c, le32(i), le32(i + 1), wide(`rId${i + 1}`), wide(name))),
    brec(0x9c, le32(0), le32(9), wide("nowhere"), wide("Gone")));
  const fontRec = (height: number, flags: number, weight: number, underline: number, colour: Uint8Array, name: string): Uint8Array =>
    brec(0x2b, le16(height), le16(flags), le16(weight), le16(0), bytes(underline, 0, 0, 0), colour, bytes(0), wide(name));
  const rgb = (type: number, r: number, g: number, b: number): Uint8Array => bytes(type, 0, 0, 0, r, g, b, 0xff);
  const styles = cat(brec(0x2c, le16(164), wide("0.000")),
    fontRec(220, 0, 400, 0, rgb(0, 0, 0, 0), "Calibri"), fontRec(280, 2 | 8, 700, 1, rgb(2, 0x12, 0x34, 0xab), "Georgia"), fontRec(200, 0, 400, 0, rgb(1, 9, 9, 9), ""),
    brec(0x2f, le16(0), le16(9), le16(0), zeros(10)),
    brec(0x269, le32(4)), ...[[0, 0], [164, 1], [14, 2], [999, 9]].map(([format, fontId]) => brec(0x2f, le16(0), le16(format!), le16(fontId!), zeros(10))), brec(0x26a),
    brec(0x2f, le16(0), le16(9), le16(0), zeros(10)));
  const at = (c: number, x: number): Uint8Array => cat(le32(c), le32(x | 0x05000000));
  const row = (r: number, height: number, flags: number): Uint8Array => brec(0x00, le32(r), le32(0), le16(height), bytes(0), le16(flags), zeros(4));
  const sheet = cat(
    brec(0x97, le64(2), le64(3), zeros(12), bytes(1)),
    brec(0x3c, le32(1), le32(2), le32(2560), le32(0), le16(0)), brec(0x3c, le32(4), le32(4), le32(300), le32(0), le16(1)),
    row(0, 600, 0x2000), brec(0x07, at(0, 0), le32(0)), brec(0x07, at(1, 0), le32(1)), brec(0x07, at(2, 0), le32(9)),
    brec(0x06, at(3, 0), wide("inline")), brec(0x08, at(4, 1), wide("formula text")),
    row(1, 300, 0), brec(0x02, at(0, 0), rkInt(-7)), brec(0x02, at(1, 0), rkInt(12345, true)), brec(0x02, at(2, 0), rkFloat(0.5)), brec(0x02, at(3, 1), rkFloat(25, true)),
    brec(0x05, at(4, 1), le64(1234.5)), brec(0x09, at(5, 2), le64(45000.75)),
    row(2, 400, 0x3000), brec(0x01, at(0, 1)), brec(0x01, at(20, 0)), brec(0x03, at(1, 0), bytes(0x17)), brec(0x0b, at(2, 0), bytes(0x99)), brec(0x04, at(3, 0), bytes(1)), brec(0x0a, at(4, 0), bytes(0)),
    brec(0x03, at(5, 0)),
    brec(0xb0, le32(6), le32(7), le32(0), le32(1)), brec(0xb0, le32(20), le32(20), le32(0), le32(12)));
  const small = (text: string): Uint8Array => cat(row(0, 300, 0), brec(0x06, at(0, 0), wide(text)));
  return zip({
    "[Content_Types].xml": "<Types/>",
    "xl/workbook.bin": workbookBin,
    "xl/_rels/workbook.bin.rels": rels([["rId1", "worksheet", "worksheets/sheet1.bin"], ["rId2", "worksheet", "worksheets/sheet2.bin"], ["rId3", "worksheet", "worksheets/sheet3.bin"], ["rId4", "sharedStrings", "sharedStrings.bin"], ["rId5", "styles", "styles.bin"]]),
    "xl/sharedStrings.bin": cat(brec(0x13, bytes(0), wide("shared")), brec(0x13, bytes(0), wide("\u6f22".repeat(200)))),
    "xl/styles.bin": styles,
    "xl/worksheets/sheet1.bin": sheet,
    "xl/worksheets/sheet2.bin": small("hidden"),
    "xl/worksheets/sheet3.bin": small("very"),
  });
}

// Theme, palette and explicit colours, fills, borders, fonts and alignment, with the theme's own colour scheme
function styled(): Uint8Array {
  const color = (slot: string, value: string): string => `<a:${slot}><a:srgbClr val="${value}"/></a:${slot}>`;
  const slots = ["dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];
  const theme = `${X}<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:themeElements><a:clrScheme name="s">${slots.map((t, i) => (i === 0 ? `<a:dk1><a:sysClr val="windowText" lastClr="010203"/></a:dk1>` : i === 11 ? "" : color(t, `${(i + 1).toString(16)}05070`.slice(0, 6).padStart(6, "0")))).join("")}</a:clrScheme></a:themeElements></a:theme>`;
  const colours = ['theme="0"', 'theme="1"', 'theme="2"', 'theme="3"', 'theme="4" tint="0.4"', 'theme="5" tint="-0.25"', 'theme="11"', 'theme="99"', 'indexed="10"', 'indexed="64"', 'indexed="65"', 'indexed="99"', 'rgb="FF123456"', 'rgb="abcdef"', 'auto="1"'];
  const styles = `${X}<styleSheet ${NS}><numFmts><numFmt numFmtId="164" formatCode="0.000"/></numFmts><fonts>${colours.map((c, i) => `<font><sz val="${9 + i}"/><color ${c}/><name val="F${i}"/>${i === 1 ? '<b/><i val="0"/><strike/><u val="double"/>' : ""}${i === 2 ? "<u/>" : ""}</font>`).join("")}</fonts><fills><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor theme="4"/></patternFill></fill><fill><patternFill patternType="solid"/></fill><fill/></fills><borders><border/><border><left style="thin"/><right style="medium"><color rgb="FF00FF00"/></right><top><color rgb="FF00FF00"/></top><bottom style="dashed"><color indexed="12"/></bottom></border></borders><cellXfs>${colours.map((_, i) => `<xf fontId="${i}" fillId="${i % 6}" borderId="${i % 3}" numFmtId="${[0, 164, 14, 999][i % 4]}">${i % 3 === 0 ? '<alignment horizontal="center" vertical="top" wrapText="1" shrinkToFit="1" indent="2" textRotation="45"/>' : ""}</xf>`).join("")}</cellXfs></styleSheet>`;
  const cells = colours.map((_, i) => `<c r="${String.fromCharCode(65 + i)}1" s="${i}"><v>45000.5</v></c>`).join("");
  return zip({
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>`,
    "_rels/.rels": `${X}<Relationships xmlns="${PKG}"><Relationship Id="rId1" Type="${REL}/officeDocument" Target="xl/workbook.xml"/></Relationships>`,
    "xl/workbook.xml": `${X}<workbook ${NS}><workbookPr date1904="1"/><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>`,
    "xl/_rels/workbook.xml.rels": `${X}<Relationships xmlns="${PKG}"><Relationship Id="rId1" Type="${REL}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="${REL}/styles" Target="styles.xml"/><Relationship Id="rId3" Type="${REL}/theme" Target="theme/theme1.xml"/></Relationships>`,
    "xl/worksheets/sheet1.xml": sheet(`<sheetData><row r="1">${cells}</row></sheetData>`),
    "xl/styles.xml": styles,
    "xl/theme/theme1.xml": theme,
    "docProps/core.xml": `${X}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Book</dc:title><dc:creator>Ada</dc:creator></cp:coreProperties>`,
  });
}

interface Case { name: string; file: string; bytes: Uint8Array; password?: string }
const cases: Case[] = [
  { name: "xlsx", file: "a.xlsx", bytes: xlsx() },
  { name: "features", file: "f.xlsx", bytes: xlsxFeatures() },
  { name: "ods", file: "a.ods", bytes: ods() },
  { name: "xls", file: "a.xls", bytes: xls() },
  { name: "xls with a note", file: "n.xls", bytes: xls(xlsNote(1, 1, 3, "note text", "Ada")) },
  { name: "xlsb", file: "a.xlsb", bytes: xlsb() },
  { name: "xlsb with comments", file: "n.xlsb", bytes: xlsb(true) },
  { name: "rich xls", file: "r.xls", bytes: richXls() },
  { name: "rich xlsb", file: "r.xlsb", bytes: richXlsb() },
  { name: "styled blanks", file: "b.xlsx", bytes: one(`<sheetData><row r="1"><c r="A1"><v>1</v></c></row><row r="5"><c r="E5" s="1"/></row></sheetData>`) },
  { name: "delimiter tie", file: "d.csv", bytes: csvText("a,b;c\td\n1;2;3\n") },
  { name: "rich styles", file: "y.xlsx", bytes: styled() },
  { name: "rk and dates", file: "r.ods", bytes: odsOf(`<table:table-row>${["1900-02-28", "1900-03-01", "1899-12-31"].map((d) => cell(`office:value-type="date" office:date-value="${d}"`)).join("")}</table:table-row>`) },
  { name: "xls rc4", file: "a.xls", bytes: xlsEncrypted("open sesame", "rc4"), password: "open sesame" },
  { name: "xls cryptoapi", file: "a.xls", bytes: xlsEncrypted("open sesame", "cryptoapi"), password: "open sesame" },
  { name: "csv", file: "a.csv", bytes: csv() },
  { name: "csv quoting", file: "q.csv", bytes: csvText('\ufeffa;b;c\r\n"x;""y""\nz";1,5;-.5\r.5;5.;1e3\n 12 ;1e+3;0x10\n\nlast;Infinity;"open') },
  { name: "tsv", file: "a.tsv", bytes: csvText("a,b\tc\n1\t2\n") },
  { name: "formulas", file: "s.xlsx", bytes: one(shared) },
  { name: "strings", file: "s.xlsx", bytes: one(`<sheetData><row r="1">${[0, 1, 2, 3, 4, 5, 6, 7].map((i) => `<c r="${String.fromCharCode(65 + i)}1" t="s"><v>${i}</v></c>`).join("")}</row></sheetData>`, strings) },
  ...Object.entries(awkward).map(([name, body]) => ({ name, file: "w.xlsx", bytes: one(body) })),
  { name: "tabs", file: "t.xlsx", bytes: workbook([{ name: "One", xml: value(1, "FFFF0000") }, { name: "Two", xml: value(2), state: "hidden" }, { name: "Three", xml: value(3, "FF00FF00"), state: "veryHidden" }]) },
  { name: "damaged second sheet", file: "d.xlsx", bytes: workbook([{ name: "Good", xml: value(1) }, { name: "Bad", xml: sheet(`<sheetData><row r="1"><c r="A1"><v>1</v></row>`) }]) },
  { name: "sheets without a grid", file: "g.xlsx", bytes: workbook([{ name: "Grid", xml: value(1) }, { name: "Chart", xml: `${X}<chartsheet ${NS}/>`, type: "chartsheet" }, { name: "Missing", xml: "", skipPart: true }, { name: "Dialog", xml: `${X}<dialogsheet ${NS}/>`, type: "dialogsheet" }]) },
  { name: "awkward ods", file: "w.ods", bytes: awkwardOds },
  // Refused: a damaged first sheet becomes a placeholder, a damaged workbook part is an error
  { name: "truncated first sheet", file: "d.xlsx", bytes: one(`<sheetData><row r="1"><c r="A1"><v>1`) },
];

const results = [];
for (const c of cases) {
  const h = await openBytes(c.file, c.bytes, c.password);
  const sheets = [];
  for (let i = 0; i < h.sheets.length; i++) {
    const range = { firstRow: 0, firstCol: 0, lastRow: 140, lastCol: 30 };
    const cells = h.window(i, range);
    const objects = h.objects(i);
    sheets.push({
      geometry: h.geometry(i),
      // Conditional formats are a later step's
      window: cells.map(({ cf: _, ...rest }: { cf?: unknown }) => rest),
      cells: cells.map((x: { row: number; col: number }) => h.cellInfo(i, x.row, x.col)),
      comments: objects.comments,
      links: objects.links,
    });
  }
  // A million row heights would fill the file: a long list is kept as its length and the entries off the default
  const sizes = (list: Float32Array, usual: number) => list.length <= 1000 ? [...list]
    : { length: list.length, other: [...list].flatMap((v, i) => (v === usual ? [] : [[i, v]])) };
  const geometry = (g: { colWidthsCss: Float32Array; rowHeightsCss: Float32Array; defaultColWidthCss: number; defaultRowHeightCss: number }) =>
    ({ ...g, colWidthsCss: sizes(g.colWidthsCss, g.defaultColWidthCss), rowHeightsCss: sizes(g.rowHeightsCss, g.defaultRowHeightCss) });
  results.push({
    name: c.name, file: c.file, password: c.password ?? null, bytes: Buffer.from(c.bytes).toString("base64"),
    info: h.info, tabs: h.sheets, styles: h.styles(), outline: h.outline(), warnings: h.warnings,
    sheets: sheets.map((s) => ({ ...s, geometry: geometry(s.geometry) })),
  });
}
writeFileSync(out, `${JSON.stringify(results)}\n`);
console.log(`recorded ${results.length} workbooks`);
