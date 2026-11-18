// Probes for the read/render review: each one builds a crafted file and reports what the built engine (dist) does with it.
// Run from the repo root after `pnpm typecheck` (the probes load the built dist): node_modules/.bin/vite-node <this file>. Nothing here touches the repo or any real document.
import { performance } from "node:perf_hooks";

// The repo root: run the probe from there
const REPO = process.cwd();
const { createTsEngine } = await import(`${REPO}/packages/engine-ts/dist/index.js`);
const core = await import(`${REPO}/packages/core/dist/index.js`);
const { parseXml, attr } = await import(`${REPO}/packages/engine-ts/dist/package/xml.js`);
const { OpcPackage } = await import(`${REPO}/packages/engine-ts/dist/package/opc.js`);
const { readXlsx } = await import(`${REPO}/packages/engine-ts/dist/sheet/xlsx.js`);
const { zipSync, unzipSync, strToU8, strFromU8 } = await import(`${REPO}/node_modules/fflate/esm/index.mjs`);
const fx = await import(`${REPO}/packages/engine-ts/test/fixtures/ooxml.ts`);
const sl = await import(`${REPO}/packages/engine-ts/test/fixtures/slides.ts`);
const bin = await import(`${REPO}/packages/engine-ts/test/fixtures/binary.ts`);

const LIMITS = core.limitsFor("desktop");
const open = (name: string, bytes: Uint8Array, extra: Record<string, unknown> = {}, limits = LIMITS) =>
  createTsEngine().open({ name, bytes, limits, ...extra });
const outcome = async (label: string, fn: () => Promise<unknown>): Promise<void> => {
  const t0 = performance.now();
  try { await fn(); console.log(`${label}: OPENED (${Math.round(performance.now() - t0)} ms)`); }
  catch (e) { const err = e as Error; console.log(`${label}: ${err.constructor.name}(${err.message}) after ${Math.round(performance.now() - t0)} ms`); }
};
const section = (t: string): void => console.log(`\n=== ${t}`);

// Replaces one part of a package (null removes it), keeping every other part as it is
function withPart(pkg: Uint8Array, name: string, content: string | null): Uint8Array {
  const files = unzipSync(pkg);
  if (content === null) delete files[name]; else files[name] = strToU8(content);
  return zipSync(files);
}

// ---------------------------------------------------------------- P1: a damaged part that is not the document itself
section("P1 optional or metadata part damaged: does the whole open fail?");
for (const [kind, bytes, name, parts] of [
  ["docx", fx.docx(), "x.docx", ["docProps/core.xml", "word/styles.xml", "word/numbering.xml", "word/footnotes.xml", "word/settings.xml"]],
  ["xlsx", fx.xlsx(), "x.xlsx", ["docProps/core.xml", "xl/styles.xml", "xl/sharedStrings.xml", "xl/theme/theme1.xml"]],
  ["pptx", fx.pptx(), "x.pptx", ["docProps/core.xml"]],
] as const) {
  const present = new Set(Object.keys(unzipSync(bytes)));
  for (const part of parts) {
    if (!present.has(part)) { console.log(`${kind} ${part}: (fixture has no such part, skipped)`); continue; }
    await outcome(`${kind} with broken ${part}`, () => open(name, withPart(bytes, part, "<broken><x></broken>")));
  }
}
// A notes slide is optional in a deck
await outcome("pptx with a broken notesSlide", () => open("n.pptx", sl.pptxOf([{ tree: sl.rectShape(2, 0, 0, 914400, 914400, "FF0000"), rels: [["rId2", "notesSlide", "../notesSlides/notesSlide1.xml"]], parts: { "ppt/notesSlides/notesSlide1.xml": "<p:notes><broken" } }])));
// One damaged slide among three
await outcome("pptx with one broken slide of three", async () => {
  const ok = sl.pptxOf([{ tree: sl.rectShape(2, 0, 0, 914400, 914400, "FF0000") }, { tree: sl.rectShape(2, 0, 0, 914400, 914400, "00FF00") }, { tree: sl.rectShape(2, 0, 0, 914400, 914400, "0000FF") }]);
  return open("s.pptx", withPart(ok, "ppt/slides/slide2.xml", "<p:sld><oops"));
});

// ---------------------------------------------------------------- P2: ZIP-level encryption flag
section("P2 ZIP entry with the encryption flag: does a password help?");
{
  const z = fx.docx();
  const v = new DataView(z.buffer, z.byteOffset, z.byteLength);
  // Find the first central-directory header and set bit 0 of its general-purpose flags (offset +8)
  for (let i = z.length - 22; i >= 0; i--) if (v.getUint32(i, true) === 0x06054b50) { const cd = v.getUint32(i + 16, true); v.setUint16(cd + 8, v.getUint16(cd + 8, true) | 1, true); break; }
  await outcome("flagged entry, no password", () => open("e.docx", z));
  await outcome("flagged entry, password 'x'", () => open("e.docx", z, { password: "x" }));
}

// ---------------------------------------------------------------- P3: declared size lies
section("P3 a part whose directory size is far smaller than what it inflates to");
{
  const zeros = new Uint8Array(200 * 1024 * 1024);
  const z = zipSync({ "[Content_Types].xml": strToU8("<Types/>"), "word/document.xml": zeros }, { level: 1 });
  const v = new DataView(z.buffer, z.byteOffset, z.byteLength);
  // Patch the declared uncompressed size in the central directory entry of word/document.xml (and its local header) to 1000 bytes
  for (let i = z.length - 22; i >= 0; i--) if (v.getUint32(i, true) === 0x06054b50) {
    let p = v.getUint32(i + 16, true);
    for (let n = 0; n < v.getUint16(i + 10, true); n++) {
      const nl = v.getUint16(p + 28, true), el = v.getUint16(p + 30, true), cl = v.getUint16(p + 32, true);
      const name = new TextDecoder().decode(z.subarray(p + 46, p + 46 + nl));
      if (name === "word/document.xml") { v.setUint32(p + 24, 1000, true); const lo = v.getUint32(p + 42, true); v.setUint32(lo + 22, 1000, true); }
      p += 46 + nl + el + cl;
    }
    break;
  }
  const pkg = new OpcPackage(z, { ...LIMITS, maxPartBytes: 64 * 1024 * 1024 });
  const rss0 = process.memoryUsage().rss, t0 = performance.now();
  let got = "";
  try { const b = pkg.bytes("word/document.xml"); got = `returned ${b?.length ?? "undefined"} bytes`; } catch (e) { got = `${(e as Error).constructor.name}(${(e as Error).message})`; }
  console.log(`declared 1000, real 200 MiB, maxPartBytes 64 MiB: ${got}; ${Math.round(performance.now() - t0)} ms; RSS +${Math.round((process.memoryUsage().rss - rss0) / 1048576)} MiB`);
}

// ---------------------------------------------------------------- P4: attribute order and namespace prefixes
section("P4 attribute order / prefix on one element");
{
  const a = parseXml('<sldId id="256" r:id="rId2"/>'), b = parseXml('<sldId r:id="rId2" id="256"/>'), c = parseXml('<sldId id="256" rel:id="rId2" xmlns:rel="x"/>');
  console.log(`id first:   id=${attr(a, "id")}  r:id=${attr(a, "r:id")}`);
  console.log(`r:id first: id=${attr(b, "id")}  r:id=${attr(b, "r:id")}   <- the plain id is lost`);
  console.log(`other prefix 'rel:id': id=${attr(c, "id")}  r:id=${attr(c, "r:id")}   <- r:id lookup misses`);
  // The same two decks, with sections: does the section survive the attribute order?
  const base = sl.pptxOf([{ tree: sl.rectShape(2, 0, 0, 914400, 914400, "FF0000") }, { tree: sl.rectShape(2, 0, 0, 914400, 914400, "00FF00") }]);
  const pres = strFromU8(unzipSync(base)["ppt/presentation.xml"]!);
  const sections = '<p:extLst><p:ext uri="{521415D9-36F7-43E2-AB2F-B90AF26B5E84}"><p14:sectionLst xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main"><p14:section name="Intro" id="{A}"><p14:sldIdLst><p14:sldId id="256"/><p14:sldId id="257"/></p14:sldIdLst></p14:section></p14:sectionLst></p:ext></p:extLst>';
  const mk = (swap: boolean): Uint8Array => {
    let x = pres.replace("</p:presentation>", `${sections}</p:presentation>`);
    if (swap) x = x.replace(/<p:sldId id="(\d+)" r:id="(rId\d+)"\/>/g, '<p:sldId r:id="$2" id="$1"/>');
    return withPart(base, "ppt/presentation.xml", x);
  };
  for (const swap of [false, true]) {
    const h = await open("s.pptx", mk(swap));
    console.log(`sldId ${swap ? "r:id first" : "id first  "}: outline = ${JSON.stringify((h as any).outline().map((o: any) => o.title))}, slide 1 section = ${(h as any).slideInfo(0).section}`);
  }
}

// ---------------------------------------------------------------- P5: OLE routing by raw byte search
section("P5 legacy .doc whose text happens to contain 'EncryptedPackage' (stored as UTF-16, as Word does for non-Latin runs)");
{
  const plain = bin.doc("hello");
  const d0 = core.detectKind(plain, "a.doc");
  // Append the UTF-16LE spelling after the compound file's end: the file stays a valid compound file
  const tag = new Uint8Array([...("EncryptedPackage")].flatMap((ch) => [ch.charCodeAt(0), 0]));
  const spiked = new Uint8Array(plain.length + tag.length); spiked.set(plain); spiked.set(tag, plain.length);
  const d1 = core.detectKind(spiked, "a.doc");
  console.log(`plain .doc  -> kind=${d0.kind} format=${d0.format} encrypted=${d0.encrypted}`);
  console.log(`same + text -> kind=${d1.kind} format=${d1.format} encrypted=${d1.encrypted}`);
  await outcome("opening the spiked .doc", () => open("a.doc", spiked));
}

// ---------------------------------------------------------------- P6: fonts substituted, as the user is told at open
section("P6 deck with a font the pack lacks: missingFonts at open and after drawing");
{
  const text = '<p:sp><p:nvSpPr><p:cNvPr id="2" name="t"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="3000000" cy="1000000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:rPr><a:latin typeface="Zapfino Nonexistent"/></a:rPr><a:t>Hello</a:t></a:r></a:p></p:txBody></p:sp>';
  const h: any = await open("f.pptx", sl.pptxOf([{ tree: text }]));
  console.log(`at open:       missingFonts=${JSON.stringify(h.missingFonts)} warnings=${JSON.stringify(h.warnings.map((w: any) => w.code))}`);
  await h.render({ slide: 0, scale: 0.5 });
  console.log(`after a draw:  missingFonts=${JSON.stringify(h.missingFonts)} warnings=${JSON.stringify(h.warnings.map((w: any) => w.code))}`);
}

// ---------------------------------------------------------------- P7: counts that come from the document
section("P7 slide count is not capped (maxPages=" + LIMITS.maxPages + "): a deck whose sldIdLst repeats one slide");
{
  const base = sl.pptxOf([{ tree: sl.rectShape(2, 0, 0, 914400, 914400, "FF0000") }]);
  const pres = strFromU8(unzipSync(base)["ppt/presentation.xml"]!);
  for (const n of [1000, 4000, 16000]) {
    const many = pres.replace(/<p:sldId [^>]*\/>/, Array.from({ length: n }, (_, i) => `<p:sldId id="${256 + i}" r:id="rId2"/>`).join(""));
    const z = withPart(base, "ppt/presentation.xml", many);
    const t0 = performance.now(); const h: any = await open("m.pptx", z);
    console.log(`${n} sldId entries -> slideCount=${h.slideCount}, open ${Math.round(performance.now() - t0)} ms`);
  }
}

// ---------------------------------------------------------------- P8: XML tree cost per node
section("P8 heap per XML node (the node limit is " + LIMITS.maxXmlNodes.toLocaleString() + ")");
{
  const N = 1_000_000;
  const body = "<w:p><w:r><w:t>x</w:t></w:r></w:p>".repeat(N / 3);
  const xml = `<w:document xmlns:w="w"><w:body>${body}</w:body></w:document>`;
  (globalThis as any).gc?.();
  const h0 = process.memoryUsage().heapUsed;
  const tree = parseXml(xml, { maxDepth: 256, maxNodes: 50_000_000 });
  const used = process.memoryUsage().heapUsed - h0;
  console.log(`${N.toLocaleString()} elements: +${Math.round(used / 1048576)} MiB heap => ~${Math.round(used / N)} B/element => ${Math.round((used / N) * LIMITS.maxXmlNodes / 1073741824 * 10) / 10} GiB at the node limit (tree kept alive: ${tree.children.length > 0})`);
}

// ---------------------------------------------------------------- P9: relationship lookups in a sheet with many hyperlinks
section("P9 sheet with many hyperlinks (each its own relationship)");
for (const n of [5000, 20000, 40000]) {
  const files = unzipSync(fx.xlsx());
  const rows = Array.from({ length: n }, (_, i) => `<row r="${i + 1}"><c r="A${i + 1}" t="inlineStr"><is><t>l${i}</t></is></c></row>`).join("");
  const links = Array.from({ length: n }, (_, i) => `<hyperlink ref="A${i + 1}" r:id="h${i}"/>`).join("");
  files["xl/worksheets/sheet1.xml"] = strToU8(`<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData>${rows}</sheetData><hyperlinks>${links}</hyperlinks></worksheet>`);
  files["xl/worksheets/_rels/sheet1.xml.rels"] = strToU8(`<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${Array.from({ length: n }, (_, i) => `<Relationship Id="h${i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="http://example.com/${i}" TargetMode="External"/>`).join("")}</Relationships>`);
  const z = zipSync(files);
  const t0 = performance.now();
  await open("l.xlsx", z);
  console.log(`${n} hyperlinks: open ${Math.round(performance.now() - t0)} ms`);
}

// ---------------------------------------------------------------- P10: sheet-scoped names after a skipped sheet
section("P10 defined name scoped to sheet index 1 when sheet 0 is a chartsheet (skipped)");
{
  const files = unzipSync(fx.xlsx());
  const wbXml = strFromU8(files["xl/workbook.xml"]!);
  const relsXml = strFromU8(files["xl/_rels/workbook.xml.rels"]!);
  console.log("fixture workbook sheets:", [...wbXml.matchAll(/<sheet [^>]*>/g)].map((m) => m[0]).join(" "));
  const first = /<sheet [^>]*name="([^"]+)"[^>]*r:id="([^"]+)"[^>]*\/>/.exec(wbXml);
  if (first) {
    // A chartsheet entry in front of the real sheets, a name scoped to index 1 (the first real sheet) and a global name of the same text
    const chart = `<sheet name="ChartTab" sheetId="99" r:id="rIdChart"/>`;
    const wb2 = wbXml.replace(/<sheets>/, `<sheets>${chart}`).replace(/<\/sheets>/, `</sheets><definedNames><definedName name="Total" localSheetId="1">${first[1]}!$A$1</definedName></definedNames>`);
    files["xl/workbook.xml"] = strToU8(wb2);
    files["xl/_rels/workbook.xml.rels"] = strToU8(relsXml.replace("</Relationships>", '<Relationship Id="rIdChart" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartsheet" Target="chartsheets/sheet1.xml"/></Relationships>'));
    files["xl/chartsheets/sheet1.xml"] = strToU8('<chartsheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"/>');
    const wbm = readXlsx(new OpcPackage(zipSync(files), LIMITS));
    console.log(`sheets kept: ${wbm.sheets.map((s: any) => s.meta.name).join(", ")}; names keys: ${JSON.stringify([...wbm.names.keys()])}  (expected a key scoped to '${first[1]}')`);
  }
}
console.log("\ndone");
