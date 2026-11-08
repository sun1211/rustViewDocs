// Output oracle for performance work: opens every end-to-end fixture with the engine and prints a SHA-256 digest of what the
// user would see (page sizes, text-run geometry, link regions, rendered pixels, sheet windows). An optimisation must leave
// every digest unchanged:  pnpm bench:digest before.json  ...change...  pnpm bench:digest after.json  (then diff). Without a file
// argument the JSON goes to standard output.
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { limitsFor } from "@viewdocs/core/formats";
import { createTsEngine } from "@viewdocs/engine-ts";
import { readFontPack } from "@viewdocs/node";
import { writeFixtures } from "./lib/fixtures.mjs";

const work = mkdtempSync(join(tmpdir(), "viewdocs-digest-"));
const files = writeFixtures(work);
const engine = createTsEngine();
await engine.registerFonts(readFontPack(join(dirname(fileURLToPath(import.meta.url)), "..", "dist", "fonts")));

/** SHA-256 of bytes or JSON, shortened to 16 hex characters (enough to see any difference). */
const sha = (data) => createHash("sha256").update(typeof data === "string" ? data : Buffer.from(data.buffer, data.byteOffset, data.byteLength)).digest("hex").slice(0, 16);
/** Floats are printed in full so a one-ulp change shows. */
const json = (value) => JSON.stringify(value, (_k, v) => (typeof v === "number" ? Number(v.toPrecision(17)) : v));

const out = {};
for (const [key, path] of Object.entries(files)) {
  // The hostile and refused fixtures only prove the error path; skip anything the engine does not open
  let doc;
  try {
    doc = await engine.open({ name: path.split("/").pop(), bytes: new Uint8Array(readFileSync(path)), limits: limitsFor("desktop") });
  } catch { continue; }
  const entry = { kind: doc.kind };
  if (doc.kind === "sheet") {
    // The first window of every sheet, its geometry and styles
    entry.sheets = doc.sheets.length;
    entry.styles = sha(json(doc.styles()));
    entry.windows = doc.sheets.map((_s, i) => sha(json({ g: doc.geometry(i), w: doc.window(i, { firstRow: 0, firstCol: 0, lastRow: 80, lastCol: 30 }) })));
  } else {
    // Word, PDF, vector and design documents are made of pages; slides share one size
    const paged = doc.kind === "word" || doc.kind === "pdf" || doc.kind === "vector" || doc.kind === "design";
    const count = paged ? doc.pageCount : doc.slideCount;
    entry.pages = count;
    entry.sizes = sha(json(Array.from({ length: Math.min(count, 200) }, (_v, i) => (paged ? doc.pageSize(i) : doc.slideSize))));
    // Text runs and links of up to 30 pages, pixels of up to 12 pages at two scales (a retina one and a small one)
    const some = Math.min(count, 30);
    entry.runs = sha(json(Array.from({ length: some }, (_v, i) => doc.textRuns(i))));
    entry.links = sha(json(Array.from({ length: some }, (_v, i) => doc.links(i))));
    entry.pixels = [];
    for (let i = 0; i < Math.min(count, 12); i++) {
      const hi = await doc.render(paged ? { page: i, scale: 2.5 } : { slide: i, scale: 1.5 });
      const lo = await doc.render(paged ? { page: i, scale: 0.4 } : { slide: i, scale: 0.2 });
      entry.pixels.push(`${hi.width}x${hi.height}:${sha(hi.rgba)}:${sha(lo.rgba)}`);
    }
    entry.text = paged ? sha(doc.text()) : "";
  }
  out[key] = entry;
}
// A file argument keeps the output apart from whatever the package manager prints around the script
const text = `${JSON.stringify(out, undefined, 1)}\n`;
if (process.argv[2]) writeFileSync(process.argv[2], text); else process.stdout.write(text);
