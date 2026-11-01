// Word pagination rules and field results (F-WORD-06, F-WORD-13, F-WORD-16).
import { describe, expect, it } from "vitest";
import type { WordHandle } from "@viewdocs/core";
import { docx, docxBody } from "./fixtures/ooxml.js";
import { openBytes } from "./helpers.js";

const p = (t: string): string => `<w:p><w:r><w:t xml:space="preserve">${t}</w:t></w:r></w:p>`;

describe("word pagination and fields", () => {
  it("[F-WORD-06] never leaves a single line of a paragraph alone at a page end or start", async () => {
    const long = `LONG ${"lorem ipsum dolor sit amet consectetur ".repeat(9)}`;
    // Shift the long paragraph across the page boundary one filler line at a time
    // Slide the long paragraph across the page break by adding fillers one at a time
    for (let n = 30; n <= 44; n++) {
      const h = (await openBytes("w.docx", docxBody(Array.from({ length: n }, (_, i) => p(`filler ${i}`)).join("") + p(long)))) as WordHandle;
      const firstLine = (pg: number): number => h.textRuns(pg).filter((r) => r.text.startsWith("LONG")).length;
      const linesOn = (pg: number): number => {
        const runs = h.textRuns(pg).map((r) => r.text);
        const start = runs.findIndex((t) => t.startsWith("LONG"));
        // On the page where the paragraph starts, count from its first line; on the next page, count lines until the end
        return start >= 0 ? runs.length - start : runs.filter((t) => /lorem|ipsum|amet/.test(t) && !t.startsWith("filler")).length;
      };
      for (let pg = 0; pg < h.pageCount; pg++) { const c = linesOn(pg); if (c) expect(c).toBeGreaterThanOrEqual(firstLine(pg) || pg ? 2 : 1); }
    }
  });

  it("[F-WORD-13] decodes and draws inline pictures", async () => {
    const h = (await openBytes("a.docx", docx({ paragraphs: 2 }))) as WordHandle;
    const b = await h.render({ page: 0, scale: 1 });
    // The fixture PNG is a bluish 1×1 image stretched to 100×50 pt
    let blue = 0;
    for (let i = 0; i < b.rgba.length; i += 4) if (b.rgba[i + 2]! > 200 && b.rgba[i]! < 160 && b.rgba[i + 1]! < 160) blue++;
    expect(blue).toBeGreaterThan(3000);
  });

  it("[F-WORD-16] shows cached field results such as a table of contents", async () => {
    const toc = '<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> TOC \\o "1-3" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>Introduction</w:t></w:r><w:r><w:tab/></w:r><w:r><w:t>1</w:t></w:r></w:p><w:p><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>';
    const h = (await openBytes("t.docx", docxBody(toc))) as WordHandle;
    expect(h.textRuns(0)[0]?.text).toMatch(/^Introduction\t1$/);
  });
});
