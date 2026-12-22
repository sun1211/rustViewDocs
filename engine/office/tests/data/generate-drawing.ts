// Records what `$SRC`'s drawing core answers for random DrawingML. Run from the `$SRC` checkout:
//   ELECTRON_RUN_AS_NODE=1 <electron> <vite-node.mjs> <this file> -- <drawing.jsonl> [<full.jsonl>]
// The first file gets a committed sample, the second every case. Line one is the package the shapes read from.
import { appendFileSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";

const ENGINE = `${process.cwd()}/packages/engine-ts`;
const PACK = `${process.cwd()}/packages/fonts`;
const { FontDb } = await import(`${ENGINE}/src/fonts/font-db.ts`);
const { parseXml } = await import(`${ENGINE}/src/package/xml.ts`);
const { OpcPackage } = await import(`${ENGINE}/src/package/opc.ts`);
const { parseTheme, colorOf, fillOf, lineOf } = await import(`${ENGINE}/src/slides/theme.ts`);
const { drawDiagram, drawShapeTree } = await import(`${ENGINE}/src/slides/render.ts`);
const { chartDrawing } = await import(`${ENGINE}/src/chart/chart.ts`);
const { formatValue } = await import(`${ENGINE}/src/sheet/numfmt.ts`);
const { POLY, ELLIPSE, ROUND, LINES } = await import(`${ENGINE}/src/slides/shapes.ts`);
// fflate is the engine's own dependency, so it is resolved from there
const { zipSync, strToU8 } = createRequire(`${ENGINE}/package.json`)("fflate");

const manifest = JSON.parse(readFileSync(`${PACK}/manifest.json`, "utf8"));
const fonts = new FontDb();
fonts.add(manifest.fonts.map((f: any) => ({ id: f.file, family: f.family, style: f.style, bytes: new Uint8Array(readFileSync(`${PACK}/${f.file}`)) })));

let seed = 0x5a17;
const next = (): number => {
  seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
  return seed / 0x100000000;
};
const int = (n: number): number => Math.floor(next() * n);
const pick = <T>(list: readonly T[]): T => list[int(list.length)]!;
const chance = (p: number): boolean => next() < p;
const many = (n: number, make: (i: number) => string): string => Array.from({ length: n }, (_, i) => make(i)).join("");
const opt = (p: number, make: () => string): string => (chance(p) ? make() : "");
const att = (name: string, p: number, values: readonly (string | number)[]): string => opt(p, () => ` ${name}="${pick(values)}"`);

const HEX = ["FF0000", "336699", "00AA00", "000000", "FFFFFF", "abc123", "zz", "12345"];
const SCHEME = ["dk1", "lt1", "accent1", "accent2", "accent6", "bg1", "tx1", "hlink", "phClr", "nope"];
const mods = (): string => many(int(3), () => `<${pick(["lumMod", "lumOff", "tint", "shade", "alpha"])} val="${pick([0, 20000, 50000, 75000, 100000, 130000])}"/>`);
const color = (): string => pick([
  () => `<srgbClr val="${pick(HEX)}">${mods()}</srgbClr>`,
  () => `<schemeClr val="${pick(SCHEME)}">${mods()}</schemeClr>`,
  () => `<sysClr val="${pick(["window", "windowText"])}"${att("lastClr", 0.5, HEX)}/>`,
  () => `<prstClr val="${pick(["black", "red", "grey", "orange", "teal"])}">${mods()}</prstClr>`,
])();
const fill = (rid = true): string => pick([
  () => `<solidFill>${color()}</solidFill>`,
  () => `<gradFill><gsLst>${many(int(4), () => `<gs pos="${pick([0, 30000, 100000])}">${color()}</gs>`)}</gsLst>${opt(0.6, () => `<lin ang="${pick([0, 5400000, 2700000])}"/>`)}</gradFill>`,
  () => `<noFill/>`,
  () => `<pattFill><fgClr>${color()}</fgClr></pattFill>`,
  () => (rid ? `<blipFill><blip r:embed="${pick(["rId1", "rId2", "rId9"])}"/>${opt(0.4, () => `<srcRect l="10000" t="5000"/>`)}</blipFill>` : "<noFill/>"),
])();
const ln = (): string => `<ln${att("w", 0.7, [0, 6350, 12700, 50800])}>${opt(0.2, () => "<noFill/>")}${opt(0.7, () => `<solidFill>${color()}</solidFill>`)}${opt(0.3, () => `<prstDash val="${pick(["solid", "dash", "dot"])}"/>`)}${opt(0.3, () => `<headEnd type="${pick(["none", "triangle"])}"/>`)}${opt(0.3, () => `<tailEnd type="${pick(["none", "arrow"])}"/>`)}</ln>`;
const effects = (): string => `<effectLst>${opt(0.6, () => `<outerShdw dist="${pick([0, 38100, 9000000])}" dir="${pick([0, 2700000, 5400000])}" blurRad="${pick([0, 50800, 5000000])}">${opt(0.7, color)}</outerShdw>`)}${opt(0.3, () => `<glow rad="${pick([0, 101600, 9000000])}">${opt(0.7, color)}</glow>`)}${opt(0.3, () => `<softEdge rad="${pick([0, 63500])}"/>`)}${opt(0.3, () => `<reflection${att("blurRad", 0.5, [6350])}${att("stA", 0.5, [50000])}${att("endPos", 0.5, [0, 35000])}${att("dist", 0.5, [50800])}${att("sy", 0.5, [-100000, 50000])}/>`)}${opt(0.1, () => "<innerShdw/>")}</effectLst>`;
const emu = (from: number, to: number): number => Math.round((from + next() * (to - from)) * 12700);
const xfrm = (tag = "a:xfrm", p = 0.97): string => opt(p, () => `<${tag.replace("a:", "")}${att("rot", 0.2, [0, 1800000, 5400000, -2700000])}${att("flipH", 0.15, ["1", "0"])}${att("flipV", 0.15, ["1"])}><off x="${emu(-20, 500)}" y="${emu(-20, 300)}"/><ext cx="${emu(0, 300)}" cy="${emu(0, 200)}"/></${tag.replace("a:", "")}>`);

const WORDS = ["a", "the", "of", "slide", "information", "internationalization", "x", "3.14", "naïve", "שלום", "“q”", "fi"];
const SPACE = [" ", " ", " ", "  ", "\u00a0", "\t"];
const words = (): string => `${opt(0.2, () => " ")}${Array.from({ length: int(10) }, () => pick(WORDS)).join(pick(SPACE))}${opt(0.5, () => " ")}`;
const rPr = (tag: string): string => `<${tag}${att("sz", 0.5, [800, 1200, 1800, 3200, 0, 500000])}${att("b", 0.3, ["1", "0", "true"])}${att("i", 0.2, ["1", "0"])}${att("u", 0.15, ["sng", "none"])}${att("strike", 0.1, ["sngStrike", "noStrike"])}${att("baseline", 0.1, [30000, -25000, 0])}>${opt(0.2, () => (chance(0.7) ? `<solidFill>${color()}</solidFill>` : `<gradFill><gsLst><gs>${color()}</gs></gsLst></gradFill>`))}${opt(0.3, () => `<latin typeface="${pick(["+mj-lt", "+mn-lt", "Arial", "Times New Roman", "Courier New", "Nothing Sans"])}"/>`)}${opt(0.12, () => `<hlinkClick r:id="${pick(["rId4", "rId5", "rId99", ""])}"${att("action", 0.5, ["ppaction://hlinksldjump", "ppaction://hlinkshowjump?jump=nextslide", "ppaction://hlinkshowjump?jump=endshow", "ppaction://x"])}/>`)}</${tag}>`;
const spacing = (tag: string): string => `<${tag}>${chance(0.5) ? `<spcPts val="${pick([0, 600, 1200])}"/>` : `<spcPct val="${pick([0, 50000, 90000, 150000])}"/>`}</${tag}>`;
const pPr = (tag: string): string => `<${tag}${att("lvl", 0.3, [0, 1, 2, 8, 12])}${att("algn", 0.4, ["l", "ctr", "r", "just"])}${att("marL", 0.3, [0, 228600, 457200])}${att("indent", 0.3, [-228600, 0, 228600])}>${opt(0.2, () => spacing("lnSpc"))}${opt(0.2, () => spacing("spcBef"))}${opt(0.2, () => spacing("spcAft"))}${opt(0.1, () => `<buClr>${color()}</buClr>`)}${opt(0.15, () => `<buFont typeface="${pick(["Arial", "Wingdings", "Symbol"])}"/>`)}${opt(0.35, () => pick([() => "<buNone/>", () => `<buChar char="${pick(["•", "-", "»"])}"/>`, () => `<buAutoNum type="${pick(["arabicPeriod", "romanLcParenR", "romanUcPeriod", "alphaLcParenBoth", "alphaUcPeriod", "arabicPlain"])}"${att("startAt", 0.4, [1, 3, 27, 1999])}/>`])())}${opt(0.2, () => rPr("defRPr"))}</${tag}>`;
const para = (): string => `<p>${opt(0.6, () => pPr("pPr"))}${many(int(4), () => pick([() => `<r>${opt(0.6, () => rPr("rPr"))}<t>${words()}</t></r>`, () => `<r><t>${words()}</t></r>`, () => `<br/>`, () => `<fld type="${pick(["slidenum", "datetime1"])}"><t>7</t></fld>`])())}${opt(0.2, () => `<endParaRPr sz="${pick([800, 2400, 0])}"/>`)}</p>`;
const txBody = (): string => `<txBody><bodyPr${att("lIns", 0.2, [0, 91440, 500000])}${att("tIns", 0.2, [0, 91440])}${att("anchor", 0.4, ["t", "ctr", "b"])}${att("wrap", 0.2, ["none", "square"])}>${opt(0.3, () => `<normAutofit${att("fontScale", 0.4, [50000, 90000])}${att("lnSpcReduction", 0.3, [10000, 20000])}/>`)}</bodyPr>${opt(0.2, () => `<lstStyle>${pPr("lvl1pPr")}${pPr("lvl2pPr")}</lstStyle>`)}${many(1 + int(3), para)}</txBody>`;

const PRESETS = [...Object.keys(POLY), ...ELLIPSE, ...ROUND, ...LINES, "rect", "custGeom", "somethingElse"] as string[];
const custGeom = (): string => `<custGeom><pathLst>${many(int(3), () => `<path${att("w", 0.8, [0, 100, 21600])}${att("h", 0.8, [100, 21600])}>${many(int(6), () => { const pt = () => `<pt x="${int(200)}" y="${int(200)}"/>`; return pick([() => `<moveTo>${pt()}</moveTo>`, () => `<lnTo>${pt()}</lnTo>`, () => `<cubicBezTo>${pt()}${pt()}${pt()}</cubicBezTo>`, () => `<quadBezTo>${pt()}${pt()}</quadBezTo>`, () => "<close/>", () => `<arcTo wR="1" hR="1"/>`])(); })}</path>`)}</pathLst></custGeom>`;
const geometry = (): string => {
  const prst = pick(PRESETS);
  if (prst === "custGeom") return custGeom();
  return opt(0.95, () => `<prstGeom prst="${prst}">${opt(0.3, () => `<avLst><gd fmla="val ${pick([0, 5000, 30000, 50000])}"/></avLst>`)}</prstGeom>`);
};
let id = 1;
const nv = (tag: string): string => `<${tag}><cNvPr id="${id++}" name="${pick(["", "Title 1", "Box"])}"${att("hidden", 0.04, ["1"])}>${opt(0.1, () => `<hlinkClick r:id="${pick(["rId4", "rId5"])}" action="${pick(["", "ppaction://hlinksldjump"])}"/>`)}</cNvPr></${tag}>`;
const sp = (): string => {
  const cxn = chance(0.12), tag = cxn ? "cxnSp" : pick(["sp", "sp", "sp", "wsp"]);
  const head = tag === "wsp" ? `<cNvPr id="${id++}" name="W"/>` : nv(cxn ? "nvCxnSpPr" : "nvSpPr");
  return `<${tag}>${head}<spPr>${xfrm()}${geometry()}${opt(0.6, () => fill())}${opt(0.5, ln)}${opt(0.2, effects)}</spPr>${opt(0.25, () => `<style><lnRef idx="${pick([0, 1, 2])}">${color()}</lnRef><fillRef idx="${pick([0, 1])}">${color()}</fillRef></style>`)}${opt(0.45, txBody)}</${tag}>`;
};
const pic = (): string => `<pic>${nv("nvPicPr").replace("</nvPicPr>", `${opt(0.2, () => `<nvPr><${pick(["videoFile", "audioFile"])} r:link="rId8"/></nvPr>`)}</nvPicPr>`)}<blipFill><blip r:embed="${pick(["rId1", "rId1", "rId2", "rId3", "rId9", "rId10"])}"/>${opt(0.3, () => `<srcRect l="${pick([0, 10000])}" r="20000"/>`)}</blipFill><spPr>${xfrm()}${opt(0.3, effects)}</spPr></pic>`;
const cell = (): string => `<tc${att("gridSpan", 0.15, [2, 3, 9])}${att("hMerge", 0.08, ["1"])}${att("vMerge", 0.08, ["1"])}>${opt(0.6, txBody)}<tcPr>${opt(0.3, () => fill(false))}</tcPr></tc>`;
const table = (): string => `<tbl><tblPr${att("firstRow", 0.5, ["1"])}${att("bandRow", 0.5, ["1"])}>${opt(0.3, () => `<tableStyleId>x</tableStyleId>`)}</tblPr><tblGrid>${many(1 + int(4), () => `<gridCol w="${emu(20, 90)}"/>`)}</tblGrid>${many(int(4), () => `<tr${att("h", 0.8, [370840, 700000])}>${many(int(5), cell)}</tr>`)}</tbl>`;
const frame = (): string => `<graphicFrame>${nv("nvGraphicFramePr")}${xfrm("xfrm")}<graphic><graphicData>${pick([table, table, () => `<chart r:id="${pick(["rId3", "rId3", "rId99"])}"/>`, () => `<relIds r:dm="${pick(["rId6", "rId6", "rId99"])}"/>`, () => "<oleObj/>"])()}</graphicData></graphic></graphicFrame>`;
const group = (depth: number): string => `<grpSp><grpSpPr>${opt(0.9, () => `<xfrm><off x="${emu(0, 200)}" y="${emu(0, 200)}"/><ext cx="${emu(10, 300)}" cy="${emu(10, 300)}"/>${opt(0.9, () => `<chOff x="${emu(0, 100)}" y="${emu(0, 100)}"/><chExt cx="${pick([0, emu(10, 300)])}" cy="${emu(10, 300)}"/>`)}</xfrm>`)}</grpSpPr>${nodes(depth + 1)}</grpSp>`;
function nodes(depth: number): string {
  return many(1 + int(depth ? 2 : 4), () => {
    const r = next();
    if (r < 0.55) return sp();
    if (r < 0.7) return pic();
    if (r < 0.85) return frame();
    if (r < 0.93 && depth < 3) return group(depth);
    return `<AlternateContent><Choice>${sp()}</Choice><Fallback>${sp()}</Fallback></AlternateContent>`;
  });
}

const theme = (): string => `<theme><themeElements><clrScheme>${["dk1", "lt1", "accent1", "accent2", "hlink"].map((n) => opt(0.7, () => `<${n}><srgbClr val="${pick(HEX)}"/></${n}>`)).join("")}</clrScheme><fontScheme><majorFont><latin typeface="${pick(["Cambria", "Arial", ""])}"/></majorFont><minorFont><latin typeface="${pick(["Calibri", "Times New Roman", ""])}"/></minorFont></fontScheme></themeElements></theme>`;

// ---- charts ----
const FORMATS = ["General", "0", "0.00", "#,##0", "#,##0.00", "0%", "0.0%", "$#,##0", "0.00E+00", "# ?/?", "m/d/yyyy", "#,##0;[Red](#,##0)", "0.0,", ""];
const value = (): string => pick([() => String(int(100)), () => String(Math.round(next() * 1e6) / 100), () => String(-int(50)), () => "0", () => String(int(3) * 1e9), () => "abc", () => "NaN", () => ""])();
const points = (n: number, make: () => string): string => many(n, (i) => opt(0.9, () => `<pt idx="${chance(0.95) ? i : i + 40}"><v>${make()}</v></pt>`));
const numList = (tag: string, n: number): string => `<${tag}><numRef><numCache><ptCount val="${n}"/>${points(n, value)}</numCache></numRef></${tag}>`;
const series = (n: number, scatter: boolean): string => many(int(4), () => `<ser>${opt(0.7, () => `<tx><strRef><strCache><pt idx="0"><v>${pick(["Sales", "Costs", "A long series name indeed", ""])}</v></pt></strCache></strRef></tx>`)}${opt(0.3, () => `<spPr>${opt(0.2, color)}<solidFill>${color()}</solidFill></spPr>`)}${opt(0.1, () => `<spPr>${color()}<ln/></spPr>`)}${scatter ? numList("xVal", n) + numList("yVal", n) : `${opt(0.8, () => `<cat><strRef><strCache>${points(n, () => pick(["Jan", "February", "March 2026", "Q4", ""]))}</strCache></strRef></cat>`)}${numList("val", n)}`}</ser>`);
const chartXml = (): string => {
  const n = int(8), kind = pick(["barChart", "barChart", "bar3DChart", "lineChart", "areaChart", "pieChart", "doughnutChart", "scatterChart", "radarChart"]);
  const grouping = pick(["clustered", "stacked", "percentStacked", "standard"]);
  const one = (k: string): string => `<${k}>${opt(0.6, () => `<barDir val="${pick(["col", "bar"])}"/>`)}${opt(0.6, () => `<grouping val="${grouping}"/>`)}${opt(0.3, () => `<marker val="${pick(["0", "1"])}"/>`)}${opt(0.3, () => `<gapWidth val="${pick([0, 50, 300])}"/>`)}${opt(0.3, () => `<holeSize val="${pick([10, 75])}"/>`)}${opt(0.4, () => `<scatterStyle val="${pick(["lineMarker", "marker"])}"/>`)}${series(n, k === "scatterChart")}</${k}>`;
  return `<chartSpace><chart>${opt(0.5, () => `<title><tx><rich><p><r><t>${pick(["Revenue", "A title", " "])}</t></r></p></rich></tx></title>`)}${opt(0.1, () => `<autoTitleDeleted val="1"/>`)}<plotArea>${one(kind)}${opt(0.12, () => one(pick(["lineChart", "areaChart"])))}<valAx><scaling>${opt(0.15, () => `<min val="${pick([-10, 0, 5])}"/>`)}${opt(0.15, () => `<max val="${pick([1, 100, 5000])}"/>`)}</scaling>${opt(0.5, () => `<numFmt formatCode="${pick(FORMATS)}"/>`)}</valAx></plotArea>${opt(0.6, () => `<legend>${opt(0.8, () => `<legendPos val="${pick(["r", "b", "t", "l"])}"/>`)}</legend>`)}</chart></chartSpace>`;
};

// ---- number formats ----
const PIECES = ["0", "0", "#", "#", "?", ".", ",", "%", "/", " ", "-", "(", ")", "$", "E+", "E-", "@", '"u"', "\\x", "_)", "*-", "[Red]", "[Color3]", "[$€-407]", "[>100]", "[<=0]", "[=5]", "y", "yy", "yyyy", "m", "mm", "mmm", "mmmm", "mmmmm", "d", "dd", "ddd", "dddd", "h", "hh", "s", "ss", ".0", ".00", ":", "AM/PM", "a/p", "[h]", "[mm]", "[ss]", "16", "8"];
const BUILT = ["General", "0", "0.00", "#,##0", "#,##0.00", "0%", "0.00%", "0.00E+00", "# ?/?", "# ??/??", "m/d/yyyy", "d-mmm-yy", "h:mm AM/PM", "h:mm:ss", "[h]:mm:ss", "mm:ss", "mmss.0", "##0.0E+0", "@", "#,##0 ;(#,##0)", '_($* #,##0.00_);_($* \\(#,##0.00\\);_($* "-"??_);_(@_)', "000-0000", "#.##", "0.0,,", "# ?/16", "?/?"];
const code = (): string => (chance(0.45) ? pick(BUILT) : Array.from({ length: 1 + int(3) }, () => Array.from({ length: 1 + int(7) }, () => pick(PIECES)).join("")).join(";"));
const number = (): number => pick([() => int(1000), () => -int(1000), () => Math.round(next() * 1e8) / 1000, () => next(), () => -next(), () => 0, () => 1.005, () => int(60000) + next(), () => int(70), () => next() * 1e13, () => next() * 1e-11, () => 2958465.5, () => 3000000])();
const formatted = (): any => {
  const c = code(), v = chance(0.05) ? pick<any>(["text", true, false]) : number();
  const date1904 = chance(0.08);
  // A number also travels as text: the reader's JSON parser may miss its last bit
  return { code: c, value: v, exact: String(v), date1904, out: formatValue(v, c, { date1904 }) };
};

// ---- the package ----
const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhWpRAAAAAElFTkSuQmCC", "base64");
const NS = "http://schemas.openxmlformats.org";
const rel = (rid: string, type: string, target: string, external = false): string => `<Relationship Id="${rid}" Type="${NS}/officeDocument/2006/relationships/${type}" Target="${target}"${external ? ' TargetMode="External"' : ""}/>`;
const diagramShapes = `<drawing xmlns:dsp="x"><spTree><sp><spPr><xfrm><off x="0" y="0"/><ext cx="914400" cy="457200"/></xfrm><prstGeom prst="chevron"/><solidFill><schemeClr val="accent1"/></solidFill></spPr><txBody><bodyPr/><p><r><t>Step one</t></r></p></txBody></sp></spTree></drawing>`;
const zip = zipSync({
  "[Content_Types].xml": strToU8(`<Types xmlns="${NS}/package/2006/content-types"/>`),
  "ppt/slides/slide1.xml": strToU8("<sld/>"),
  "ppt/slides/slide2.xml": strToU8("<sld/>"),
  "ppt/media/a.png": new Uint8Array(png),
  "ppt/media/b.svg": strToU8("<svg/>"),
  "ppt/media/v.mp4": new Uint8Array([1, 2, 3, 4]),
  "ppt/media/c.emf": new Uint8Array([9, 9, 9]),
  "ppt/charts/chart1.xml": strToU8(`<chartSpace><chart><plotArea><barChart><ser><val><numRef><numCache><ptCount val="2"/><pt idx="0"><v>3</v></pt><pt idx="1"><v>5</v></pt></numCache></numRef></val></ser></barChart></plotArea></chart></chartSpace>`),
  "ppt/diagrams/data1.xml": strToU8(`<dataModel><extLst><ext><dataModelExt relId="rId7"/></ext></extLst></dataModel>`),
  "ppt/diagrams/drawing1.xml": strToU8(diagramShapes),
  "ppt/slides/_rels/slide1.xml.rels": strToU8(`<Relationships xmlns="${NS}/package/2006/relationships">${rel("rId1", "image", "../media/a.png")}${rel("rId2", "image", "../media/b.svg")}${rel("rId3", "chart", "../charts/chart1.xml")}${rel("rId4", "hyperlink", "https://example.org/x", true)}${rel("rId5", "slide", "slide2.xml")}${rel("rId6", "diagramData", "../diagrams/data1.xml")}${rel("rId7", "diagramDrawing", "../diagrams/drawing1.xml")}${rel("rId8", "video", "../media/v.mp4")}${rel("rId9", "image", "https://example.org/linked.png", true)}${rel("rId10", "image", "../media/c.emf")}</Relationships>`),
});
const PART = "ppt/slides/slide1.xml";
const pkg = new OpcPackage(zip, { maxZipEntries: 1000, maxPartBytes: 1 << 26, maxTotalBytes: 1 << 28, maxCompressionRatio: 1000, maxXmlDepth: 256, maxXmlNodes: 2_000_000 });

const json = (v: unknown): string => JSON.stringify(v, (_k, x) => (x instanceof Uint8Array ? `bytes:${x.length}` : x));
const caught = <T>(run: () => T): T | { error: true } => {
  try { return run(); } catch { return { error: true }; }
};

function tree(): any {
  id = 1;
  const t = theme(), xml = `<spTree>${nodes(0)}</spTree>`;
  const parsed = parseXml(xml), th = parseTheme(parseXml(t), undefined);
  if (chance(0.3)) {
    // Word's way in: its own root transform, and the host draws the text of shapes without a body
    const root = { ox: int(50), oy: int(50), sx: pick([1, 0.5, 2]), sy: pick([1, 0.5]) };
    const hook = (_sp: unknown, box: any) => ({ items: [{ type: "rect", ...box.rect, fill: box.flipH ? "#ff0000" : "#0000ff" }], runs: [], links: [] });
    return { theme: t, xml, root, out: caught(() => drawShapeTree(pkg, PART, parsed, root, th, fonts, hook)) };
  }
  return { theme: t, xml, out: caught(() => drawDiagram(pkg, PART, parsed, th, fonts)) };
}

function chart(): any {
  const xml = chartXml(), w = pick([200, 480, 40]), h = pick([150, 300, 30]);
  return { xml, w, h, out: caught(() => chartDrawing(parseXml(xml), w, h)) };
}

const paintCase = (): any => {
  const t = theme(), mapped = chance(0.3), ph = chance(0.5) ? "#123456" : undefined;
  const th = parseTheme(parseXml(t), mapped ? parseXml(`<clrMap bg1="dk1" tx1="accent2"/>`) : undefined);
  const xml = `<spPr>${many(1 + int(3), () => pick([() => fill(), ln, () => "<effectLst/>"])())}</spPr>`, holder = `<a>${color()}</a>`;
  const node = parseXml(xml);
  return { theme: t, mapped, ph, xml, holder, fill: fillOf(node, th, ph) ?? null, line: lineOf(node, th, ph) ?? null, color: colorOf(parseXml(holder), th, ph) ?? null };
};

/** What random input rarely reaches: thick arrows, three banded rows, an axis step between two round numbers. */
function targeted(): any[] {
  const box = '<xfrm><off x="127000" y="127000"/><ext cx="2540000" cy="1270000"/></xfrm>';
  const arrows = `<spTree><cxnSp><nvCxnSpPr><cNvPr id="1" name="a"/></nvCxnSpPr><spPr>${box}<ln w="50800"><solidFill><srgbClr val="336699"/></solidFill><headEnd type="triangle"/><tailEnd type="arrow"/></ln></spPr></cxnSp></spTree>`;
  const row = `<tr h="370840"><tc><txBody><bodyPr/><p><r><t>cell</t></r></p></txBody><tcPr/></tc></tr>`;
  const banded = `<spTree><graphicFrame>${box}<graphic><graphicData><tbl><tblPr firstRow="1" bandRow="1"/><tblGrid><gridCol w="2540000"/></tblGrid>${row.repeat(4)}</tbl></graphicData></graphic></graphicFrame></spTree>`;
  const t = "<theme/>", th = parseTheme(parseXml(t), undefined);
  const trees = [arrows, banded].map((xml) => ({ tree: { theme: t, xml, out: drawDiagram(pkg, PART, parseXml(xml), th, fonts) } }));
  // A top value of 14 makes a raw step of 2.8 ticks
  const xml = `<chartSpace><chart><plotArea><barChart><ser><val><numRef><numCache><ptCount val="2"/><pt idx="0"><v>3</v></pt><pt idx="1"><v>14</v></pt></numCache></numRef></val></ser></barChart></plotArea></chart></chartSpace>`;
  return [...trees, { chart: { xml, w: 480, h: 300, out: chartDrawing(parseXml(xml), 480, 300) } }];
}

const [sample, full] = process.argv.filter((a) => a.endsWith(".jsonl"));
if (!sample) throw new Error("name the output file");
const head = json({ package: Buffer.from(zip).toString("hex"), presets: Object.keys(POLY).length });
writeFileSync(sample, `${head}\n`);
if (full) writeFileSync(full, `${head}\n`);
let kept = 0;
const TOTAL = full ? 6000 : 400;
for (let i = 0; i < TOTAL; i++) {
  const kind = i % 4;
  const body = kind === 0 ? { tree: tree() } : kind === 1 ? { chart: chart() } : kind === 2 ? { formats: Array.from({ length: 40 }, formatted) } : { paint: paintCase() };
  const line = `${json({ i, ...body })}\n`;
  if (full) appendFileSync(full, line);
  if (i < 320) { appendFileSync(sample, line); kept++; }
}
for (const [n, body] of targeted().entries()) appendFileSync(sample, `${json({ i: 100_000 + n, ...body })}\n`);
console.log(`${kept} of ${TOTAL} cases`);
