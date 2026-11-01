import { buildOutlineTree, findInText, outOfRange, type DocumentInfo, type FindHit, type TextMeasurer, type WordHandle } from "@viewdocs/core";
import { HeuristicMeasurer } from "../measure.js";
import { layoutDocument, type LayoutResult } from "./layout.js";
import type { Block, WordModel } from "./model.js";

function plain(blocks: Block[], out: string[]): void {
  // Plain text: paragraphs become lines, tables are flattened cell by cell
  for (const b of blocks) {
    if (b.t === "p") out.push(b.inlines.map((i) => (i.t === "text" ? i.text : i.t === "tab" ? "\t" : i.t === "br" ? "\n" : i.t === "fnref" ? `[${i.num}]` : "")).join(""));
    else for (const r of b.rows) for (const c of r.cells) plain(c.blocks, out);
  }
}

export function wordHandle(model: WordModel, opts: { measurer?: TextMeasurer; maxPages: number }): WordHandle {
  const measurer = opts.measurer ?? new HeuristicMeasurer();
  let layout: LayoutResult | undefined;
  // Layout is lazy: opening is cheap, the first page access pays for whole-document pagination.
  // Layout is lazy: opening is cheap and the first page access pays for whole-document pagination
  const get = () => (layout ??= layoutDocument(model, measurer, opts.maxPages));
  const page = (i: number) => {
    const l = get();
    // Validate the page index against the finished layout
    const p = l.pages[i];
    if (!Number.isInteger(i) || !p) throw outOfRange("Page", i);
    return p;
  };
  const warnings = [...model.warnings];

  return {
    kind: "word",
    // pageCount triggers layout because it is only known after pagination
    get pageCount() { return get().pages.length; },
    pageSize: (i) => { const s = page(i).scene; return { w: s.width, h: s.height }; },
    renderScene: (i) => page(i).scene,
    links: (i) => page(i).links,
    textRuns: (i) => page(i).runs,
    outline: () => buildOutlineTree(get().headings.map((h) => ({ title: h.title, level: h.level, index: h.page }))),
    find(query): FindHit[] {
      const hits: FindHit[] = [];
      const l = get();
      l.pages.forEach((pg, index) => {
        // Search line by line: each run is the text of one laid-out line
        for (const run of pg.runs) {
          for (const at of findInText(run.text, query)) {
            // A match rectangle is placed proportionally inside its line (character offset / line length)
            const frac = (n: number) => (run.text.length ? n / run.text.length : 0);
            hits.push({ index, text: run.text.slice(at, at + query.length), rect: { x: run.rect.x + run.rect.w * frac(at), y: run.rect.y, w: run.rect.w * frac(query.trim().length), h: run.rect.h } });
          }
        }
      });
      return hits;
    },
    plainText() { const out: string[] = []; plain(model.blocks, out); return out.join("\n"); },
    info(): DocumentInfo {
      const w = [...warnings];
      // Tell the user when the page cap cut the document short
      if (layout?.truncated) w.push(`Only the first ${opts.maxPages} pages are shown.`);
      return { kind: "word", title: model.title, author: model.author, warnings: w, missingFonts: [] };
    },
    dispose() { layout = undefined; },
  };
}
