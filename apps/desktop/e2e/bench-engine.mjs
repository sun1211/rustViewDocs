// Engine-side benchmark: times every phase of "open a document and show its first page" in plain Node, the way the engine
// utility process does it (fonts, core services, read, detect, parse, layout, rasterise, text layer, serialise).
// Run through vite-node because the fixtures are TypeScript:  npx vite-node apps/desktop/e2e/bench-engine.mjs [runs]
// It prints one line per phase and the median over `runs` (default 5), so a change can be judged by numbers.
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { performance } from "node:perf_hooks";
import { serialize } from "node:v8";
import { limitsFor } from "@viewdocs/core/formats";
import { createViewer } from "@viewdocs/core/services";
import { createTsEngine } from "@viewdocs/engine-ts";
import { NodeFileSource, NodeKeyValueStore, readFontPack } from "@viewdocs/node";
import { docx, pptx, xlsx } from "../../../packages/engine-ts/test/fixtures/ooxml.js";

const RUNS = Number(process.argv[2] ?? 5);
const repo = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
const fontsDir = join(repo, "apps/desktop/dist/fonts");
const work = mkdtempSync(join(tmpdir(), "viewdocs-bench-"));
mkdirSync(join(work, "data"));

/** Fixture files: a one-page letter, a 12-page report, a 177-page book, a deck and two sheets. */
const fixtures = {
  "docx 1 page": docx({ paragraphs: 20 }),
  "docx 12 pages": docx({ paragraphs: 400 }),
  "docx 177 pages": docx({ paragraphs: 3000 }),
  "pptx 3 slides": pptx(),
  "xlsx small": xlsx(),
};
for (const [name, bytes] of Object.entries(fixtures)) writeFileSync(join(work, `${name.replace(/ /g, "_")}.${name.split(" ")[0]}`), bytes);

/** Median of a list of numbers. */
const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];
/** Runs `fn` and returns [result, milliseconds]. */
async function timed(fn) {
  const t = performance.now();
  const r = await fn();
  return [r, performance.now() - t];
}

/** One full cold boot of the host: returns the viewer and the boot timings. */
async function boot() {
  // 1. The font pack from disk, timed on its own (hashing 7 MB of fonts is part of every launch)
  const files = new NodeFileSource();
  const [pack, tPack] = await timed(() => readFontPack(fontsDir));
  // 2. The core services with the real engine; registering the fonts is part of creating the viewer
  const [viewer, tViewer] = await timed(() => createViewer({
    engine: createTsEngine(), files, store: new NodeKeyValueStore(join(work, "data", "settings.json")), clock: { now: () => Date.now() },
    clipboard: { writeText: async () => undefined }, launcher: { open: async () => undefined }, limits: limitsFor("desktop"),
    platform: { fullscreen: true, print: "none", presenter: "none", systemFonts: "none" }, fontPack: pack,
  }));
  return { files, viewer, tPack, tViewer };
}

/** Opens one fixture on a booted host and returns the time of each phase. */
async function openOne(host, path, kind) {
  const { files, viewer } = host;
  const out = {};
  const file = await files.describe(path);
  // 1. open = read + detect + parse (+ snapshot, which counts pages and so lays out a Word document)
  [, out.open] = await timed(() => viewer.openFiles([file]));
  const snap = await viewer.snapshot();
  const doc = snap.documents[snap.documents.length - 1];
  if (kind === "sheet") {
    [, out.geometry] = await timed(() => viewer.sheetGeometry(doc.id, 0));
    const [cells, t] = await timed(() => viewer.sheetWindow(doc.id, 0, { firstRow: 0, firstCol: 0, lastRow: 60, lastCol: 20 }));
    out.window = t;
    out.bytes = serialize(cells).length;
  } else {
    [, out.sizes] = await timed(() => viewer.pageSizes(doc.id));
    // 2. the first page at a retina device pixel ratio, and what the wire carries for it
    const [bmp, t] = await timed(() => viewer.renderPage(doc.id, 0, 1.5 * 2));
    out.render = t;
    out.bytes = bmp.rgba.byteLength;
    [, out.content] = await timed(() => viewer.pageContent(doc.id, 0));
    [, out.thumb] = await timed(() => viewer.thumbnail(doc.id, 0));
    // 3. the next page, to show the steady-state cost of one more page
    [, out.render2] = await timed(() => viewer.renderPage(doc.id, Math.min(1, doc.count - 1), 1.5 * 2));
  }
  await viewer.close(doc.id);
  return out;
}

const kinds = { docx: "word", pptx: "slides", xlsx: "sheet" };
const samples = {};
for (let run = 0; run < RUNS; run++) {
  // A fresh host per run: the first document of a host is the cold path users feel at launch
  const host = await boot();
  (samples["boot: read font pack"] ??= []).push(host.tPack);
  (samples["boot: createViewer (register fonts)"] ??= []).push(host.tViewer);
  for (const name of Object.keys(fixtures)) {
    const r = await openOne(host, join(work, `${name.replace(/ /g, "_")}.${name.split(" ")[0]}`), kinds[name.split(" ")[0]]);
    for (const [phase, ms] of Object.entries(r)) (samples[`${name}: ${phase}`] ??= []).push(ms);
  }
}
for (const [k, v] of Object.entries(samples)) console.log(`${k.padEnd(48)} ${k.endsWith("bytes") ? `${(median(v) / 1024).toFixed(0)} KiB` : `${median(v).toFixed(1)} ms`}`);
