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
const { xls, xlsb, xlsNote, xlsEncrypted } = await import(`${tests}/fixtures/binary.ts`);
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

interface Case { name: string; file: string; bytes: Uint8Array; password?: string }
const cases: Case[] = [
  { name: "xlsx", file: "a.xlsx", bytes: xlsx() },
  { name: "features", file: "f.xlsx", bytes: xlsxFeatures() },
  { name: "ods", file: "a.ods", bytes: ods() },
  { name: "xls", file: "a.xls", bytes: xls() },
  { name: "xls with a note", file: "n.xls", bytes: xls(xlsNote(1, 1, 3, "note text", "Ada")) },
  { name: "xlsb", file: "a.xlsb", bytes: xlsb() },
  { name: "xlsb with comments", file: "n.xlsb", bytes: xlsb(true) },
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
