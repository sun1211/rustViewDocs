// Hostile VectorCraft files (F-VEC-20): size and decompression caps, nesting, object and anchor counts, blend and repeat explosions,
// wrong-typed fields, damaged data, a seeded mutation fuzz, linked and placed content, page truncation. Opening must end in a typed
// error or a handle whose pages render; nothing may crash, hang or read outside the bytes.
import { describe, expect, it } from "vitest";
import { CorruptDocumentError, LimitError, ViewDocsError, type VectorHandle } from "@viewdocs/core";
import { gzipSync } from "fflate";
import { gunzipBounded } from "../src/vector/read.js";
import { artboard, box, circle, effect, fill, gradient, group, layer, node, path, red, rgb, solid, stroke, text, vectorBytes, vectorDoc, type J } from "./fixtures/vector.js";
import { LIMITS, engine, openBytes } from "./helpers.js";

/** Opens and renders every artboard; returns the handle. */
async function drawAll(bytes: Uint8Array, limits = LIMITS): Promise<VectorHandle> {
  const h = await (await engine()).open({ name: "a.vectorcraft", bytes, limits });
  // Handle the special case first
  if (h.kind !== "vector") throw new Error("not a vector document");
  for (let i = 0; i < h.pageCount; i++) await h.render({ page: i, scale: 1 });
  return h;
}

describe("F-VEC-20 hostile input", () => {
  it("[F-VEC-20] refuses a gzip bomb by its unpacked size, before it is held in memory", async () => {
    // 3 MB of zeros packs to a few KB: unpacking is cut at the cap (the direct call) and by the open limits (through the engine)
    const bomb = gzipSync(new Uint8Array(3_000_000));
    expect(bomb.length).toBeLessThan(10_000);
    expect(() => gunzipBounded(bomb, 1_000_000)).toThrow(LimitError);
    expect(gunzipBounded(bomb, 4_000_000).length).toBe(3_000_000);
    await expect(openBytes("a.vectorcraft", bomb)).rejects.toBeInstanceOf(CorruptDocumentError);
    await expect((await engine()).open({ name: "a.vectorcraft", bytes: bomb, limits: { ...LIMITS, maxTotalBytes: 1_000_000 } })).rejects.toBeInstanceOf(LimitError);
  });

  // Tests of hostile input: refuses a gzip bomb by its unpacked size, before it is held in memory
  it("[F-VEC-20] caps nesting depth and the number of objects", async () => {
    // 80 nested groups pass the depth cap of 64 only if refused; 200 100 empty groups pass the object cap of 200 000 only if refused
    let deep: J = box(0, 0, 10, 10, [red]);
    for (let i = 0; i < 80; i++) deep = group([deep]);
    await expect(openBytes("a.vectorcraft", vectorBytes(vectorDoc({ layers: [layer([deep])] })))).rejects.toBeInstanceOf(CorruptDocumentError);
    const many = Array.from({ length: 200_100 }, () => ({ id: 1, kind: { type: "group", children: [] } }));
    await expect(openBytes("a.vectorcraft", vectorBytes(vectorDoc({ layers: [layer(many)] })))).rejects.toBeInstanceOf(CorruptDocumentError);
  });

  it("[F-VEC-20] caps the number of anchors in a document", async () => {
    // Two million anchors is the cap; one path with two million and one is refused
    const anchors = Array.from({ length: 2_000_001 }, () => ({ p: [1, 1] }));
    await expect(openBytes("a.vectorcraft", vectorBytes(vectorDoc({ layers: [layer([path({ subpaths: [{ anchors, closed: true }] }, [red])])] })))).rejects.toBeInstanceOf(CorruptDocumentError);
  });

  it("[F-VEC-20] caps blend steps and repeat instances and still draws", async () => {
    // A thousand steps between ten keys and a 200 × 200 grid repeat are cut to the engine's caps, reported, and drawn within a few seconds
    const keys = Array.from({ length: 10 }, (_, i) => box(i * 18, 90, i * 18 + 10, 110, [red]));
    // Checks: repeat instances
    const started = Date.now();
    const h = await drawAll(vectorBytes(vectorDoc({ layers: [layer([
      node({ type: "blend", children: keys, spec: { spacing: { steps: 1000 } } }),
      node({ type: "repeat", kind: { type: "grid", hSpacing: 0, vSpacing: 0, rows: 200, cols: 200 }, source: [box(0, 0, 1, 1, [red])] }),
    ])] })));
    expect(h.warnings).toContainEqual({ code: "feature-not-supported", count: 2 });
    expect(Date.now() - started).toBeLessThan(15_000);
  });

  it("[F-VEC-20] reads wrong-typed and out-of-range fields as their defaults", async () => {
    // Strings where numbers belong, huge and negative numbers, unknown enum names, missing paint: opens, draws, never throws
    const odd = node({ type: "path", path: { subpaths: [{ anchors: [{ p: [0, 0] }, { p: ["x", 5] }, { p: [100, 0] }, { p: [1e308, 1e308] }, { p: [100, 100] }], closed: "yes" }] }, rule: 7 },
      [{ kind: "fill", paint: { type: "solid", color: { model: "cmyk", c: 9, m: -3, y: "a", k: 1e9 } }, opacity: "half", blend: "Bogus" }, { kind: "stroke", paint: { type: "gradient", gradient: { kind: "Linear", stops: [] } }, width: -5, cap: "Flat", dash: { pattern: [-1, "a"] } }, { kind: "tassel" }],
      { opacity: 5, blend: 3, visible: "no", effects: "none" });
    const h = await drawAll(vectorBytes(vectorDoc({ layers: [layer([odd, box(10, 10, 60, 60, [red])])], artboards: [artboard(0, 0, 200, 200), artboard(5, 5, 5, 50), { id: "x", rect: { x0: "a" } }] })));
    expect(h.pageCount).toBe(1);
  });

  it("[F-VEC-20] never throws for mutated documents (seeded fuzz): a typed error or a page that renders", async () => {
    // 150 mutations of a document with every feature: random values replace random members; each outcome is a ViewDocsError or a drawn page
    const base = vectorDoc({ layers: [layer([
      path(circle(100, 100, 50), [fill(gradient("Radial", [[0, rgb(255, 0, 0)], [1, rgb(0, 0, 255)]])), stroke(solid(rgb(0, 0, 0)), 4, { dash: { pattern: [4, 2], offset: 1 } })], { opacity: 0.8, appearance: { items: [red], effects: [effect("blur.gaussian", { radius: 4 })] } }),
      node({ type: "blend", children: [box(0, 0, 10, 10, [red]), box(100, 0, 110, 10, [red])], spec: { spacing: { steps: 3 } } }),
      node({ type: "repeat", kind: { type: "radial", instances: 3, radius: 20, center: [50, 50] }, source: [box(0, 0, 5, 5, [red])] }),
      node({ type: "envelope", content: [box(0, 0, 50, 20, [red])], kind: { type: "warp", style: "wave", bend: 50 }, fidelity: 50 }),
      text(10, 150, "Fuzz text", 16),
    ])], symbols: [{ name: "s", art: box(0, 0, 5, 5, [red]) }] });
    // Checks: never throws for mutated documents (seeded fuzz): a typed error or a page that renders
    let seed = 12345;
    const rnd = (n: number): number => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed % n; };
    const values: unknown[] = [undefined, "x", -1, 0, 1e308, [], {}, [1, 2, 3], true, { type: "path" }, "NaN", 2 ** 53];
    const places = (v: unknown, out: { o: Record<string, unknown> | unknown[]; k: string | number }[]): void => {
      // Every member of every object and array, as a place that can be overwritten
      if (typeof v !== "object" || v === undefined) return;
      const o = v as Record<string, unknown>;
      for (const k of Object.keys(o)) { out.push({ o, k }); places(o[k], out); }
    };
    let typed = 0, drawn = 0;
    for (let n = 0; n < 150; n++) {
      const doc = JSON.parse(JSON.stringify(base)) as J;
      const all: { o: Record<string, unknown> | unknown[]; k: string | number }[] = [];
      places(doc["document"], all);
      for (let m = 0; m < 3; m++) { const p = all[rnd(all.length)]!; (p.o as Record<string, unknown>)[p.k as string] = values[rnd(values.length)]; }
      try {
        const h = await drawAll(new TextEncoder().encode(JSON.stringify(doc)));
        h.textRuns(0); await h.find("a", {}); h.text();
        drawn++;
      } catch (e) {
        // Only typed errors are acceptable
        expect(e).toBeInstanceOf(ViewDocsError);
        typed++;
      }
    }
    expect(typed + drawn).toBe(150);
    expect(drawn).toBeGreaterThan(50);
  }, 60_000);

  it("[F-VEC-20] reads no linked files, opens no placed documents, runs no plug-in effects, and truncates pages to the limit", async () => {
    // A linked image with no embedded data draws nothing and is reported; a placed document and a plug-in effect are noted; pages beyond the limit are dropped
    const linked = node({ type: "image", key: "k", width: 10, height: 10, xf: [1, 0, 0, 1, 0, 0], link: { path: "/etc/passwd" } });
    // Checks: opens no placed documents
    const placed = node({ type: "placeddocument", path: "/etc/hosts" });
    const h = await drawAll(vectorBytes(vectorDoc({
      layers: [layer([linked, placed, box(0, 0, 10, 10, [red], { appearance: { items: [red], effects: [effect("plugin.exec", { cmd: "rm -rf /" })] } })])],
      artboards: Array.from({ length: 5 }, (_, i) => artboard(0, i * 300, 100, i * 300 + 100, `B${i}`)),
    })), { ...LIMITS, maxPages: 2 });
    expect(h.pageCount).toBe(2);
    expect(h.warnings.map((w) => w.code).sort()).toEqual(["effect-not-drawn", "feature-not-supported", "image-skipped", "pages-truncated"]);
  });
});
