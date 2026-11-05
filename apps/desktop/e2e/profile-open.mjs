// CPU-profile target: lays out and rasterises a long Word document once (use with --cpu-prof, see docs/issue/desktop-performance.md).
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { limitsFor } from "@viewdocs/core/formats";
import { createTsEngine } from "@viewdocs/engine-ts";
import { readFontPack } from "@viewdocs/node";
import { docx } from "../../../packages/engine-ts/test/fixtures/ooxml.js";

const engine = createTsEngine();
await engine.registerFonts(readFontPack(join(dirname(fileURLToPath(import.meta.url)), "..", "dist", "fonts")));
const bytes = docx({ paragraphs: Number(process.argv[2] ?? 3000) });
const t0 = performance.now();
const doc = await engine.open({ name: "p.docx", bytes, limits: limitsFor("desktop") });
const pages = doc.pageCount;
const t1 = performance.now();
for (let i = 0; i < 12; i++) await doc.render({ page: i % pages, scale: 3 });
process.stdout.write(`pages ${pages}, open+layout ${(t1 - t0).toFixed(0)} ms, 12 renders ${(performance.now() - t1).toFixed(0)} ms\n`);
