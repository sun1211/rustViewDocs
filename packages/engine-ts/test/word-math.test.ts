// Word equations (OMML): reading m:oMath, box layout (WordCraft layout::math, no-math-font path) and drawing in pages.
import { describe, expect, it } from "vitest";
import type { WordHandle } from "@viewdocs/core";
import type { SceneItem } from "../src/scene/scene.js";
import { layoutEquation, mathText, readArg } from "../src/word/math.js";
import { DEFAULT_RUN, type Measurer } from "../src/word/model.js";
import { parseXml } from "../src/package/xml.js";
import { openBytes, pixel } from "./helpers.js";
import { docxBody } from "./fixtures/ooxml.js";

const M_NS = 'xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"';
/** An m:oMath element parsed from its inner OMML. */
const omath = (inner: string) => parseXml(`<m:oMath ${M_NS}>${inner}</m:oMath>`);
/** A math run. */
const r = (t: string, sty = ""): string => `<m:r>${sty ? `<m:rPr><m:sty m:val="${sty}"/></m:rPr>` : ""}<m:t>${t}</m:t></m:r>`;
/** A fixed-advance measurer: every character is half an em wide. */
const M: Measurer = { measure: (t, f) => [...t].length * f.size * 0.5, edges: (t, f) => Array.from({ length: t.length + 1 }, (_, i) => i * f.size * 0.5), vertical: (f) => ({ ascent: f.size * 0.8, descent: f.size * 0.2, lineGap: 0 }) };
/** Text items of a layout with their text, baseline and size. */
const texts = (items: readonly SceneItem[]): { text: string; x: number; y: number; size: number; italic: boolean }[] =>
  items.flatMap((it) => (it.type === "text" ? [{ text: it.text, x: it.x, y: it.y, size: it.font.size, italic: it.font.italic }] : []));
const style = { ...DEFAULT_RUN, size: 20 };

describe("Word equations", () => {
  it("[F-WORD-26] reads OMML structures into nodes", () => {
    const arg = readArg(omath(`<m:f><m:num>${r("a")}</m:num><m:den>${r("b")}</m:den></m:f><m:nary><m:naryPr><m:chr m:val="∑"/><m:limLoc m:val="undOvr"/></m:naryPr><m:sub>${r("i=1")}</m:sub><m:sup>${r("n")}</m:sup><m:e>${r("x")}</m:e></m:nary><m:d><m:dPr><m:begChr m:val="["/><m:endChr m:val=""/></m:dPr><m:e>${r("y")}</m:e></m:d>`));
    expect(arg.map((n) => n.k)).toEqual(["frac", "nary", "delim"]);
    expect(arg[1]).toMatchObject({ k: "nary", chr: "∑", limLoc: "undOvr" });
    // An empty end character means no closing delimiter
    expect(arg[2]).toMatchObject({ k: "delim", beg: "[", end: "" });
    expect(mathText(arg)).toBe("a/b∑i=1nx[y");
    // Deep nesting stops at the depth limit instead of recursing without end
    const deep = `${"<m:rad><m:e>".repeat(200)}${r("z")}${"</m:e></m:rad>".repeat(200)}`;
    expect(() => readArg(parseXml(`<m:oMath ${M_NS}>${deep}</m:oMath>`, { maxDepth: 1000, maxNodes: 100_000 }))).not.toThrow();
  });

  it("[F-WORD-26] lays out fractions, scripts and italics", () => {
    // Display fraction: numerator above the axis, denominator below, a rule between, both at full size
    const frac = layoutEquation(readArg(omath(`<m:f><m:num>${r("1")}</m:num><m:den>${r("2")}</m:den></m:f>`)), M, style, true);
    const [num, den] = texts(frac.items);
    expect(num!.y).toBeLessThan(-5);
    expect(den!.y).toBeGreaterThan(5);
    expect(num!.size).toBe(20);
    expect(frac.items.some((it) => it.type === "rect" && it.w > 0 && it.h > 0)).toBe(true);
    // Inline fractions shrink one level
    expect(texts(layoutEquation(readArg(omath(`<m:f><m:num>${r("1")}</m:num><m:den>${r("2")}</m:den></m:f>`)), M, style, false).items)[0]!.size).toBe(14);
    // x²: the base italic at full size, the exponent upright, smaller and raised after the base
    const sup = texts(layoutEquation(readArg(omath(`<m:sSup><m:e>${r("x")}</m:e><m:sup>${r("2")}</m:sup></m:sSup>`)), M, style, false).items);
    expect(sup[0]).toMatchObject({ text: "x", italic: true, size: 20 });
    expect(sup[1]).toMatchObject({ text: "2", italic: false, size: 14 });
    expect(sup[1]!.y).toBeLessThan(0);
    expect(sup[1]!.x).toBeGreaterThanOrEqual(10);
    // Function names are upright; a + b gets operator spacing and a unary minus none
    const fn = texts(layoutEquation(readArg(omath(`<m:func><m:fName>${r("sin")}</m:fName><m:e>${r("x")}</m:e></m:func>`)), M, style, false).items);
    expect(fn[0]).toMatchObject({ text: "sin", italic: false });
    const sum = texts(layoutEquation(readArg(omath(r("a+b"))), M, style, false).items);
    expect(sum[1]!.x - 10).toBeCloseTo((4 / 18) * 20, 5);
    const neg = texts(layoutEquation(readArg(omath(r("-a"))), M, style, false).items);
    expect(neg[0]!.text).toBe("−");
    expect(neg[1]!.x).toBeCloseTo(10, 5);
  });

  it("[F-WORD-26] stretches delimiters and draws radicals, matrices and limits", () => {
    // Parentheses around a fraction are drawn as paths taller than the text
    const big = layoutEquation(readArg(omath(`<m:d><m:e><m:f><m:num>${r("a")}</m:num><m:den>${r("b")}</m:den></m:f></m:e></m:d>`)), M, style, true);
    expect(big.items.filter((it) => it.type === "path" && it.stroke).length).toBe(2);
    expect(big.a + big.d).toBeGreaterThan(30);
    // A plain (a) keeps text parentheses
    expect(texts(layoutEquation(readArg(omath(`<m:d><m:e>${r("a")}</m:e></m:d>`)), M, style, false).items).map((t) => t.text)).toEqual(["(", "a", ")"]);
    // √x: a stroked sign over the body
    const rad = layoutEquation(readArg(omath(`<m:rad><m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/><m:e>${r("x")}</m:e></m:rad>`)), M, style, false);
    expect(rad.items[0]).toMatchObject({ type: "path", stroke: "#000000" });
    // A 2 × 2 matrix: four cells in two rows and two columns, centred on the axis
    const mat = layoutEquation(readArg(omath(`<m:m><m:mr><m:e>${r("a")}</m:e><m:e>${r("b")}</m:e></m:mr><m:mr><m:e>${r("c")}</m:e><m:e>${r("d")}</m:e></m:mr></m:m>`)), M, style, false);
    const cells = texts(mat.items);
    expect(cells.map((t) => t.text)).toEqual(["a", "b", "c", "d"]);
    expect(cells[0]!.y).toBe(cells[1]!.y);
    expect(cells[2]!.y).toBeGreaterThan(cells[0]!.y);
    expect(cells[1]!.x).toBeGreaterThan(cells[0]!.x);
    // ∑ with limits under and over: the upper limit above the sign, the lower one below
    const sum = texts(layoutEquation(readArg(omath(`<m:nary><m:naryPr><m:chr m:val="∑"/></m:naryPr><m:sub>${r("i")}</m:sub><m:sup>${r("n")}</m:sup><m:e>${r("x")}</m:e></m:nary>`)), M, style, true).items);
    const op = sum.find((t) => t.text === "∑")!, lo = sum.find((t) => t.text === "i")!, hi = sum.find((t) => t.text === "n")!;
    expect(op.size).toBeGreaterThan(20);
    expect(hi.y).toBeLessThan(op.y - 20);
    expect(lo.y).toBeGreaterThan(op.y);
    // An equation array aligns its rows at &
    const arr = texts(layoutEquation(readArg(omath(`<m:eqArr><m:e>${r("x&amp;=1")}</m:e><m:e>${r("yy&amp;=2")}</m:e></m:eqArr>`)), M, style, false).items);
    const eq = arr.filter((t) => t.text === "=");
    expect(eq[0]!.x).toBeCloseTo(eq[1]!.x, 5);
  });

  it("[F-WORD-26] draws inline and display equations in the page", async () => {
    // A display equation alone, centred, then a paragraph with an inline equation between two words
    const body = `<w:p><m:oMathPara ${M_NS}><m:oMath>${r("E=m")}<m:sSup><m:e>${r("c")}</m:e><m:sup>${r("2")}</m:sup></m:sSup></m:oMath></m:oMathPara></w:p><w:p><w:r><w:t xml:space="preserve">Area </w:t></w:r><m:oMath ${M_NS}>${r("πr")}</m:oMath><w:r><w:t xml:space="preserve"> here</w:t></w:r></w:p>`;
    const h = (await openBytes("m.docx", docxBody(body))) as WordHandle;
    const runs = h.textRuns(0);
    // The equations join the text layer; the display one is centred in the 468 pt text width
    const disp = runs.find((t) => t.text === "E=mc2")!;
    expect(disp).toBeDefined();
    expect(disp.rect.x + disp.rect.w / 2).toBeCloseTo(72 + 234, -1);
    // The inline equation sits between the words (the line's text run spans it), on their line
    const line = runs.find((t) => t.text.startsWith("Area") && t.text.endsWith("here"))!, pi = runs.find((t) => t.text === "πr")!;
    expect(pi.rect.x).toBeGreaterThan(line.rect.x + 15);
    expect(pi.rect.x + pi.rect.w).toBeLessThan(line.rect.x + line.rect.w - 15);
    expect(Math.abs(pi.rect.y + pi.rect.h - (line.rect.y + line.rect.h))).toBeLessThan(12);
    // Something dark is drawn in the middle of the display equation's box
    const b = await h.render({ page: 0, scale: 1 });
    let dark = 0;
    for (let x = Math.floor(disp.rect.x); x < disp.rect.x + disp.rect.w; x++) for (let y = Math.floor(disp.rect.y); y < disp.rect.y + disp.rect.h; y++) if (pixel(b, x, y)[0] < 128) dark++;
    expect(dark).toBeGreaterThan(20);
    expect(h.warnings.find((w) => w.code === "object-not-drawn")).toBeUndefined();
  });
});
