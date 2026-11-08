#!/usr/bin/env node
// viewdocs-dev: developer harness (ADR 0017). Composes core + engine-ts + node adapters like an app root would.
//   info <file> | text <file> | png <file> <index> <out.png> [scale] | sheet <file> [sheet] [rows] | find <file> <query>
import { writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname } from "node:path";
import { DocumentService, SheetService, describeError, limitsFor } from "@viewdocs/core";
import { ScriptedViewInteraction } from "@viewdocs/core/testing";
import { createTsEngine } from "@viewdocs/engine-ts";
import { NodeFileSource, readFontPack } from "@viewdocs/node";
import { encodePng } from "./png.mjs";

/** Opens a document with the bundled fonts registered. */
export async function openDoc(path, password) {
  const engine = createTsEngine();
  // The font pack is located through its package.json (data-only package)
  const packDir = dirname(createRequire(import.meta.url).resolve("@viewdocs/fonts/package.json"));
  await engine.registerFonts(readFontPack(packDir));
  const files = new NodeFileSource();
  const svc = new DocumentService({ files, engine, interaction: new ScriptedViewInteraction({ passwords: password ? [password] : [] }), clock: { now: () => Date.now() }, limits: limitsFor("desktop") });
  const doc = await svc.open(await files.describe(path));
  // The harness does not watch files: closing stops the watcher so the process can exit
  return { doc, close: () => svc.closeAll() };
}

/** Runs one command; returns the exit code. */
export async function run(argv, out = (s) => process.stdout.write(`${s}\n`)) {
  // Arguments: command, file, then up to three command-specific values
  const [cmd, file, a, b, c] = argv;
  if (!cmd || !file) { out("usage: viewdocs-dev info|text|png|sheet|find <file> …"); return 2; }
  try {
    // Open through the real core pipeline (detection, limits, password from the environment)
    const { doc, close } = await openDoc(file, process.env.VIEWDOCS_PASSWORD);
    const h = doc.handle;
    switch (cmd) {
      case "info": {
        // Word, PDF and vector documents count pages, slides count slides, sheets list their tab names
        const counts = h.kind === "word" || h.kind === "pdf" || h.kind === "vector" || h.kind === "design" ? { pages: h.pageCount } : h.kind === "slides" ? { slides: h.slideCount } : { sheets: h.sheets.map((s) => s.name) };
        out(JSON.stringify({ ...h.info, ...counts, warnings: h.warnings, missingFonts: h.missingFonts }, null, 2));
        break;
      }
      case "text":
        // text: the whole document, slide by slide, or each sheet's used range as TSV
        // Word, PDF and vector: full text; slides: text runs; sheets: TSV of each sheet's used area
        if (h.kind === "word" || h.kind === "pdf" || h.kind === "vector" || h.kind === "design") out(h.text());
        else if (h.kind === "slides") for (let i = 0; i < h.slideCount; i++) out(h.textRuns(i).map((r) => r.text).join("\n"));
        else for (let s = 0; s < h.sheets.length; s++) { const g = h.geometry(s); out(new SheetService(limitsFor("desktop")).copyRange("cli", h, s, { firstRow: 0, firstCol: 0, lastRow: Math.max(0, g.usedRows - 1), lastCol: Math.max(0, g.usedCols - 1) })); }
        break;
      case "png": {
        // png: one page or slide at the given scale
        if (h.kind === "sheet") { out("png renders pages and slides"); return 2; }
        const index = Number(a ?? 0), scale = Number(c ?? 1.5);
        const bmp = h.kind === "slides" ? await h.render({ slide: index, scale }) : await h.render({ page: index, scale });
        writeFileSync(b ?? "out.png", encodePng(bmp));
        break;
      }
      case "sheet": {
        // sheet: the first rows of one sheet as TSV; find: hits as JSON
        if (h.kind !== "sheet") { out("sheet applies to spreadsheets"); return 2; }
        const s = Number(a ?? 0), rows = Number(b ?? 50), g = h.geometry(s);
        out(new SheetService(limitsFor("desktop")).copyRange("cli", h, s, { firstRow: 0, firstCol: 0, lastRow: Math.min(rows, Math.max(1, g.usedRows)) - 1, lastCol: Math.max(0, g.usedCols - 1) }));
        break;
      }
      case "find": out(JSON.stringify(await h.find(a ?? "", {}), null, 1)); break;
      default: out(`unknown command ${cmd}`); return 2;
    }
    close();
    return 0;
  } catch (e) {
    // Failures print the typed error key, never a stack or a path
    // Plain message keys only (no stack, no paths)
    out(JSON.stringify(describeError(e)));
    return 1;
  }
}

// Run when executed directly
if (import.meta.url === `file://${process.argv[1]}`) process.exitCode = await run(process.argv.slice(2));
