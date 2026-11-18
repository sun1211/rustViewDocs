// Probe A: does `withDeadline` (core) interrupt a CPU-bound engine open that runs on the same thread? Probe B: is an encrypted .pptx openable?
import { performance } from "node:perf_hooks";

// The repo root: run the probe from there
const REPO = process.cwd();
const { createTsEngine } = await import(`${REPO}/packages/engine-ts/dist/index.js`);
const core = await import(`${REPO}/packages/core/dist/index.js`);
const { withDeadline } = await import(`${REPO}/packages/core/dist/services/deadline.js`);
const { zipSync, unzipSync, strToU8 } = await import(`${REPO}/node_modules/fflate/esm/index.mjs`);
const fx = await import(`${REPO}/packages/engine-ts/test/fixtures/ooxml.ts`);
const bin = await import(`${REPO}/packages/engine-ts/test/fixtures/binary.ts`);
const LIMITS = core.limitsFor("desktop");

// ---- A: an xlsx whose open takes seconds (20,000 hyperlinks, see the quadratic lookup), under a 1 s deadline on the same thread
{
  const n = 20_000;
  const files = unzipSync(fx.xlsx());
  files["xl/worksheets/sheet1.xml"] = strToU8(`<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData>${Array.from({ length: n }, (_, i) => `<row r="${i + 1}"><c r="A${i + 1}" t="inlineStr"><is><t>l</t></is></c></row>`).join("")}</sheetData><hyperlinks>${Array.from({ length: n }, (_, i) => `<hyperlink ref="A${i + 1}" r:id="h${i}"/>`).join("")}</hyperlinks></worksheet>`);
  files["xl/worksheets/_rels/sheet1.xml.rels"] = strToU8(`<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${Array.from({ length: n }, (_, i) => `<Relationship Id="h${i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="http://e.com/${i}" TargetMode="External"/>`).join("")}</Relationships>`);
  const bytes = zipSync(files);
  const engine = createTsEngine();
  const t0 = performance.now();
  try {
    // Same call shape as DocumentService.openWithPasswordLoop: engine.open under a deadline
    await withDeadline((s: AbortSignal) => engine.open({ name: "x.xlsx", bytes, limits: LIMITS }, s), 1000, "open", undefined);
    console.log(`A: deadline 1000 ms, open took ${Math.round(performance.now() - t0)} ms and RESOLVED (no TimeoutError: the timer could not run while the open was computing)`);
  } catch (e) { console.log(`A: ${(e as Error).constructor.name} after ${Math.round(performance.now() - t0)} ms`); }
}

// ---- B: encrypted pptx
{
  const enc = bin.encryptAgile(fx.pptx(), "pw");
  const engine = createTsEngine();
  console.log("B: detect(enc, x.pptx):", JSON.stringify(await engine.detect(enc, "x.pptx")));
  for (const pw of [undefined, "wrong", "pw"]) {
    try { const h: any = await engine.open({ name: "x.pptx", bytes: enc, limits: LIMITS, ...(pw ? { password: pw } : {}) }); console.log(`B: password ${JSON.stringify(pw)} -> ${h.kind}, ${h.slideCount} slide(s), encrypted=${h.info.encrypted}`); }
    catch (e) { console.log(`B: password ${JSON.stringify(pw)} -> ${(e as Error).constructor.name}`); }
  }
  console.log("B: capabilities.slides.password =", engine.capabilities.slides.password);
}
