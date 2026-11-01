// viewdocs info|text|svg|sheet <file> — a read-only command line viewer.

import { writeFile } from "node:fs/promises";
import { DocumentService, describeError, sceneToSvg, type DocumentHandle } from "@viewdocs/core";
import { createEngine } from "@viewdocs/engine-ts";
import { NodeFileSource } from "./file-source.js";

const USAGE = `usage:
  viewdocs info <file>                    kind, counts, warnings
  viewdocs text <file>                    all text
  viewdocs svg <file> <index> [out.svg]   render page/slide (0-based) as SVG
  viewdocs sheet <file> [sheet] [rows]    print a sheet as TSV`;

async function describe(h: DocumentHandle): Promise<Record<string, unknown>> {
  // Common info (title, warnings) plus counts that depend on the kind
  const info = h.info();
  if (h.kind === "word") return { pages: h.pageCount, ...info };
  if (h.kind === "slides") return { slides: h.slideCount, size: h.slideSize, ...info };
  return { sheets: h.sheets.map((s) => s.name), ...info };
}

export async function runCli(argv: string[], out: (s: string) => void = console.log): Promise<number> {
  // Positional arguments: command, file, then command-specific values
  const [cmd, file, a, b] = argv;
  // Unknown command or missing file: print usage
  if (!cmd || !file || !["info", "text", "svg", "sheet"].includes(cmd)) { out(USAGE); return 2; }
  // The CLI uses the same open pipeline as the apps (size check, detection, typed errors)
  const svc = new DocumentService({ files: new NodeFileSource(), engine: createEngine(), clock: { now: () => Date.now() } });
  try {
    // Open once; every command below reads from the handle
    const doc = await svc.open(file);
    const h = doc.handle;
    // info: JSON summary
    if (cmd === "info") out(JSON.stringify(await describe(h), null, 2));
    else if (cmd === "text") out(String(await h.plainText()));
    // svg: render one page or slide to SVG text
    else if (cmd === "svg") {
      if (h.kind === "sheet") { out("svg applies to documents and presentations; use `sheet` for spreadsheets."); return 2; }
      const svg = sceneToSvg(await h.renderScene(Number(a ?? 0)));
      if (b) await writeFile(b, svg); else out(svg);
    } else {
      if (h.kind !== "sheet") { out("`sheet` applies to spreadsheets only."); return 2; }
      const data = h.sheet(Number(a ?? 0));
      // sheet: print at most `limit` rows as TSV
      const limit = Number(b ?? 50);
      const cells = data.window(0, Math.max(0, limit - 1), 0, Math.max(0, data.used.cols - 1));
      const rows = new Map<number, string[]>();
      // Group cells by row, then print rows in order with empty strings for gaps
      for (const c of cells) { const r = rows.get(c.r) ?? []; r[c.c] = c.text; rows.set(c.r, r); }
      for (const r of [...rows.keys()].sort((x, y) => x - y)) out(Array.from(rows.get(r)!, (v) => v ?? "").join("\t"));
    }
    // Release engine memory before exiting
    svc.closeAll();
    return 0;
  } catch (e) {
    // Errors print a plain-English message only (no stack, no paths)
    out(describeError(e));
    return 1;
  }
}
