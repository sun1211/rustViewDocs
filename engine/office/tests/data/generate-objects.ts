// Records what v1.0 shows for conditional formats, drawn objects and recalculated cells (`objects.json`, read by
// `tests/sheet_objects.rs`): `$SRC`'s own test workbooks, richer ones built here, and every workbook of the corpus
// after a recalculation. Run in a checkout of v1.0 with its packages built:
//   TZ=UTC VIEWDOCS_SRC=$PWD CORPUS=<fixtures/corpus> npx vite-node <this file> <objects.json>
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";

const tests = join(process.env.VIEWDOCS_SRC!, "packages/engine-ts/test");
const { xlsx, xlsxFeatures, zip, PNG } = await import(join(tests, "fixtures/ooxml.ts"));
const { sampleEmf, sampleWmf } = await import(join(tests, "fixtures/metafile.ts"));
const { openBytes } = await import(join(tests, "helpers.ts"));
const { strToU8, zipSync } = createRequire(join(tests, "helpers.ts"))("fflate");
// The time of the oracle (fixtures/oracle)
Date.now = () => Date.UTC(2026, 0, 15, 12);

const X = '<?xml version="1.0" encoding="UTF-8"?>';
const R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS = `xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="${R}"`;
const rel = (id: string, type: string, target: string, external = false): string => `<Relationship Id="${id}" Type="${R}/${type}" Target="${target}"${external ? ' TargetMode="External"' : ""}/>`;
const rels = (...r: string[]): string => `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${r.join("")}</Relationships>`;

type Parts = Record<string, string | Uint8Array>;
/** A workbook of sheet bodies with extra parts. */
function book(sheets: [string, string][], extra: Parts = {}, workbook = "", wbRels: string[] = []): Uint8Array {
  const parts: Parts = {
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>`,
    "_rels/.rels": rels(rel("rId1", "officeDocument", "xl/workbook.xml")),
    "xl/workbook.xml": `${X}<workbook ${NS}><sheets>${sheets.map(([n], i) => `<sheet name="${n}" sheetId="${i + 1}" r:id="rId${i + 1}"/>`).join("")}</sheets>${workbook}</workbook>`,
    "xl/_rels/workbook.xml.rels": rels(...sheets.map((_, i) => rel(`rId${i + 1}`, "worksheet", `worksheets/sheet${i + 1}.xml`)), ...wbRels),
  };
  sheets.forEach(([, body], i) => { parts[`xl/worksheets/sheet${i + 1}.xml`] = `${X}<worksheet ${NS}>${body}</worksheet>`; });
  return zip({ ...parts, ...extra });
}

const GRID = '<sheetFormatPr defaultRowHeight="15" defaultColWidth="9.140625"/><cols><col min="2" max="2" width="20" customWidth="1"/><col min="4" max="4" hidden="1"/></cols><sheetData><row r="1"><c r="A1"><v>1</v></c></row><row r="3" ht="30" customHeight="1"/><row r="4" hidden="1"/><row r="6"><c r="F6"><v>2</v></c></row></sheetData>';
const PLAIN = '<sheetFormatPr defaultRowHeight="15" defaultColWidth="9.140625"/><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData>';
/** A one-sheet workbook whose drawing holds the anchors. */
function drawn(anchors: string, grid = PLAIN, more: Parts = {}): Uint8Array {
  return book([["S", `${grid}<drawing r:id="rId1"/>`]], {
    "xl/worksheets/_rels/sheet1.xml.rels": rels(rel("rId1", "drawing", "../drawings/drawing1.xml")),
    "xl/drawings/drawing1.xml": `${X}<xdr:wsDr xmlns:xdr="d" xmlns:a="a" xmlns:r="r" xmlns:c="c" xmlns:mc="m">${anchors}</xdr:wsDr>`,
    "xl/drawings/_rels/drawing1.xml.rels": rels(rel("rId1", "image", "../media/i.png"), rel("rId2", "image", "../media/e.emf"), rel("rId3", "image", "../media/w.wmf"), rel("rId4", "chart", "../charts/c.xml"), rel("rId5", "image", "../media/no.png"), rel("rId6", "image", "https://example.com/x.png", true), rel("rId7", "image", "../media/bad.emf"), rel("rId8", "image", "../media/x.bin"), rel("rId9", "chart", "../charts/none.xml")),
    "xl/media/i.png": PNG, "xl/media/e.emf": sampleEmf(), "xl/media/w.wmf": sampleWmf(), "xl/media/bad.emf": strToU8("no metafile"), "xl/media/x.bin": strToU8("x"),
    "xl/charts/c.xml": `${X}<c:chartSpace xmlns:c="c" xmlns:a="a"><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>T</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:barChart><c:barDir val="col"/><c:ser><c:idx val="0"/><c:val><c:numRef><c:numCache><c:ptCount val="2"/><c:pt idx="0"><c:v>3</c:v></c:pt><c:pt idx="1"><c:v>5</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>`,
    ...more,
  });
}
const point = (tag: string, c: number, r: number, co = 0, ro = 0): string => `<xdr:${tag}><xdr:col>${c}</xdr:col><xdr:colOff>${co}</xdr:colOff><xdr:row>${r}</xdr:row><xdr:rowOff>${ro}</xdr:rowOff></xdr:${tag}>`;
const anchor = (c0: number, r0: number, c1: number, r1: number, body: string): string => `<xdr:twoCellAnchor>${point("from", c0, r0)}${point("to", c1, r1)}${body}<xdr:clientData/></xdr:twoCellAnchor>`;
const solid = (c: string): string => `<a:solidFill><a:srgbClr val="${c}"/></a:solidFill>`;
const ln = (c: string, more = "", w = ""): string => `<a:ln${w}>${solid(c)}${more}</a:ln>`;
interface Sp { prst?: string; av?: string; props?: string; xfrm?: string; ext?: string; body?: string; style?: string; hidden?: boolean; tag?: string; geom?: string }
function sp(o: Sp): string {
  const tag = o.tag ?? "sp", nv = tag === "sp" ? ["nvSpPr", "cNvSpPr"] : ["nvCxnSpPr", "cNvCxnSpPr"];
  const geom = o.geom ?? `<a:prstGeom prst="${o.prst ?? "rect"}">${o.av ? `<a:avLst>${o.av}</a:avLst>` : ""}</a:prstGeom>`;
  return `<xdr:${tag}><xdr:${nv[0]}><xdr:cNvPr id="2" name="s"${o.hidden ? ' hidden="1"' : ""}/><xdr:${nv[1]}/></xdr:${nv[0]}><xdr:spPr><a:xfrm${o.xfrm ?? ""}><a:off x="0" y="0"/>${o.ext ?? '<a:ext cx="952500" cy="476250"/>'}</a:xfrm>${geom}${o.props ?? ""}</xdr:spPr>${o.style ? `<xdr:style>${o.style}</xdr:style>` : ""}${o.body ?? ""}</xdr:${tag}>`;
}
const gd = (n: string, v: number): string => `<a:gd name="${n}" fmla="val ${v}"/>`;
const text = (t: string, algn = "ctr", rPr = '<a:rPr sz="1400" b="1"><a:solidFill><a:srgbClr val="112233"/></a:solidFill></a:rPr>', body = ' vertOverflow="clip" anchor="ctr"'): string => `<xdr:txBody><a:bodyPr${body}/><a:p><a:pPr algn="${algn}"/><a:r>${rPr}<a:t>${t}</a:t></a:r></a:p></xdr:txBody>`;
const pic = (id: string, xfrm = "", crop = "", more = "", props = ""): string => `<xdr:pic><xdr:nvPicPr><xdr:cNvPr id="4" name="p"${more}/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="${id}"/>${crop}</xdr:blipFill><xdr:spPr><a:xfrm${xfrm}><a:off x="0" y="0"/><a:ext cx="952500" cy="476250"/></a:xfrm>${props}</xdr:spPr></xdr:pic>`;
const group = (xfrm: string, children: string): string => `<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="9" name="g"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm>${xfrm}</a:xfrm></xdr:grpSpPr>${children}</xdr:grpSp>`;
const SPACE = '<a:off x="0" y="0"/><a:ext cx="1000" cy="1000"/><a:chOff x="0" y="0"/><a:chExt cx="1000" cy="1000"/>';
const child = (x: number, y = 0, w = 500, h = 1000): string => sp({ props: solid("FF0000") }).replace('<a:off x="0" y="0"/><a:ext cx="952500" cy="476250"/>', `<a:off x="${x}" y="${y}"/><a:ext cx="${w}" cy="${h}"/>`);

const presets = ["rect", "roundRect", "ellipse", "triangle", "rtTriangle", "diamond", "parallelogram", "trapezoid", "pentagon", "hexagon", "octagon", "plus", "star4", "star5", "star8", "rightArrow", "leftArrow", "upArrow", "downArrow", "leftRightArrow", "upDownArrow", "chevron", "homePlate", "flowChartTerminator", "flowChartDecision", "flowChartProcess", "round1Rect", "bevel", "cloud", "can", "arc", "wedgeRectCallout", "wedgeRoundRectCallout", "wedgeEllipseCallout", "cloudCallout", "borderCallout1", "accentBorderCallout1", "callout1", "accentCallout1", "borderCallout2", "callout2", "borderCallout3", "callout3", "accentBorderCallout3", "noSuchPreset"];
const connectors = ["line", "straightConnector1", "bentConnector2", "bentConnector3", "bentConnector4", "bentConnector5", "curvedConnector2", "curvedConnector3", "curvedConnector4", "bentConnector9"];
const turns = ["", ' rot="5400000"', ' rot="10800000"', ' rot="1800000"', ' flipH="1"', ' flipV="1" rot="-5400000"', ' rot="2700000" flipH="1" flipV="1"'];
const adjusts: Record<string, string[]> = {
  roundRect: [gd("adj", 50000), gd("adj", 0), gd("adj", 90000)], can: [gd("adj", 50000), gd("adj", 0)],
  arc: [gd("adj1", 0) + gd("adj2", 10800000), gd("adj1", 5400000) + gd("adj2", 5400000), gd("adj1", 21600000) + gd("adj2", 16200000)],
  wedgeRectCallout: [gd("adj1", 0) + gd("adj2", 150000), gd("adj1", 90000) + gd("adj2", 10000), gd("adj1", -90000) + gd("adj2", 10000), gd("adj1", 30000) + gd("adj2", -90000), gd("adj1", 0) + gd("adj2", 0)],
  cloudCallout: [gd("adj1", 5000) + gd("adj2", 5000), gd("adj1", 120000) + gd("adj2", -90000)],
  borderCallout2: ["1", "2", "3", "4", "5", "6"].map((n) => gd(`adj${n}`, 12000 * Number(n))).join("").split("|"),
  bentConnector3: [gd("adj1", -20000), gd("adj1", 130000)], bentConnector5: [gd("adj1", 20000) + gd("adj2", 70000) + gd("adj3", 80000)], curvedConnector3: [gd("adj1", 10000)],
  rect: ['<a:gd name="adj" fmla="*/ 3 4 5"/><a:gd fmla="val 3"/><a:gd name="x"/>'],
};
const FILLED = solid("FFCC00") + ln("0000FF", '<a:headEnd type="oval"/><a:tailEnd type="triangle"/>', ' w="25400"');

const style = (fill: number, line: number): string => `<a:lnRef idx="${line}"><a:schemeClr val="accent2"/></a:lnRef><a:fillRef idx="${fill}"><a:schemeClr val="accent1"/></a:fillRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef>`;
const bodies = [
  `<xdr:txBody><a:bodyPr/><a:p><a:r><a:t>no properties</a:t></a:r></a:p></xdr:txBody>`,
  text("alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi"), text("alpha beta gamma delta epsilon zeta eta theta", "r", "", ' anchor="b"'), text("alpha beta gamma delta epsilon zeta eta theta", "l", "", ' wrap="none" anchor="t"'),
  text("漢字かな交じり文、折り返し。mixed text ok 한국어", "ctr", "", ""), text("averyveryveryveryveryveryverylongwordthatdoesnotfit in", "just", "", ""),
  `<xdr:txBody><a:bodyPr lIns="0" tIns="190500" rIns="381000" bIns="0" anchor="b"/><a:p><a:pPr algn="r"/><a:r><a:rPr sz="900" i="1"><a:latin typeface="Arial"/></a:rPr><a:t>one  two</a:t></a:r><a:br/><a:br/><a:r><a:rPr sz="2400"><a:latin typeface="+mn-lt"/></a:rPr><a:t> three </a:t></a:r><a:fld><a:t>field</a:t></a:fld><a:br/></a:p><a:p><a:endParaRPr sz="3000"/></a:p><a:p/><a:p><a:r><a:t/></a:r><a:r><a:t>   </a:t></a:r><a:r><a:t>last</a:t></a:r></a:p></xdr:txBody>`,
  `<xdr:txBody><a:p><a:r><a:t>no body\nproperties\there</a:t></a:r></a:p></xdr:txBody>`, `<xdr:txBody><a:bodyPr vertOverflow="clip"/>${"<a:p><a:r><a:t>row</a:t></a:r></a:p>".repeat(12)}</xdr:txBody>`,
];
const fills = ["<a:noFill/>", '<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="00AA00"/></a:gs><a:gs pos="100000"><a:srgbClr val="AA0000"/></a:gs></a:gsLst></a:gradFill>', '<a:pattFill prst="x"><a:fgClr><a:srgbClr val="123456"/></a:fgClr><a:bgClr><a:srgbClr val="FFFFFF"/></a:bgClr></a:pattFill>', '<a:blipFill><a:blip r:embed="rId1"/></a:blipFill>', '<a:solidFill><a:schemeClr val="accent1"><a:lumMod val="20000"/><a:lumOff val="80000"/></a:schemeClr></a:solidFill>', '<a:solidFill><a:schemeClr val="bg1"/></a:solidFill><a:ln><a:noFill/></a:ln>', "", '<a:solidFill><a:sysClr val="windowText" lastClr="222222"/></a:solidFill><a:ln w="38100"/>', `${solid("ABCDEF")}<a:ln w="12700"><a:prstDash val="dash"/>${solid("FEDCBA")}</a:ln>`];

const many = (list: string[]): string => list.map((s, i) => anchor((i % 6) * 3, Math.floor(i / 6) * 6, (i % 6) * 3 + 2, Math.floor(i / 6) * 6 + 5, s)).join("");

// Conditional formats: numbers, texts, blanks, booleans and errors in two columns, under one rule at a time
const cells = (rows: (string | number | boolean | undefined)[][]): string => `<sheetData>${rows.map((r, i) => `<row r="${i + 1}">${r.map((v, c) => {
  const ref = `${String.fromCharCode(65 + c)}${i + 1}`;
  if (v === undefined) return "";
  if (typeof v === "number") return `<c r="${ref}"><v>${v}</v></c>`;
  if (typeof v === "boolean") return `<c r="${ref}" t="b"><v>${v ? 1 : 0}</v></c>`;
  return v.startsWith("#") ? `<c r="${ref}" t="e"><v>${v}</v></c>` : `<c r="${ref}" t="str"><v>${v}</v></c>`;
}).join("")}</row>`).join("")}</sheetData>`;
const TABLE = cells([[1, "apple", 5], [2, "Banana", 5], [3, "apple pie", 7], [4, "", -2], [5, "  ", 0.5], [6, true, 100], [7, "#N/A", 3], [8, "BANANA", "x"], [9, "10", 9], [10, "é", 10]]);
const rule = (attrs: string, inner = ""): string => `<cfRule dxfId="0" ${attrs}>${inner}</cfRule>`;
const f = (...t: (string | number)[]): string => t.map((x) => `<formula>${x}</formula>`).join("");
const cfvo = (type: string, val?: string | number, gte = ""): string => `<cfvo type="${type}"${val === undefined ? "" : ` val="${val}"`}${gte}/>`;
const col = (c: string): string => `<color rgb="FF${c}"/>`;
const operators = ["lessThan", "lessThanOrEqual", "greaterThan", "greaterThanOrEqual", "equal", "notEqual", "between", "notBetween", "odd"];
const scale = (...p: string[]): string => `<colorScale>${p.join("")}</colorScale>`;
const rules: string[] = [
  ...operators.flatMap((o) => [f(5, 8), f('"apple"', '"banana"'), f(5)].map((x) => rule(`type="cellIs" operator="${o}"`, x))),
  rule('type="cellIs" operator="equal"', f("A1")), rule('type="cellIs" operator="greaterThan"', f("AVERAGE($A$1:$A$10)")), rule('type="cellIs" operator="between"', f("A1", "A1+1")), rule('type="cellIs" operator="equal"', f("")), rule('type="cellIs" operator="equal"'), rule('type="cellIs" operator="equal"', f("(((")), rule('type="cellIs" operator="equal"', f('"a""b"')), rule('type="cellIs" operator="notEqual"', f(" 7 ")), rule('type="cellIs"', f(5)), rule('type="cellIs" operator="equal"', f("TRUE")),
  ...["containsText", "notContainsText", "beginsWith", "endsWith"].flatMap((t) => ["an", "APPLE", "", "é"].map((x) => rule(`type="${t}" text="${x}"`))),
  ...["duplicateValues", "uniqueValues", "containsBlanks", "notContainsBlanks", "containsErrors", "notContainsErrors", "timePeriod"].map((t) => rule(`type="${t}"`)),
  ...["", ' rank="3"', ' rank="3" bottom="1"', ' rank="25" percent="1"', ' rank="25" percent="1" bottom="1"', ' rank="1" percent="1"', ' rank="500"', ' rank="500" bottom="1"', ' rank="0"', ' rank="2.5"'].map((a) => rule(`type="top10"${a}`)),
  rule('type="aboveAverage"'), rule('type="aboveAverage" aboveAverage="0"'),
  ...["MOD(A1,2)=0", "$A1>5", "A$1=1", "NOW()", "B1", "1/0", "NOPE(", "", "Sheet2!A1=3", "limit>A1", "ROW()=3", "A1:A3"].map((x) => rule('type="expression"', f(x))), rule('type="expression"'),
  rule('type="colorScale"', scale(cfvo("min"), cfvo("max"), col("FF0000"), col("00FF00"))), rule('type="colorScale"', scale(cfvo("min"), cfvo("percentile", 50), cfvo("max"), col("FF0000"), col("FFFF00"), col("00FF00"))), rule('type="colorScale"', scale(cfvo("num", 3), cfvo("num", 6), col("000000"), col("FFFFFF"))), rule('type="colorScale"', scale(cfvo("percent", 10), cfvo("percent", 90), '<color theme="4"/>', "<color/>")), rule('type="colorScale"', scale(cfvo("num", 5), cfvo("num", 5), col("000000"), col("FFFFFF"))), rule('type="colorScale"', scale(col("112233"))), rule('type="colorScale"', scale(cfvo("formula", "A1"), cfvo("percentile", 100), col("000000"), col("FFFFFF"))), rule('type="colorScale"', scale(cfvo("num", 9), cfvo("num", 1), col("000000"), col("FFFFFF"))),
  ...["", ' showValue="0"', ' showValue="1"'].map((a) => rule('type="dataBar"', `<dataBar${a}>${cfvo("min")}${cfvo("max")}${col("638EC6")}</dataBar>`)), rule('type="dataBar"', `<dataBar>${cfvo("num", 0)}${cfvo("num", 8)}</dataBar>`), rule('type="dataBar"', "<dataBar/>"), rule('type="dataBar"', `<dataBar>${cfvo("num", 4)}${cfvo("num", 4)}</dataBar>`),
  ...["", ' iconSet="3Arrows"', ' iconSet="4Rating"', ' iconSet="5Quarters" reverse="1"', ' iconSet="3Signs" showValue="0"'].map((a) => rule('type="iconSet"', `<iconSet${a}/>`)), rule('type="iconSet"', `<iconSet iconSet="3Flags">${cfvo("percent", 0)}${cfvo("num", 4, ' gte="0"')}${cfvo("num", 8)}</iconSet>`), rule('type="iconSet"', `<iconSet iconSet="5Boxes">${cfvo("percent", 0)}${cfvo("percentile", 20)}${cfvo("percentile", 40)}${cfvo("max")}${cfvo("num", "x")}</iconSet>`),
];
const DXF = `${X}<styleSheet ${NS}><fonts><font><sz val="11"/></font></fonts><cellXfs><xf/></cellXfs><dxfs><dxf><font><b/><i val="0"/><color rgb="FF9C0006"/></font><fill><patternFill><bgColor rgb="FFFFC7CE"/></patternFill></fill></dxf><dxf><fill><patternFill patternType="solid"><fgColor rgb="FF00FF00"/></patternFill></fill><font><i/></font></dxf><dxf/></dxfs></styleSheet>`;
const STYLED: Parts = { "xl/styles.xml": DXF };
const styleRel = [rel("rId90", "styles", "styles.xml")];
// One sheet per rule would hit the 5,000 sheets limit late, but 100 sheets are quick to read
const cfBook = book(
  rules.map((r, i): [string, string] => [`Sheet${i + 1}`, `${TABLE}<conditionalFormatting sqref="A1:C10">${r}</conditionalFormatting>`]), STYLED,
  '<definedNames><definedName name="limit">4</definedName><definedName name="Limit" localSheetId="1">2</definedName></definedNames>', styleRel);
const cfTogether = book([["S", `${TABLE}<conditionalFormatting sqref="A1:A10 C3:C5 bad C1:C1"><cfRule type="cellIs" operator="greaterThan" dxfId="1" priority="3">${f(4)}</cfRule><cfRule type="cellIs" operator="greaterThan" dxfId="0" priority="2">${f(7)}</cfRule><cfRule type="aboveAverage" dxfId="2" priority="1"/><cfRule type="top10" rank="2" dxfId="77"/><cfRule type="top10" rank="2"/></conditionalFormatting><conditionalFormatting sqref="A5:B6"><cfRule type="iconSet" priority="9"><iconSet/></cfRule><cfRule type="dataBar" priority="8"><dataBar showValue="0"/></cfRule><cfRule type="colorScale" priority="7">${scale(cfvo("min"), cfvo("max"), col("000000"), col("FFFFFF"))}</cfRule></conditionalFormatting><conditionalFormatting><cfRule type="expression" dxfId="0">${f("TRUE")}</cfRule></conditionalFormatting>`]], STYLED, "", styleRel);

// LibreOffice's conditional formats
const conditions = ["&gt;5", "&lt;=5", "!=5", "&lt;&gt;5", "=&quot;apple&quot;", "= 5", "=[.A1]", "&gt;[.$A$3]", "between(2;4)", "not-between(2,4)", "between(3)", "not-between([.A1];9)", "cell-content()&gt;5", "cell-content() &lt; 3", "cell-content-is-between(2;4)", "cell-content-is-not-between(2;4)", "formula-is(MOD([.A1];2)=0)", "is-true-formula([.A1]&gt;3)", "begins-with(&quot;app&quot;)", "ends-with(&quot;pie&quot;)", "contains-text(&quot;an&quot;)", "not-contains-text(&quot;an&quot;)", "contains-text(an)", "contains-text(&quot;a&quot;&quot;b&quot;)", "duplicate", "unique", "above-average", "below-average", "above-equal-average", "below-equal-average", "top-elements(3)", "bottom-elements(3)", "top-percent(25)", "bottom-percent(25)", "top-elements(0)", "top-elements(x)", "top-elements(9999)", "error", "no-error", "something-else", "", "&gt;", " &gt;= 5 "];
const odfNs = 'xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="fo" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:calcext="urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0"';
const words = ["apple", "Banana", "apple pie", "an", "x", "BANANA", "y", "a&quot;b"];
const num = (n: number): string => `<table:table-cell office:value-type="float" office:value="${n}"><text:p>${n}</text:p></table:table-cell>`;
const odsRows = words.map((w, i) => `<table:table-row>${num(i + 1)}<table:table-cell office:value-type="string"><text:p>${w}</text:p></table:table-cell>${num((i * 7) % 5)}</table:table-row>`).join("");
const ext = (range: string, inner: string): string => `<calcext:conditional-format calcext:target-range-address="${range}">${inner}</calcext:conditional-format>`;
const cond = (v: string, s = "Hot"): string => `<calcext:condition calcext:apply-style-name="${s}" calcext:value="${v}" calcext:base-cell-address="S.A1"/>`;
const entry = (tag: string, type: string, value: string, color = ""): string => `<calcext:${tag} calcext:value="${value}" calcext:type="${type}"${color}/>`;
const odsRules = [
  ...conditions.map((c) => ext("S.A1:S.C8", cond(c))),
  ext("S.A1:S.A8", `<calcext:color-scale>${entry("color-scale-entry", "minimum", "0", ' calcext:color="#ff0000"')}${entry("color-scale-entry", "percentile", "50", ' calcext:color="#ffff00"')}${entry("color-scale-entry", "maximum", "0", ' calcext:color="#00ff00"')}${entry("color-scale-entry", "maximum", "0")}</calcext:color-scale>`),
  ext("S.A1:S.A8", `<calcext:color-scale>${entry("color-scale-entry", "number", "2", ' calcext:color="nope"')}${entry("color-scale-entry", "percent", "80", ' calcext:color="#00ff00"')}</calcext:color-scale>`),
  ext("S.A1:S.A8", `<calcext:data-bar calcext:positive-color="#112233">${entry("formatting-entry", "auto-minimum", "0")}${entry("formatting-entry", "auto-maximum", "0")}</calcext:data-bar>`), ext("S.A1:S.A8", "<calcext:data-bar/>"),
  ext("S.A1:S.A8", `<calcext:icon-set calcext:icon-set-type="4Arrows">${["0", "25", "50", "75"].map((v) => entry("formatting-entry", "percent", v)).join("")}</calcext:icon-set>`), ext("S.A1:S.A8", "<calcext:icon-set/>"),
  ext("S.A3:S.A1 $S.$C$2 S.B99999999 bad B4:B2", cond("&gt;0") + cond("&gt;1", "Auto") + cond("&gt;1", "Common") + cond("&gt;1", "None")), ext("nothing", cond("&gt;0")), ext("S.A1:S.A8", cond("&gt;2", "Light") + "<calcext:other/>" + cond("&gt;1", "Clear")),
];
const cellStyle = (n: string, c: string, t: string): string => `<style:style style:name="${n}" style:family="table-cell"><style:table-cell-properties${c}/><style:text-properties${t}/></style:style>`;
const odsCf = zipSync({
  mimetype: [strToU8("application/vnd.oasis.opendocument.spreadsheet"), { level: 0 }],
  "content.xml": strToU8(`${X}<office:document-content ${odfNs}><office:automatic-styles>${cellStyle("Auto", ' fo:background-color="#0000ff"', ' fo:font-weight="600" fo:color="#ABCDEF"')}</office:automatic-styles><office:body><office:spreadsheet>${odsRules.map((r, i) => `<table:table table:name="${i === 0 ? "S" : `S${i}`}">${odsRows}<calcext:conditional-formats>${r}</calcext:conditional-formats></table:table>`).join("")}</office:spreadsheet></office:body></office:document-content>`),
  "styles.xml": strToU8(`${X}<office:document-styles ${odfNs}><office:styles>${cellStyle("Hot", ' fo:background-color="#ff0000"', ' fo:font-weight="bold"')}${cellStyle("Auto", ' fo:background-color="#ffffff"', "")}${cellStyle("Light", ' fo:background-color="transparent"', ' fo:font-weight="300" fo:font-style="italic"')}${cellStyle("Clear", "", "")}</office:styles><office:automatic-styles>${cellStyle("Common", "", ' fo:font-style="italic"')}</office:automatic-styles></office:document-styles>`),
});

// Sparklines, tables, filters, outlines
const spark = (attrs: string, series: string, ...items: [string, string][]): string => `<x14:sparklineGroup${attrs}>${series}<x14:sparklines>${items.map(([a, b]) => `<x14:sparkline><xm:f>${a}</xm:f><xm:sqref>${b}</xm:sqref></x14:sparkline>`).join("")}</x14:sparklines></x14:sparklineGroup>`;
const extras = book([
  ["S", `<cols><col min="2" max="4" outlineLevel="2"/><col min="6" max="6" collapsed="1"/></cols>${cells([[1, "a", 3], [4, 5, true], [7, 8, 9]]).replace('<row r="2">', '<row r="2" outlineLevel="1">').replace('<row r="3">', '<row r="3" outlineLevel="3" hidden="1" collapsed="1">')}<autoFilter ref="B2:A1"/><tableParts/><extLst><ext><x14:sparklineGroups xmlns:x14="x" xmlns:xm="m">${spark("", '<x14:colorSeries rgb="FF00AA00"/>', ["S!A1:C1", "E1"], ["A1:C2", "E2:F3"], ["", "E3"], ["S!A1:B1", ""])}${spark(' type="column"', "", ["'O''Brien 1'!$A$1:$B$2", "G1"], ["None!A1:B1", "G2"], ["s!A1:B1", "G3"])}${spark(' type="stacked"', '<x14:colorSeries theme="5"/>', ["S!A1:Z100", "H1"], ["bad", "H2"])}</x14:sparklineGroups></ext></extLst>`],
  ["O'Brien 1", cells([[11, 12], [13, "x"]])],
], {
  "xl/worksheets/_rels/sheet1.xml.rels": rels(rel("rId1", "table", "../tables/1.xml"), rel("rId2", "table", "../tables/2.xml"), rel("rId3", "table", "../tables/3.xml"), rel("rId4", "table", "../tables/none.xml")),
  "xl/tables/1.xml": `${X}<table ${NS} name="Plain" ref="A1:B3" headerRowCount="0"><tableStyleInfo name=""/></table>`, "xl/tables/2.xml": `${X}<table ${NS} ref="C3:A1"/>`, "xl/tables/3.xml": `${X}<table ${NS} displayName="x" ref="nope"/>`,
});

const one = (ext: string, body: string, off = point("from", 1, 1, 9525, 19050)): string => `<xdr:oneCellAnchor>${off}${ext}${body}</xdr:oneCellAnchor>`;
const absolute = (body: string, pos = '<xdr:pos x="95250" y="190500"/>', ext = '<xdr:ext cx="952500" cy="476250"/>'): string => `<xdr:absoluteAnchor>${pos}${ext}${body}</xdr:absoluteAnchor>`;
const chart = (id: string, attr = "r:id"): string => `<xdr:graphicFrame><a:graphic><a:graphicData><c:chart ${attr}="${id}"/></a:graphicData></a:graphic></xdr:graphicFrame>`;
const EXT = '<xdr:ext cx="952500" cy="476250"/>';
const box = sp({ props: solid("00FF00") });
const placing = [
  anchor(1, 1, 3, 5, box), anchor(3, 3, 3, 3, box), anchor(5, 5, 2, 2, box), anchor(8, 8, 12, 20, box), one(EXT, box), one("", box), one(EXT, box, ""), one(EXT, box, point("from", 30, 40)), absolute(box), absolute(box, ""), absolute(box, undefined, '<xdr:ext cx="99999999999" cy="1"/>'),
  one('<xdr:ext cx="9525" cy="952500"/>', box), one('<xdr:ext cx="9525" cy="952500"/>', pic("rId1")), one('<xdr:ext cx="9525" cy="952500"/>', chart("rId4")),
  anchor(1, 1, 5, 9, chart("rId4")), anchor(1, 1, 5, 9, chart("rId4", "id")), anchor(1, 1, 5, 9, chart("rId9")), anchor(1, 1, 5, 9, chart("rId77")), anchor(1, 1, 5, 9, chart("rId1").replace("rId1", "")),
  ...["rId1", "rId2", "rId3", "rId5", "rId6", "rId7", "rId8", "rId77", ""].map((id) => anchor(0, 0, 4, 6, pic(id))),
  `<mc:AlternateContent><mc:Choice>${anchor(0, 0, 1, 1, box)}</mc:Choice><mc:Fallback>${anchor(2, 2, 3, 3, box)}</mc:Fallback></mc:AlternateContent>`, `<mc:AlternateContent><mc:Fallback>${anchor(2, 2, 3, 3, box)}</mc:Fallback></mc:AlternateContent>`, "<xdr:other/>", anchor(0, 0, 1, 1, ""),
].join("");
const pictures = [pic("rId1", ' rot="5400000"', '<a:srcRect l="10000"/>'), pic("rId1", "", "<a:srcRect/>"), pic("rId1", ' flipH="1"'), pic("rId1", "", '<a:srcRect t="-5000" r="20000" b="1"/>', "", ln("FF0000")), pic("rId1", ' rot="1800000"', "", "", ln("FF0000", '<a:prstDash val="dot"/>', ' w="50800"')), pic("rId1", ' rot="60000"', "", ' hidden="1"'), pic("rId2", ' rot="5400000"'), pic("rId3", ' flipV="1"'), pic("rId7", ' rot="5400000"'), pic("rId5", ' rot="5400000"'), group(SPACE, pic("rId1")), group(SPACE, pic("rId2") + pic("rId1", ' rot="2700000"'))];
const groups = [
  group(SPACE, child(0) + child(500)), group('<a:off x="0" y="0"/><a:ext cx="1000" cy="1000"/><a:chOff x="100" y="50"/><a:chExt cx="0" cy="500"/>', child(0) + child(500, 100, 10, 20)), group("", child(5)), group(SPACE, group('<a:off x="250" y="250"/><a:ext cx="500" cy="500"/><a:chOff x="0" y="0"/><a:chExt cx="100" cy="100"/>', child(10, 20, 30, 40)) + child(0)),
  group(SPACE, sp({ prst: "straightConnector1", tag: "cxnSp", props: ln("0000FF") })), [...Array(12)].reduce((inner: string) => group(SPACE, child(0) + inner), child(900)), child(1) + child(2), group(SPACE, sp({ hidden: true, props: solid("FF0000") }) + child(7).replace(/<a:off[^>]*>/, "")),
];
const styled = [...[[0, 0], [1, 1], [1, 0], [0, 2]].map(([a, b]) => sp({ style: style(a!, b!), body: text("styled", "ctr", "") })), sp({ style: style(1, 1), props: ln("00FF00").replace(solid("00FF00"), "") }), sp({ style: style(1, 1), props: "<a:noFill/><a:ln><a:noFill/></a:ln>" }), sp({ geom: '<a:custGeom/>', props: solid("AA00AA") }), sp({ geom: "", props: solid("AA00AA") }), sp({ ext: "", xfrm: ' rot="1800000"', props: solid("AA00AA") }), ...fills.map((p) => sp({ props: p })), ...fills.map((p) => sp({ prst: "line", props: p }))];

interface Case { name: string; file: string; bytes: Uint8Array; password?: string; recalc?: boolean }
const list = (xs: string[]): string[] => xs.flatMap((p) => ["", ...(adjusts[p] ?? [])].map((av) => sp({ prst: p, av, props: FILLED })));
const cases: Case[] = [
  { name: "xlsx", file: "a.xlsx", bytes: xlsx() }, { name: "features", file: "f.xlsx", bytes: xlsxFeatures() }, { name: "features recalculated", file: "f.xlsx", bytes: xlsxFeatures(), recalc: true },
  { name: "presets", file: "s.xlsx", bytes: drawn(many(list(presets))) },
  { name: "connectors", file: "s.xlsx", bytes: drawn(many([...list(connectors), ...connectors.map((p) => sp({ prst: p, tag: "cxnSp", props: ln("FF0000", '<a:headEnd type="triangle"/>') })), sp({ prst: "rect", tag: "cxnSp" })])) },
  { name: "turned shapes", file: "s.xlsx", bytes: drawn(many(["downArrow", "can", "ellipse", "roundRect", "bentConnector3", "straightConnector1", "wedgeRectCallout"].flatMap((p) => turns.map((t) => sp({ prst: p, xfrm: t, props: FILLED, body: text("t") }))))) },
  { name: "texts", file: "s.xlsx", bytes: drawn(many([...bodies, ...bodies].map((b, i) => sp({ prst: i < bodies.length ? "rect" : "ellipse", xfrm: i < bodies.length ? "" : ' rot="5400000"', props: solid("FFFFFF"), body: b })))) },
  { name: "styles and fills", file: "s.xlsx", bytes: drawn(many(styled)) }, { name: "groups", file: "s.xlsx", bytes: drawn(many(groups)) }, { name: "pictures", file: "s.xlsx", bytes: drawn(many(pictures)) },
  { name: "anchors", file: "s.xlsx", bytes: drawn(placing, GRID) },
  { name: "rules", file: "c.xlsx", bytes: cfBook }, { name: "rules together", file: "c.xlsx", bytes: cfTogether }, { name: "ods rules", file: "c.ods", bytes: odsCf }, { name: "extras", file: "e.xlsx", bytes: extras },
  // After a recalculation the rules look at the new values
  { name: "rules recalculated", file: "c.xlsx", bytes: book([["S", `<sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><f>A1*10</f><v>0</v></c></row><row r="2"><c r="A2"><v>2</v></c><c r="B2"><f>A2*10</f><v>50</v></c></row></sheetData><conditionalFormatting sqref="B1:B2"><cfRule type="colorScale" priority="1">${scale(cfvo("min"), cfvo("max"), col("000000"), col("FFFFFF"))}</cfRule></conditionalFormatting>`]]), recalc: true },
];

/** The value as the export has it: bytes as their digest. */
const exported = (_: string, v: unknown): unknown => v instanceof Uint8Array ? { sha256: createHash("sha256").update(v).digest("hex"), length: v.length } : v;
const RANGE = { firstRow: 0, firstCol: 0, lastRow: 199, lastCol: 25 };
const results = [];
for (const c of cases) {
  const h = await openBytes(c.file, c.bytes, c.password);
  if (c.recalc) await h.recalc();
  results.push({ name: c.name, file: c.file, recalc: c.recalc === true, bytes: Buffer.from(c.bytes).toString("base64"), sheets: h.sheets.map((_: unknown, i: number) => ({ window: h.window(i, RANGE), objects: h.objects(i) })) });
}

// The corpus after a recalculation: the cells that it changed, and those it added or removed
const recalculated = [];
const table = readFileSync(join(process.env.CORPUS!, "MANIFEST.md"), "utf8").split("\n").filter((l) => l.startsWith("|")).map((l) => l.split("|").map((x) => x.trim().replace(/^`|`$/g, "")));
const head = table[0]!, path = head.findIndex((x) => /path|file/i.test(x)), secret = head.findIndex((x) => /password/i.test(x));
for (const row of table.slice(2)) {
  const file = row[path]!;
  if (!file.startsWith("sheet/")) continue;
  const password = secret >= 0 && !["", "-", "–", "—"].includes(row[secret]!) ? row[secret] : undefined;
  let h;
  try { h = await openBytes(file, new Uint8Array(readFileSync(join(process.env.CORPUS!, file))), password); } catch { continue; }
  const count = Math.min(5, h.sheets.length);
  const windows = () => [...Array(count).keys()].map((i) => h.window(i, RANGE));
  const before = windows();
  await h.recalc();
  // Cells by address, so that one that is gone shows as null
  const sheets = windows().map((cells, i) => {
    const key = (c: { row: number; col: number }) => `${c.row},${c.col}`;
    const old = new Map(before[i].map((c: { row: number; col: number }) => [key(c), JSON.stringify(c)]));
    const changed = cells.filter((c: { row: number; col: number }) => { const same = old.get(key(c)) === JSON.stringify(c); old.delete(key(c)); return !same; });
    return { cells: cells.length, changed, gone: [...old.keys()] };
  });
  recalculated.push({ file, sheets });
}
writeFileSync(process.argv.at(-1)!, `${JSON.stringify({ cases: results, recalculated }, exported)}\n`);
console.log(`recorded ${results.length} workbooks and ${recalculated.length} recalculations, ${recalculated.reduce((n, r) => n + r.sheets.reduce((m: number, s: { changed: unknown[] }) => m + s.changed.length, 0), 0)} changed cells`);
