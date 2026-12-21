// The engine oracle (ARCHITECTURE §17.3): what v1.0's engine says and draws for every frozen corpus file.
//   VIEWDOCS_SRC=<v1.0 worktree> (cd $VIEWDOCS_SRC && npx vite-node <this file> -- <out> [--scenes] [--units])
import { createHash } from "node:crypto";
import { mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join, relative } from "node:path";

const SRC = process.env.VIEWDOCS_SRC!;
const corpus = join(import.meta.dirname, "../corpus");
const out = process.argv.find((a, i) => i >= 2 && a.startsWith("/"))!;

// A fixed clock: date fields and "today" formulas must not change between two exports
const NOW = Date.parse("2026-01-15T12:00:00Z");
const RealDate = Date;
globalThis.Date = class extends RealDate {
  constructor(...args: any[]) { super(...((args.length ? args : [NOW]) as [number])); }
  static now() { return NOW; }
} as DateConstructor;

const { PNG } = createRequire(join(SRC, "apps/desktop/package.json"))("pngjs");
const src = (p: string) => import(/* @vite-ignore */ join(SRC, p));
const { createTsEngine } = await src("packages/engine-ts/src/index.ts");
const { decodeImage } = await src("packages/engine-ts/src/image/decode.ts");
const { renderScene, ImageCache } = await src("packages/engine-ts/src/scene/render-scene.ts");
const { FontDb } = await src("packages/engine-ts/src/fonts/font-db.ts");
const { readFontPack } = await src("packages/node/src/fonts.ts");
const { limitsFor } = await src("packages/core/src/index.ts");

const PACK = readFontPack(join(SRC, "packages/fonts"));
const LIMITS = limitsFor("desktop");
const engine = createTsEngine();
await engine.registerFonts(PACK);

/** Pages, slides and artboards whose text and links are exported. */
const TEXT_PAGES = 20;
/** Pages drawn, at these scales, plus one tile. */
const DRAW_PAGES = 3, SCALES = [1, 2], TILE_SCALE = 4;
/** A bitmap over this is recorded as skipped: it would make the oracle too large to keep. */
const MAX_PIXELS = 6_000_000;

const sha = (b: Uint8Array) => createHash("sha256").update(b).digest("hex");
/** JSON with typed arrays as numbers, bytes as their hash, and the numbers JSON cannot hold as strings. */
const plain = (_k: string, v: unknown): unknown => {
  if (v instanceof Uint8Array) return { sha256: sha(v), length: v.length };
  if (ArrayBuffer.isView(v)) return Array.from(v as Float32Array);
  if (v instanceof Map) return Object.fromEntries(v);
  if (typeof v === "number" && !Number.isFinite(v)) return String(v);
  return v;
};
const write = (dir: string, file: string, value: unknown) => {
  mkdirSync(join(dir, file, ".."), { recursive: true });
  writeFileSync(join(dir, file), `${JSON.stringify(value, plain)}\n`);
};
const png = (dir: string, file: string, b: { width: number; height: number; rgba: Uint8Array }) => {
  mkdirSync(join(dir, file, ".."), { recursive: true });
  const image = new PNG({ width: b.width, height: b.height });
  image.data = Buffer.from(b.rgba.buffer, b.rgba.byteOffset, b.width * b.height * 4);
  writeFileSync(join(dir, file), PNG.sync.write(image));
};
const failure = (e: unknown) => ({ error: (e as Error).constructor.name, code: (e as { code?: string }).code });
/** Runs one part of the export; a typed error is part of the expected answer. */
const attempt = async (dir: string, file: string, make: () => unknown) => {
  try { write(dir, file, await make()); } catch (e) { write(dir, file, failure(e)); }
};
const draw = async (dir: string, file: string, size: { w: number; h: number }, scale: number, make: () => Promise<any>) => {
  if (size.w * scale * size.h * scale > MAX_PIXELS) return write(dir, `${file}.json`, { skipped: "larger than MAX_PIXELS" });
  try { png(dir, `${file}.png`, await make()); } catch (e) { write(dir, `${file}.json`, failure(e)); }
};

/** One word, one phrase with its case, and a query that cannot match. */
function queries(text: string): { query: string; matchCase?: boolean }[] {
  const words = text.match(/\p{L}{3,}/gu) ?? [];
  const word = words[0] ?? "the";
  return [{ query: word }, { query: words.length > 1 ? `${words[0]} ${words[1]}` : word, matchCase: true }, { query: "zqxjkv-none" }];
}

async function find(dir: string, doc: any, text: string) {
  await attempt(dir, "find.json", async () => {
    const results = [];
    for (const q of queries(text)) results.push({ ...q, hits: await doc.find(q.query, { matchCase: q.matchCase ?? false }) });
    return results;
  });
}

async function paged(dir: string, doc: any) {
  const slides = doc.kind === "slides";
  const count = slides ? doc.slideCount : doc.pageCount;
  const size = (i: number) => (slides ? doc.slideSize : doc.pageSize(i));
  let text = "";
  for (let i = 0; i < Math.min(count, TEXT_PAGES); i++) {
    await attempt(dir, `text/${i}.json`, () => {
      const runs = doc.textRuns(i);
      text += `${runs.map((r: { text: string }) => r.text).join(" ")} `;
      return runs;
    });
    await attempt(dir, `links/${i}.json`, () => doc.links(i));
  }
  await attempt(dir, "outline.json", () => doc.outline());
  await find(dir, doc, text);
  for (let i = 0; i < Math.min(count, DRAW_PAGES); i++) {
    for (const scale of SCALES) {
      await draw(dir, `pixels/${i}@${scale}`, size(i), scale, () => doc.render(slides ? { slide: i, scale } : { page: i, scale }));
    }
  }
  if (!slides && count > 0) {
    // One tile at high zoom: the top-left quarter of the first page
    const s = size(0), area = { x: 0, y: 0, w: s.w / 4, h: s.h / 4 };
    await draw(dir, `pixels/0@${TILE_SCALE}-tile`, { w: area.w, h: area.h }, TILE_SCALE, () => doc.renderArea({ page: 0, scale: TILE_SCALE, area }));
  }
  if (slides) {
    await attempt(dir, "show.json", () => {
      const steps = [doc.show.start()];
      // Every click of the first three slides
      for (let n = 0; n < 200; n++) {
        const step = doc.show.next();
        if (!step || step.slide >= DRAW_PAGES) break;
        steps.push(step);
      }
      return { customShows: doc.show.customShows(), steps, slides: Array.from({ length: Math.min(count, DRAW_PAGES) }, (_, i) => doc.slideInfo(i)) };
    });
  }
}

async function sheets(dir: string, doc: any) {
  write(dir, "sheets.json", doc.sheets);
  await attempt(dir, "styles.json", () => doc.styles());
  let text = "";
  for (let i = 0; i < Math.min(doc.sheets.length, 5); i++) {
    await attempt(dir, `geometry/${i}.json`, () => doc.geometry(i));
    await attempt(dir, `window/${i}.json`, () => {
      const cells = doc.window(i, { firstRow: 0, firstCol: 0, lastRow: 199, lastCol: 25 });
      text += `${cells.map((c: { text: string }) => c.text).join(" ")} `;
      return cells;
    });
    await attempt(dir, `objects/${i}.json`, () => doc.objects(i));
    await attempt(dir, `cells/${i}.json`, () =>
      doc.window(i, { firstRow: 0, firstCol: 0, lastRow: 199, lastCol: 25 }).slice(0, 20).map((c: { row: number; col: number }) => doc.cellInfo(i, c.row, c.col)));
  }
  await attempt(dir, "outline.json", () => doc.outline());
  await find(dir, doc, text);
}

async function document(file: string, name: string, password: string) {
  const dir = join(out, relative(corpus, file));
  const bytes = new Uint8Array(readFileSync(file));
  let doc: any;
  try {
    const detected = await engine.detect(bytes.subarray(0, 65536), name);
    doc = await engine.open({ name, bytes, limits: LIMITS, ...(password ? { password } : {}) });
    const paged = doc.kind !== "sheet";
    const count = doc.kind === "slides" ? doc.slideCount : paged ? doc.pageCount : doc.sheets.length;
    write(dir, "info.json", {
      detected, kind: doc.kind, count,
      sizes: paged ? Array.from({ length: Math.min(count, 1000) }, (_, i) => (doc.kind === "slides" ? doc.slideSize : doc.pageSize(i))) : undefined,
      info: doc.info, warnings: doc.warnings, missingFonts: doc.missingFonts,
    });
  } catch (e) {
    write(dir, "info.json", failure(e));
    return;
  }
  try {
    await (doc.kind === "sheet" ? sheets(dir, doc) : paged(dir, doc));
  } catch (e) {
    write(dir, "failed.json", failure(e));
  } finally {
    doc.dispose();
  }
}

// The manifest gives each file its original name (the engine routes by it) and password
const manifest = new Map(readFileSync(join(corpus, "MANIFEST.md"), "utf8").split("\n").filter((l) => l.includes("| ") && l.includes("/"))
  .map((l) => l.split(" | ").map((c) => c.replace(/^\| /, ""))).map((c) => [c[0], { name: c[1]!, password: c[2]! }]));
const files = readdirSync(corpus, { recursive: true, encoding: "utf8" }).filter((f) => f.includes("/") && !f.split("/").pop()!.startsWith(".") && statSync(join(corpus, f)).isFile()).sort();
let done = 0;
for (const f of files) {
  const entry = manifest.get(f);
  if (!entry) throw new Error(`no manifest row: ${f}`);
  if (f.startsWith("images/")) {
    const dir = join(out, f);
    try {
      const image = decodeImage(new Uint8Array(readFileSync(join(corpus, f))));
      if (!image) write(dir, "info.json", { error: "not decoded" });
      else {
        write(dir, "info.json", { width: image.width, height: image.height });
        if (image.width * image.height <= MAX_PIXELS) png(dir, "image.png", image);
      }
    } catch (e) { write(dir, "info.json", failure(e)); }
  } else await document(join(corpus, f), entry.name, entry.password);
  if (++done % 200 === 0) console.log(`${done}/${files.length}`);
}
console.log(`exported ${done} files`);

if (process.argv.includes("--scenes")) {
  const fonts = new FontDb();
  fonts.add(PACK);
  const picture = readFileSync(join(SRC, "packages/engine-ts/test/fixtures/images/baseline-optimized-77x53.jpg"));
  const font = { family: "Carlito", size: 18, bold: false, italic: false };
  const scene = (items: unknown[]) => ({ width: 200, height: 120, items });
  const box = { type: "rect", x: 40, y: 20, w: 120, h: 70, fill: "#3b6ea5" };
  const image = { type: "image", x: 40, y: 20, w: 77, h: 53, mime: "image/jpeg", bytes: new Uint8Array(picture) };
  // 13 scenes: the five item kinds, then the effects an item can carry
  const scenes: Record<string, unknown> = {
    rect: scene([box, { type: "rect", x: 10, y: 10, w: 50, h: 40, stroke: "#c00000", strokeWidth: 1.5, radius: 8, dash: true }]),
    line: scene([{ type: "line", x1: 5.5, y1: 7.25, x2: 190, y2: 101, color: "#000000", width: 0.75 }, { type: "line", x1: 10, y1: 110, x2: 190, y2: 20, color: "#008000", width: 3, dash: true }]),
    path: scene([{ type: "path", d: "M20 100 C60 10 140 10 180 100 Z", fill: { angle: 30, stops: [{ pos: 0, color: "#ffcc00" }, { pos: 1, color: "#cc0066" }] }, stroke: "#222222", strokeWidth: 2 }]),
    text: scene([{ type: "text", x: 10, y: 60, text: "Sphinx of black quartz", font, color: "#111111", width: 180 }, { type: "text", x: 100, y: 95, text: "underline", font: { ...font, bold: true, italic: true }, color: "#1f4e79", width: 80, anchor: "middle", underline: true, strike: true, underlineStyle: "wavy" }]),
    image: scene([image, { ...image, x: 120, w: 60, h: 90, crop: { l: 0.1, t: 0.2, r: 0.1, b: 0 }, flipH: true, alpha: 0.6 }]),
    shadow: scene([{ ...box, shadow: { dx: 4, dy: 5, blur: 6, color: "#00000080" } }]),
    glow: scene([{ ...box, glow: { radius: 9, color: "#ff8800a0" } }]),
    reflection: scene([{ ...box, h: 45, reflection: { blur: 2, startA: 0.5, endA: 0, endPos: 0.8, dist: 3, scale: 1 } }]),
    softEdge: scene([{ ...box, softEdge: 12 }]),
    clip: scene([{ type: "text", x: 10, y: 60, text: "clipped at the box edge", font, color: "#111111", width: 180, clip: { x: 10, y: 40, w: 90, h: 24 } }]),
    rotate: scene([{ type: "text", x: 20, y: 100, text: "watermark", font: { ...font, size: 30 }, color: "#999999", width: 150, rotate: -30, origin: { x: 100, y: 60 }, stretch: 1.2, tracking: 2 }]),
    gradient: scene([{ ...box, fill: { angle: 90, stops: [{ pos: 0, color: "#ffffff" }, { pos: 0.5, color: "#3b6ea5" }, { pos: 1, color: "#000000" }] }, radius: 20 }]),
    state: scene([{ ...box, shape: 1 }]),
  };
  for (const [name, value] of Object.entries(scenes)) {
    const state = name === "state" ? () => ({ visible: true, opacity: 0.7, dx: 8, dy: -4, sx: 1.1, sy: 0.9, rotate: 12, mask: { kind: "circle", frac: 0.75 } }) : undefined;
    for (const scale of SCALES) png(out, `scenes/${name}@${scale}.png`, renderScene(value, { scale, state }, fonts, new ImageCache()));
    write(out, `scenes/${name}.json`, value);
  }
  console.log(`scenes ${Object.keys(scenes).length}`);
}

if (process.argv.includes("--units")) {
  const values = [0, -0, 0.5, -0.5, 1.5, -1.5, 2.5, -2.5, 1.005, 2 ** 31, -(2 ** 31), 2 ** 32 + 1.5, 1e21, 1e-7, 123456789.125, 0.1 + 0.2, NaN, Infinity, -Infinity];
  write(out, "units.json", values.map((v) => ({
    input: Object.is(v, -0) ? "-0" : String(v), round: String(Math.round(v)), toFixed0: v.toFixed(0), toFixed2: v.toFixed(2), string: String(v), or0: v | 0,
    roundIsNegativeZero: Object.is(Math.round(v), -0),
  })));
  console.log("units");
}
