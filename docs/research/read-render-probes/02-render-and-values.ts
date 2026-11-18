// Second round of probes: render limits, Word relationship cost and layout time, CSV values, deck open cost, relationship prefix.
// Run from the repo root: node --expose-gc node_modules/.bin/vite-node <this file>.
import { performance } from "node:perf_hooks";

// The repo root: run the probe from there
const REPO = process.cwd();
const { createTsEngine } = await import(`${REPO}/packages/engine-ts/dist/index.js`);
const core = await import(`${REPO}/packages/core/dist/index.js`);
const { zipSync, unzipSync, strToU8, strFromU8 } = await import(`${REPO}/node_modules/fflate/esm/index.mjs`);
const fx = await import(`${REPO}/packages/engine-ts/test/fixtures/ooxml.ts`);
const sl = await import(`${REPO}/packages/engine-ts/test/fixtures/slides.ts`);
const tf = await import(`${REPO}/packages/engine-ts/test/fixtures/text-formats.ts`);

const LIMITS = core.limitsFor("desktop");
const open = (name: string, bytes: Uint8Array, limits = LIMITS): Promise<any> => createTsEngine().open({ name, bytes, limits });
const ms = (t0: number): number => Math.round(performance.now() - t0);
const section = (t: string): void => console.log(`\n=== ${t}`);

// ---------------------------------------------------------------- Q1: tile area is not bounded
// NOTE: a 60,000 x 60,000 pt area at scale 16 was tried once and ended the probe process (about 30 s of memory pressure, no catchable
// error). It is left out on purpose: do not add it back on a machine you care about.
section("Q1 renderArea with a huge area (protocol only checks that numbers are finite; core only checks the scale)");
{
  const h: any = await open("a.docx", fx.docx());
  for (const [label, area, scale] of [
    ["one Letter page at the max scale 16", { x: 0, y: 0, w: 612, h: 792 }, 16],
    ["area 1e9 x 1e9 pt at scale 1", { x: 0, y: 0, w: 1e9, h: 1e9 }, 1],
  ] as const) {
    const t0 = performance.now(); const rss0 = process.memoryUsage().rss;
    try { const b = await h.renderArea({ page: 0, scale, area }); console.log(`${label}: ${b.width}x${b.height} px, ${ms(t0)} ms, RSS +${Math.round((process.memoryUsage().rss - rss0) / 1048576)} MiB`); }
    catch (e) { const err = e as Error; console.log(`${label}: ${err.constructor.name}(${err.message}) after ${ms(t0)} ms  [typed ViewDocs error: ${err instanceof core.ViewDocsError}]`); }
  }
}

// ---------------------------------------------------------------- Q2: Word with many hyperlinks
section("Q2 docx with many hyperlinks (each its own relationship): open + first layout");
for (const n of [2000, 5000, 10000]) {
  const files = unzipSync(fx.docx());
  const paras = Array.from({ length: n }, (_, i) => `<w:p><w:hyperlink r:id="hl${i}"><w:r><w:t>link ${i}</w:t></w:r></w:hyperlink></w:p>`).join("");
  const doc = strFromU8(files["word/document.xml"]!).replace(/<w:body>[\s\S]*?(<w:sectPr|<\/w:body>)/, `<w:body>${paras}$1`);
  files["word/document.xml"] = strToU8(doc);
  const rels = strFromU8(files["word/_rels/document.xml.rels"]!);
  files["word/_rels/document.xml.rels"] = strToU8(rels.replace("</Relationships>", Array.from({ length: n }, (_, i) => `<Relationship Id="hl${i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="http://example.com/${i}" TargetMode="External"/>`).join("") + "</Relationships>"));
  const z = zipSync(files);
  const t0 = performance.now(); const h: any = await open("l.docx", z); const tOpen = ms(t0);
  const t1 = performance.now(); const pages = h.pageCount; const links = h.links(0).length;
  console.log(`${n} hyperlinks: open ${tOpen} ms, layout ${ms(t1)} ms, ${pages} pages, ${links} links on page 1`);
}

// ---------------------------------------------------------------- Q3: layout time of a long document
section("Q3 long docx: first layout time and truncation (maxPages " + LIMITS.maxPages + ")");
for (const n of [5000, 20000, 60000]) {
  const t0 = performance.now(); const h: any = await open("long.docx", fx.docx({ paragraphs: n })); const tOpen = ms(t0);
  const t1 = performance.now(); const pages = h.pageCount;
  console.log(`${n} paragraphs: open ${tOpen} ms, first layout ${ms(t1)} ms -> ${pages} pages, warnings at open+layout: ${JSON.stringify(h.warnings.map((w: any) => w.code))}`);
}

// ---------------------------------------------------------------- Q4: CSV values shown vs values in the file
section("Q4 CSV: what the viewer shows for values that look like numbers");
{
  const csv = new TextEncoder().encode("id,phone,big,sci,text\n00123,0912345678,1234567890123456789,1e3,abc\n007,+84901234567,12345678901234567890123,1E400,x\n");
  const h: any = await open("v.csv", csv);
  const cells = h.window(0, { firstRow: 1, firstCol: 0, lastRow: 2, lastCol: 4 });
  console.log("file    : 00123 | 0912345678 | 1234567890123456789 | 1e3 | abc   //   007 | +84901234567 | 12345678901234567890123 | 1E400 | x");
  for (const r of [1, 2]) console.log(`viewer  : ${cells.filter((c: any) => c.row === r).map((c: any) => c.text).join(" | ")}`);
}
section("Q4b CSV with more cells than allowed: which error does the user get?");
{
  const rows = Array.from({ length: 300 }, (_, i) => `${i},${i},${i}`).join("\n");
  const t0 = performance.now();
  try { await open("big.csv", new TextEncoder().encode(rows), { ...LIMITS, maxCellWindow: 1 }); console.log("opened"); }
  catch (e) { const err = e as Error; console.log(`${err.constructor.name}(${err.message}) after ${ms(t0)} ms`); }
}

// ---------------------------------------------------------------- Q5: relationship namespace prefix
section("Q5 pptx whose presentation part uses another prefix than 'r' for the relationships namespace");
{
  const base = sl.pptxOf([{ tree: sl.rectShape(2, 0, 0, 914400, 914400, "FF0000") }, { tree: sl.rectShape(2, 0, 0, 914400, 914400, "00FF00") }]);
  const files = unzipSync(base);
  const pres = strFromU8(files["ppt/presentation.xml"]!);
  files["ppt/presentation.xml"] = strToU8(pres.replaceAll("xmlns:r=", "xmlns:rel=").replaceAll(" r:id=", " rel:id="));
  const h: any = await open("p.pptx", zipSync(files));
  console.log(`slides found: ${h.slideCount} of 2, warnings: ${JSON.stringify(h.warnings.map((w: any) => `${w.code}x${w.count}`))}`);
  const w = strFromU8(unzipSync(fx.docx())["word/document.xml"]!);
  const files2 = unzipSync(fx.docx());
  files2["word/document.xml"] = strToU8(w.replaceAll("xmlns:r=", "xmlns:rel=").replaceAll(" r:id=", " rel:id=").replaceAll(" r:embed=", " rel:embed="));
  const hd: any = await open("p.docx", zipSync(files2));
  console.log(`docx with the same prefix change: ${hd.pageCount} page(s), links on page 1: ${hd.links(0).length} (the fixture has hyperlinks and pictures)`);
  const hOrig: any = await open("p.docx", fx.docx());
  console.log(`docx original: links on page 1: ${hOrig.links(0).length}`);
}

// ---------------------------------------------------------------- Q6: deck open cost grows with the slide count (every slide is parsed at open)
section("Q6 deck of N distinct slides (40 shapes each): open time, heap kept");
for (const n of [250, 1000, 2000]) {
  const shapes = Array.from({ length: 40 }, (_, i) => sl.rectShape(i + 2, (i % 10) * 900000, Math.floor(i / 10) * 900000, 800000, 800000, "336699")).join("");
  const z = sl.pptxOf(Array.from({ length: n }, () => ({ tree: shapes })));
  (globalThis as any).gc?.();
  const h0 = process.memoryUsage().heapUsed, t0 = performance.now();
  const h: any = await open("d.pptx", z);
  (globalThis as any).gc?.();
  console.log(`${n} slides (${Math.round(z.length / 1024)} KiB file): open ${ms(t0)} ms, heap kept +${Math.round((process.memoryUsage().heapUsed - h0) / 1048576)} MiB, slideCount=${h.slideCount}`);
}
console.log("\ndone");
