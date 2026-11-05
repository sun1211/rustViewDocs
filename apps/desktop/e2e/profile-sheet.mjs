// CPU-profile target: opens a 200,000-row sheet and reads the first window (use with --cpu-prof).
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { limitsFor } from "@viewdocs/core/formats";
import { createTsEngine } from "@viewdocs/engine-ts";
import { readFontPack } from "@viewdocs/node";
import { readFileSync } from "node:fs";

const engine = createTsEngine();
await engine.registerFonts(readFontPack(join(dirname(fileURLToPath(import.meta.url)), "..", "dist", "fonts")));
const bytes = new Uint8Array(readFileSync(process.argv[2]));
const t0 = performance.now();
const doc = await engine.open({ name: "tall.xlsx", bytes, limits: limitsFor("desktop") });
const t1 = performance.now();
const win = doc.window(0, { firstRow: 0, firstCol: 0, lastRow: 60, lastCol: 10 });
const g = doc.geometry(0);
process.stdout.write(`open ${(t1 - t0).toFixed(0)} ms, first window ${(performance.now() - t1).toFixed(0)} ms (${win.length} cells, ${g.rowCount ?? ""} rows)\n`);
