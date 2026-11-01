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
  const info = h.info();
  if (h.kind === "word") return { pages: h.pageCount, ...info };
  if (h.kind === "slides") return { slides: h.slideCount, size: h.slideSize, ...info };
  return { sheets: h.sheets.map((s) => s.name), ...info };
}

export async function runCli(argv: string[], out: (s: string) => void = console.log): Promise<number> {
  const [cmd, file, a, b] = argv;
  if (!cmd || !file || !["info", "text", "svg", "sheet"].includes(cmd)) { out(USAGE); return 2; }
  const svc = new DocumentService({ files: new NodeFileSource(), engine: createEngine(), clock: { now: () => Date.now() } });
  try {
    const doc = await svc.open(file);
    const h = doc.handle;
    if (cmd === "info") out(JSON.stringify(await describe(h), null, 2));
    else if (cmd === "text") out(String(await h.plainText()));
    else if (cmd === "svg") {
      if (h.kind === "sheet") { out("svg applies to documents and presentations; use `sheet` for spreadsheets."); return 2; }
      const svg = sceneToSvg(await h.renderScene(Number(a ?? 0)));
      if (b) await writeFile(b, svg); else out(svg);
    } else {
      if (h.kind !== "sheet") { out("`sheet` applies to spreadsheets only."); return 2; }
      const data = h.sheet(Number(a ?? 0));
      const limit = Number(b ?? 50);
      const cells = data.window(0, Math.max(0, limit - 1), 0, Math.max(0, data.used.cols - 1));
      const rows = new Map<number, string[]>();
      for (const c of cells) { const r = rows.get(c.r) ?? []; r[c.c] = c.text; rows.set(c.r, r); }
      for (const r of [...rows.keys()].sort((x, y) => x - y)) out(Array.from(rows.get(r)!, (v) => v ?? "").join("\t"));
    }
    svc.closeAll();
    return 0;
  } catch (e) {
    out(describeError(e));
    return 1;
  }
}
