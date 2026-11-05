// [F-PERF-02] [F-PERF-03] The fast paths of the text metrics and the page background give exactly the numbers and bytes of the
// plain definitions they replaced (the end-to-end output of every document must not move when the engine gets faster).
import { describe, expect, it } from "vitest";
import { Canvas, parseColor } from "../src/raster/canvas.js";
import { FontDb } from "../src/fonts/font-db.js";
import type { FontSpec } from "../src/scene/scene.js";
import { PACK } from "./helpers.js";

/** The definition of `edges`: the width of every prefix, measured on its own, doubled at surrogate pairs. */
function edgesByDefinition(db: FontDb, text: string, font: FontSpec): number[] {
  // 1. Measure each growing prefix on its own (quadratic, which is why the real one does not)
  const out = [0];
  let acc = "";
  for (const ch of text) { acc += ch; out.push(db.measure(acc, font)); }
  // 2. Map code-point boundaries to UTF-16 offsets: a surrogate pair repeats its boundary
  const res: number[] = [0];
  let i = 0;
  for (const ch of text) { i++; res.push(out[i] ?? 0); if (ch.length === 2) res.push(out[i] ?? 0); }
  return res;
}

/** Texts with kerning pairs, accents, a CJK character, an emoji (surrogate pair), spaces and lone surrogates. */
const TEXTS = ["", "A", "Hello, World", "AVATAR Tomato To.", "Crème brûlée à la façon", "日本語 text", "Smile 😀 and 😀😀 done", "lone \ud83d high and \ude00 low", "    ", "The quick brown fox jumps over the lazy dog 0123456789"];

describe("text metrics", () => {
  // Real fonts, a family that exists only as regular (so bold and italic are synthesised), a substituted Office family, and no fonts
  const full = new FontDb(); full.add(PACK);
  const regularOnly = new FontDb(); regularOnly.add(PACK.filter((f) => f.family === "Carlito" && f.style === "regular"));
  const empty = new FontDb();
  const cases: { readonly name: string; readonly db: FontDb; readonly font: FontSpec }[] = [
    { name: "an installed family", db: full, font: { family: "Liberation Serif", size: 11.5, bold: false, italic: false } },
    { name: "a bold italic face", db: full, font: { family: "Carlito", size: 20, bold: true, italic: true } },
    { name: "a substituted Office family", db: full, font: { family: "Calibri", size: 9, bold: false, italic: false } },
    { name: "synthetic bold and italic", db: regularOnly, font: { family: "Carlito", size: 14, bold: true, italic: true } },
    { name: "no font registered", db: empty, font: { family: "Anything", size: 12, bold: false, italic: false } },
  ];

  it("[F-PERF-02] edges() equals the width of every prefix, bit for bit", () => {
    // Every font situation against every text, compared with the plain definition
    for (const { name, db, font } of cases) {
      for (const text of TEXTS) {
        // toEqual on numbers compares exactly (Object.is): a one-ulp difference fails
        expect(db.edges(text, font), `${name}: ${JSON.stringify(text)}`).toEqual(edgesByDefinition(db, text, font));
      }
    }
  });

  it("[F-PERF-02] measure() of a whole text is the last boundary of edges()", () => {
    // The two entry points must agree on the total width of the same text
    for (const { db, font } of cases) {
      for (const text of TEXTS) {
        // The last boundary is the width of everything
        const e = db.edges(text, font);
        expect(db.measure(text, font)).toBe(e[e.length - 1]);
      }
    }
  });

  it("[F-PERF-02] a face is found by the family as written, and fonts added later are seen", () => {
    // The table behind resolve() is keyed by the caller's spelling; adding fonts must clear it
    const db = new FontDb();
    // 1. Without fonts the heuristic width answers (and the miss is remembered)
    const before = db.measure("Hello", { family: "Carlito", size: 10, bold: false, italic: false });
    db.add(PACK);
    // 2. After the pack is added the real font answers, whatever the spelling of the family
    const after = db.measure("Hello", { family: "Carlito", size: 10, bold: false, italic: false });
    expect(before).not.toBe(after);
    expect(db.resolve("CARLITO", false, false)?.font.family).toBe(db.resolve("carlito", false, false)?.font.family);
  });
});

describe("page background", () => {
  /** The generic path: composite the colour pixel by pixel over the transparent canvas. */
  function composited(w: number, h: number, bg: ReturnType<typeof parseColor>): Uint8Array {
    const c = new Canvas(w, h);
    c.fillRectFast(0, 0, w, h, () => bg);
    return c.rgba;
  }

  it("[F-PERF-03] fills the canvas with the same bytes as compositing the colour onto every pixel", () => {
    // Opaque, translucent (8-digit hex), fully transparent, and sizes that are not multiples of anything convenient
    // (every colour at every size is compared with the generic path, byte for byte)
    for (const css of ["#ffffff", "#2b2b2b", "#f4ecd8", "#336699cc", "#33669980", "#00000000", "#ff000001"]) {
      for (const [w, h] of [[1, 1], [7, 3], [64, 48], [101, 77]] as const) {
        const bg = parseColor(css);
        expect(new Canvas(w, h, bg).rgba, `${css} ${w}x${h}`).toEqual(composited(w, h, bg));
      }
    }
  });

  it("[F-PERF-03] drawing over the filled background still blends (the fill is a starting state, not a mask)", () => {
    // Paper first, then a red square drawn over it
    const c = new Canvas(10, 10, parseColor("#ffffff"));
    c.fillRectFast(2, 2, 6, 6, () => parseColor("#ff0000"));
    // Inside the rectangle is red, outside is still the paper
    expect([...c.rgba.slice((3 * 10 + 3) * 4, (3 * 10 + 3) * 4 + 4)]).toEqual([255, 0, 0, 255]);
    expect([...c.rgba.slice(0, 4)]).toEqual([255, 255, 255, 255]);
  });
});
