// Probe: does a line break fall at a no-break space (U+00A0)? Word and PowerPoint never break there.
// The layout splits text with /(\s+)/ and JavaScript's \s includes U+00A0, U+202F and U+3000, so the question is real.
// Run from the repo root after `pnpm typecheck`: node_modules/.bin/vite-node docs/research/read-render-probes/08-nbsp-line-breaking.ts
// The repo root: run the probe from there
const REPO = process.cwd();
const core = await import(`${REPO}/packages/core/dist/index.js`);
const { OpcPackage } = await import(`${REPO}/packages/engine-ts/dist/package/opc.js`);
const { readDocx } = await import(`${REPO}/packages/engine-ts/dist/word/docx.js`);
const { WordLayout } = await import(`${REPO}/packages/engine-ts/dist/word/layout.js`);
const { readPptx } = await import(`${REPO}/packages/engine-ts/dist/slides/deck.js`);
const { renderSlide } = await import(`${REPO}/packages/engine-ts/dist/slides/render.js`);
const { FontDb } = await import(`${REPO}/packages/engine-ts/dist/fonts/font-db.js`);
const { readFontPack } = await import(`${REPO}/packages/node/dist/fonts.js`);
const fx = await import(`${REPO}/packages/engine-ts/test/fixtures/ooxml.ts`);
const sl = await import(`${REPO}/packages/engine-ts/test/fixtures/slides.ts`);

const LIMITS = core.limitsFor("desktop");
const fonts = new FontDb();
fonts.add(readFontPack(`${REPO}/packages/fonts`));

// A pair of long words joined by a no-break space, then an ordinary space, repeated: "AAAAAAAAAA<NBSP>BBBBBBBBBB "
const PAIR = "AAAAAAAAAA BBBBBBBBBB ";
const TEXT = PAIR.repeat(24);
/** Counts lines that end with the first word of a pair (a break fell at the no-break space) and lines that start with the second. */
function breaksAtNbsp(lines: readonly string[]): { lines: number; endingAtFirstWord: number; sample: string[] } {
  const clean = lines.map((l) => l.replace(/ /g, "~").trimEnd());
  return { lines: clean.length, endingAtFirstWord: clean.filter((l) => /A$/.test(l)).length, sample: clean.slice(0, 3) };
}

// ---- Word: the paragraph is laid out on a US Letter page (468 pt of text width, 11 pt Calibri)
const model = readDocx(new OpcPackage(fx.docxBody(`<w:p><w:r><w:t xml:space="preserve">${TEXT}</w:t></w:r></w:p>`), LIMITS), LIMITS);
const lay = new WordLayout(model, fonts, { view: { mode: "print", markup: true, fieldCodes: false, paper: "light" }, maxPages: LIMITS.maxPages }).layout();
console.log("Word  :", JSON.stringify(breaksAtNbsp(lay.pages[0]!.runs.map((r: any) => r.text))));

// ---- Slides: the same text in text boxes of several widths (whether a break lands on the no-break space depends on the width)
let worst = { widthPt: 0, endingAtFirstWord: -1, lines: 0 };
for (let widthPt = 300; widthPt <= 420; widthPt += 15) {
  const box = `<p:sp><p:nvSpPr><p:cNvPr id="2" name="t"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="${widthPt * 12700}" cy="4572000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:rPr sz="1100"/><a:t>${TEXT}</a:t></a:r></a:p></p:txBody></p:sp>`;
  const deck = readPptx(new OpcPackage(sl.pptxOf([{ tree: box }]), LIMITS));
  const r = breaksAtNbsp(renderSlide(deck, 0, fonts, LIMITS.maxMediaBytes).runs.map((x: any) => x.text));
  console.log(`Slides box ${widthPt} pt: ${r.lines} lines, ${r.endingAtFirstWord} end at the first word of a pair`);
  if (r.endingAtFirstWord > worst.endingAtFirstWord) worst = { widthPt, endingAtFirstWord: r.endingAtFirstWord, lines: r.lines };
}
console.log("Slides worst:", JSON.stringify(worst));
