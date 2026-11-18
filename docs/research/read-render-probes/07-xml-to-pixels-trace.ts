// Trace: one small Word, Slides and Sheet sample, stage by stage, through the real code (built dist).
// Stages printed: detect (core) → XML tree → model → layout or scene → pixels or cell text. Nothing is mocked.
// Run from the repo root after `pnpm typecheck`: node_modules/.bin/vite-node docs/research/read-render-probes/07-xml-to-pixels-trace.ts
// The repo root: run the probe from there
const REPO = process.cwd();
const core = await import(`${REPO}/packages/core/dist/index.js`);
const grid = await import(`${REPO}/packages/core/dist/features/grid-view/text-layout.js`);
const coords = await import(`${REPO}/packages/core/dist/features/paged-view/coordinates.js`);
const { parseXml } = await import(`${REPO}/packages/engine-ts/dist/package/xml.js`);
const { OpcPackage } = await import(`${REPO}/packages/engine-ts/dist/package/opc.js`);
const { readDocx } = await import(`${REPO}/packages/engine-ts/dist/word/docx.js`);
const { WordLayout } = await import(`${REPO}/packages/engine-ts/dist/word/layout.js`);
const { readPptx } = await import(`${REPO}/packages/engine-ts/dist/slides/deck.js`);
const { renderSlide } = await import(`${REPO}/packages/engine-ts/dist/slides/render.js`);
const { readXlsx } = await import(`${REPO}/packages/engine-ts/dist/sheet/xlsx.js`);
const { createSheetHandle } = await import(`${REPO}/packages/engine-ts/dist/sheet/handle.js`);
const { formatValue } = await import(`${REPO}/packages/engine-ts/dist/sheet/numfmt.js`);
const { FontDb } = await import(`${REPO}/packages/engine-ts/dist/fonts/font-db.js`);
const { ImageCache, renderScene } = await import(`${REPO}/packages/engine-ts/dist/scene/render-scene.js`);
const { readFontPack } = await import(`${REPO}/packages/node/dist/fonts.js`);
const fx = await import(`${REPO}/packages/engine-ts/test/fixtures/ooxml.ts`);
const sl = await import(`${REPO}/packages/engine-ts/test/fixtures/slides.ts`);

const LIMITS = core.limitsFor("desktop");
const fonts = new FontDb();
fonts.add(readFontPack(`${REPO}/packages/fonts`));
const head = (t: string): void => console.log(`\n${"=".repeat(8)} ${t}`);
const show = (label: string, v: unknown): void => console.log(`${label}: ${JSON.stringify(v)}`);
/** One XML node as a short line: name{attrs}[children]. */
const brief = (n: any, depth = 0): string => typeof n === "string" ? JSON.stringify(n) : `${n.name}${Object.keys(n.attrs).length ? JSON.stringify(n.attrs) : ""}${n.children.length && depth < 5 ? `[${n.children.map((c: any) => brief(c, depth + 1)).join(", ")}]` : ""}`;
/** Where the ink is and how much of it, in a bitmap. */
function ink(b: { width: number; height: number; rgba: Uint8Array }, bg: [number, number, number]): { count: number; box: number[]; sample: number[] } {
  let count = 0, x0 = b.width, y0 = b.height, x1 = -1, y1 = -1, sample: number[] = [];
  for (let y = 0; y < b.height; y++) for (let x = 0; x < b.width; x++) {
    const i = (y * b.width + x) * 4;
    // A pixel counts as ink when it differs clearly from the page colour
    if (Math.abs(b.rgba[i]! - bg[0]) + Math.abs(b.rgba[i + 1]! - bg[1]) + Math.abs(b.rgba[i + 2]! - bg[2]) > 120) { count++; x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y); if (!sample.length) sample = [b.rgba[i]!, b.rgba[i + 1]!, b.rgba[i + 2]!, b.rgba[i + 3]!]; }
  }
  return { count, box: [x0, y0, x1, y1], sample };
}

// ======================================================================================= WORD
head("WORD: <w:p> to pixels");
const BODY = `<w:p><w:pPr><w:jc w:val="center"/><w:spacing w:before="240" w:after="120"/></w:pPr>` +
  `<w:r><w:rPr><w:b/><w:sz w:val="32"/><w:color w:val="FF0000"/></w:rPr><w:t>Hello</w:t></w:r>` +
  `<w:r><w:t xml:space="preserve"> world</w:t></w:r></w:p>`;
const docx = fx.docxBody(BODY);
// 0. core: first-pass routing
show("0 core detectKind", core.detectKind(docx, "a.docx"));
// 1. XML → tree (prefixes dropped, attributes by local name)
const wdoc = parseXml(`<w:document xmlns:w="w"><w:body>${BODY}</w:body></w:document>`);
console.log(`1 xml tree: ${brief(wdoc.children[0]!)}`);
// 2. tree → model
const model = readDocx(new OpcPackage(docx, LIMITS), LIMITS);
const p0: any = model.blocks[0];
show("2 model paragraph props", { align: p0.props.align, before: p0.props.before, after: p0.props.after, lineMul: p0.props.lineMul });
show("2 model inlines", p0.inlines.map((i: any) => ({ t: i.t, text: i.text, font: i.style.font, size: i.style.size, bold: i.style.bold, color: i.style.color })));
show("2 section (points)", { w: model.finalSection.w, h: model.finalSection.h, left: model.finalSection.left, top: model.finalSection.top });
// 3. model → layout → scene items
const lay = new WordLayout(model, fonts, { view: { mode: "print", markup: true, fieldCodes: false, paper: "light" }, maxPages: LIMITS.maxPages }).layout();
const scene = lay.pages[0]!.scene;
console.log(`3 layout: ${lay.pages.length} page, scene ${scene.width} x ${scene.height} pt`);
for (const it of scene.items as any[]) console.log(`  item ${it.type} x=${it.x.toFixed(2)} y=${it.y.toFixed(2)} "${it.text}" font=${it.font.family} ${it.font.size}pt bold=${it.font.bold} color=${it.color} width=${it.width.toFixed(2)}`);
show("3 text layer run", { text: lay.pages[0]!.runs[0]?.text, rect: lay.pages[0]!.runs[0]?.rect });
// 4. core plans the bitmap, the engine rasterises exactly that many pixels
const dpr = 2, zoom = 1, scale = coords.renderScale(zoom, dpr);
const plan = coords.planBitmap(scene.width, scene.height, scale);
show("4 core planBitmap", { scale: +plan.scale.toFixed(6), w: plan.w, h: plan.h });
const bmp = renderScene(scene, { scale: plan.scale, paper: "light" }, fonts, new ImageCache());
show("4 engine bitmap", { w: bmp.width, h: bmp.height, sameAsPlan: bmp.width === plan.w && bmp.height === plan.h });
show("4 ink (light paper)", ink(bmp, [255, 255, 255]));
const dark = renderScene(scene, { scale: plan.scale, paper: "dark" }, fonts, new ImageCache());
show("4 ink (dark paper, page colour #1e1e1e)", ink(dark, [30, 30, 30]));

// ======================================================================================= SLIDES
head("SLIDES: <p:sp> to pixels");
const SP = `<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="914400" y="457200"/><a:ext cx="4572000" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="DDEEFF"/></a:solidFill></p:spPr>` +
  `<p:txBody><a:bodyPr anchor="ctr"/><a:p><a:pPr algn="ctr"/><a:r><a:rPr sz="2400" b="1"><a:solidFill><a:srgbClr val="003366"/></a:solidFill></a:rPr><a:t>Quarterly plan</a:t></a:r></a:p></p:txBody></p:sp>`;
const pptx = sl.pptxOf([{ tree: SP }]);
show("0 core detectKind", core.detectKind(pptx, "a.pptx"));
const deck = readPptx(new OpcPackage(pptx, LIMITS));
show("2 deck", { slideSizePt: deck.size, slides: deck.slides.length, slide0: { hidden: deck.slides[0]!.hidden, title: deck.slides[0]!.title, clickGroups: deck.slides[0]!.groups.length } });
const r = renderSlide(deck, 0, fonts, LIMITS.maxMediaBytes);
console.log(`3 scene: ${r.scene.width} x ${r.scene.height} pt, background ${r.scene.background}`);
for (const it of r.scene.items as any[]) console.log(`  item ${it.type} ${it.type === "text" ? `x=${it.x.toFixed(2)} y=${it.y.toFixed(2)} "${it.text}" ${it.font.size}pt bold=${it.font.bold} color=${it.color}` : `x=${it.x ?? ""} y=${it.y ?? ""} w=${it.w ?? ""} h=${it.h ?? ""} fill=${JSON.stringify(it.fill ?? it.d?.slice(0, 40))}`}`);
show("3 hit-test shape", r.shapes.map((s: any) => ({ id: s.shapeId, rect: s.rect, name: s.name })));
const sb = renderScene(r.scene, { scale: 1 }, fonts, new ImageCache());
show("4 bitmap at scale 1", { w: sb.width, h: sb.height, ink: ink(sb, [255, 255, 255]) });

// ======================================================================================= SHEET
head("SHEET: <c> to cell text");
const files: Record<string, string> = {
  "[Content_Types].xml": `<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>`,
  "_rels/.rels": `<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>`,
  "xl/workbook.xml": `<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>`,
  "xl/_rels/workbook.xml.rels": `<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>`,
  "xl/styles.xml": `<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="1"><numFmt numFmtId="164" formatCode="#,##0.00;[Red]-#,##0.00"/></numFmts><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts><fills count="1"><fill><patternFill patternType="none"/></fill></fills><borders count="1"><border/></borders><cellXfs count="4"><xf numFmtId="0"/><xf numFmtId="164"/><xf numFmtId="14"/><xf numFmtId="10"/></cellXfs></styleSheet>`,
  "xl/worksheets/sheet1.xml": `<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1">` +
    `<c r="A1" t="inlineStr"><is><t>Hello</t></is></c><c r="B1" s="1"><v>-1234.5</v></c><c r="C1" s="2"><v>45000</v></c><c r="D1" s="3"><v>0.256</v></c>` +
    `<c r="E1"><v>123456789012</v></c><c r="F1" t="b"><v>1</v></c><c r="G1" t="e"><v>#DIV/0!</v></c><c r="H1" s="1"><f>B1*2</f><v>-2469</v></c></row></sheetData></worksheet>`,
};
const xlsx = fx.zip(files);
show("0 core detectKind", core.detectKind(xlsx, "a.xlsx"));
const wb = readXlsx(new OpcPackage(xlsx, LIMITS));
const cells = wb.sheets[0]!.model.rows.get(0)!;
console.log("2 model cells (raw value, style id, formula):");
for (const [c, cell] of [...cells.entries()].sort((a, b) => a[0] - b[0])) console.log(`  col ${c}: raw=${JSON.stringify(cell.raw)} style=${cell.style}${cell.formula ? ` formula=${cell.formula}` : ""}  numFmt="${wb.styles[cell.style]?.numFmt}"`);
const handle: any = createSheetHandle(wb, { limits: LIMITS, encrypted: false });
const view = handle.window(0, { firstRow: 0, firstCol: 0, lastRow: 0, lastCol: 7 });
console.log("3 engine window() = what core and the painter receive:");
for (const v of view) console.log(`  col ${v.col}: text="${v.text}" numeric=${v.numeric}${v.color ? ` color=${v.color}` : ""}${v.error ? ` error=${v.error}` : ""}  → core effectiveAlign(general)=${grid.effectiveAlign(v, "general")}`);
// 3b. the same formatter on its own, to show the section choice
for (const [value, code] of [[-1234.5, "#,##0.00;[Red]-#,##0.00"], [0.256, "0.00%"], [45000, "yyyy-mm-dd"], [1234.5, "General"], [1e12, "General"], [7, "0;-0;\"zero\""], [0, "0;-0;\"zero\""]] as const) {
  console.log(`  formatValue(${value}, ${JSON.stringify(code)}) = ${JSON.stringify(formatValue(value, code))}`);
}
// 4. core decisions the painter applies: hashes for numbers that do not fit, spill of text into empty neighbours
const metrics: any = { colW: () => 64 };
const hello = view.find((v: any) => v.col === 0), money = view.find((v: any) => v.col === 1);
show("4 shouldShowHashes(number 7 chars wide, column 40 px)", grid.shouldShowHashes(money, 56, 40));
show("4 shouldShowHashes(text, same widths)", grid.shouldShowHashes(hello, 56, 40));
show("4 overflowColumns(text 150 px, columns of 64 px, right neighbours empty)", grid.overflowColumns(metrics, 0, 0, 150, () => true));
show("4 overflowColumns(same, neighbour B1 not empty)", grid.overflowColumns(metrics, 0, 0, 150, (_r: number, c: number) => c !== 1));

// ======================================================================================= PAPER (RR-18)
head("PAPER: the page pixel under each theme");
for (const paper of ["light", "dark", "sepia"] as const) {
  // Pixel (0,0) is page, not ink: it shows what the scene's background became
  const b = renderScene(scene, { scale: 1, paper }, fonts, new ImageCache());
  show(`${paper} page pixel (0,0)`, [...b.rgba.slice(0, 4)]);
}
