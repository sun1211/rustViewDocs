// Records what `$SRC` draws for random scenes and canvas operations. Run from the `$SRC` checkout:
//   ELECTRON_RUN_AS_NODE=1 <electron> <vite-node.mjs> <this file> -- <raster.jsonl> [<full.jsonl>]
// Under Electron, not Node: v1.0 ships on it, and the two differ in the last bit of some sines and cosines, which
// is enough to split a half-turn arc into a different number of pieces.
// The first file gets a sample that is committed, the second every case.
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";

const ENGINE = `${process.cwd()}/packages/engine-ts`;
const PACK_DIR = `${process.cwd()}/packages/fonts`;
const { renderScene, ImageCache } = await import(`${ENGINE}/src/scene/render-scene.ts`);
const { FontDb } = await import(`${ENGINE}/src/fonts/font-db.ts`);
const { Canvas, parseColor } = await import(`${ENGINE}/src/raster/canvas.ts`);
const { flattenPath } = await import(`${ENGINE}/src/raster/path.ts`);
const { blurPlane, blurRgba, morph, alphaPlane } = await import(`${ENGINE}/src/raster/blur.ts`);
const { photoJpeg, photoPng } = await import(`${ENGINE}/test/fixtures/photos.ts`);

const manifest = JSON.parse(readFileSync(`${PACK_DIR}/manifest.json`, "utf8"));
const fonts = new FontDb();
fonts.add(manifest.fonts.map((f: any) => ({ id: f.file, family: f.family, style: f.style, bytes: new Uint8Array(readFileSync(`${PACK_DIR}/${f.file}`)) })));

let seed = 0x7a57;
const next = (): number => {
  seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
  return seed / 0x100000000;
};
const int = (n: number): number => Math.floor(next() * n);
const pick = <T>(list: readonly T[]): T => list[int(list.length)]!;
const chance = (p: number): boolean => next() < p;
/** A number with a few decimals, so both sides read the very same value. */
const num = (from: number, to: number): number => Math.round((from + next() * (to - from)) * 100) / 100;
const hex = (n: number): string => int(16 ** n).toString(16).padStart(n, "0");
const colour = (): string => `#${pick([hex(6), hex(6), hex(6), hex(8), hex(3), "ffffff", "000000", "f8f8f8"])}`;
const sha = (bytes: Uint8Array): string => createHash("sha256").update(bytes).digest("hex").slice(0, 24);
const b64 = (bytes: Uint8Array): string => Buffer.from(bytes).toString("base64");

const PICTURES: Record<string, Uint8Array> = {
  jpeg: photoJpeg(64, 48, 2), other: photoJpeg(64, 48, 3), large: photoJpeg(800, 600, 1), png: photoPng(33, 21, 4),
  wide: photoPng(400, 7, 5), broken: new Uint8Array([0xff, 0xd8, 0xff, 1, 2]),
};

const point = (): string => `${num(-20, 120)} ${num(-20, 100)}`;
function path(): string {
  let d = chance(0.95) ? `M${point()}` : "";
  for (let i = int(6); i >= 0; i--) {
    const c = pick([..."LHVCSQTAZMlhvcsqtazm"]);
    const up = c.toUpperCase();
    const args = up === "H" || up === "V" ? `${num(-30, 110)}` : up === "C" ? `${point()} ${point()} ${point()}` : up === "S" || up === "Q" ? `${point()} ${point()}`
      : up === "A" ? `${num(0, 40)} ${num(0, 40)} ${num(-90, 90)} ${int(2)} ${int(2)} ${point()}` : up === "Z" ? "" : point();
    d += `${c}${args}`;
    if (chance(0.03)) d += pick([" 1e1 5 ", " X ", " 2.5.5 ", " - ", " 3 4 "]);
  }
  return chance(0.4) ? `${d}Z` : d;
}

function paint(): unknown {
  if (chance(0.7)) return chance(0.05) ? "" : colour();
  return { angle: num(-180, 360), stops: Array.from({ length: int(4) }, () => ({ pos: num(0, 1), color: colour() })) };
}

const TEXTS = ["", "A", "Hello, World", "two  spaces here", "Crème brûlée", "日本語", "☐☑✓➢", "שלום", "gyp_QT."];
const FAMILIES = ["Carlito", "Calibri", "Times New Roman", "Consolas", "Unknown"];

function item(): any {
  const kind = pick(["rect", "rect", "line", "path", "path", "text", "text", "image"]);
  const it: any = { type: kind };
  if (kind === "rect") {
    Object.assign(it, { x: num(-10, 80), y: num(-10, 60), w: num(0, 70), h: num(0, 50) });
    if (chance(0.8)) it.fill = paint();
    if (chance(0.4)) Object.assign(it, { stroke: colour(), ...(chance(0.6) ? { strokeWidth: num(0, 5) } : {}), dash: chance(0.3) });
    if (chance(0.3)) it.radius = num(0, 30);
  } else if (kind === "line") {
    const x1 = num(-10, 100), y1 = num(-10, 80);
    Object.assign(it, { x1, y1, x2: chance(0.25) ? x1 : num(-10, 100), y2: chance(0.25) ? y1 : num(-10, 80), color: colour(), width: num(0, 4), dash: chance(0.3) });
  } else if (kind === "path") {
    it.d = path();
    if (chance(0.7)) it.fill = paint();
    if (chance(0.5)) Object.assign(it, { stroke: colour(), ...(chance(0.6) ? { strokeWidth: num(0, 5) } : {}), dash: chance(0.3) });
  } else if (kind === "text") {
    Object.assign(it, { x: num(-10, 80), y: num(0, 80), text: pick(TEXTS), font: { family: pick(FAMILIES), size: num(4, 28), bold: chance(0.3), italic: chance(0.3) }, color: colour(), width: num(0, 60) });
    if (chance(0.3)) it.underline = true;
    if (chance(0.2)) it.strike = true;
    if (chance(0.3)) it.anchor = pick(["start", "middle", "end"]);
    if (chance(0.15)) it.stretch = num(0.3, 2);
    if (chance(0.15)) it.tracking = num(-1, 3);
    if (chance(0.6)) it.underlineStyle = pick(["single", "words", "double", "thick", "dotted", "dashed", "wavy"]);
    if (chance(0.2)) it.underlineColor = colour();
    if (chance(0.12)) { it.rotate = num(-180, 180); if (chance(0.5)) it.origin = { x: num(0, 80), y: num(0, 60) }; }
  } else {
    Object.assign(it, { x: num(-10, 60), y: num(-10, 40), w: num(1, 80), h: num(1, 60), mime: "image/x", picture: pick(Object.keys(PICTURES)) });
    if (chance(0.3)) it.crop = { l: num(0, 0.4), t: num(0, 0.4), r: num(0, 0.4), b: num(0, 0.4) };
    if (chance(0.2)) it.flipH = true;
    if (chance(0.2)) it.flipV = true;
    if (chance(0.3)) it.alpha = num(-0.2, 1.2);
  }
  if (chance(0.3)) it.shape = int(3);
  if (chance(0.08)) it.shadow = { dx: num(-6, 6), dy: num(-6, 6), blur: num(0, 9), color: colour() };
  if (chance(0.06)) it.glow = { radius: num(0, 10), color: colour() };
  if (chance(0.06)) it.softEdge = num(0, 10);
  if (chance(0.06)) it.reflection = { blur: num(0, 4), startA: num(0, 1), endA: num(0, 0.5), endPos: num(0, 1), dist: num(-2, 6), scale: num(0, 1.2) };
  if (chance(0.08)) it.clip = { x: num(0, 50), y: num(0, 40), w: num(0, 60), h: num(0, 40) };
  return it;
}

const MASKS = ["box", "circle", "diamond", "plus", "split", "wheel", "wedge", "blinds", "checker", "bars", "dissolve"];
function state(): any {
  const s: any = { visible: chance(0.9), opacity: chance(0.1) ? 0 : num(0.1, 1), dx: num(-10, 10), dy: num(-10, 10), sx: num(0, 1.5), sy: num(0.2, 1.5), rotate: chance(0.5) ? 0 : num(-180, 180) };
  if (chance(0.3)) s.clip = [num(0, 0.4), num(0, 0.4), num(0.6, 1), num(0.6, 1)];
  if (chance(0.4)) s.mask = { kind: pick(MASKS), frac: num(-0.1, 1.1), inward: chance(0.3), vertical: chance(0.5), ...(chance(0.5) ? { spokes: int(5) } : {}) };
  if (chance(0.3)) s.box = { x: num(0, 40), y: num(0, 30), w: chance(0.1) ? 0 : num(1, 60), h: num(1, 40) };
  if (chance(0.3)) s.tints = Array.from({ length: 1 + int(2) }, () => ({ op: pick(["to", "gray", "invert"]), ...(chance(0.8) ? { color: colour() } : {}), f: num(-0.2, 1.2), parts: pick(["fill", "line", "text", "all"]) }));
  return s;
}

const kept: string[] = [];
const cases: string[] = [];
const add = (value: unknown, keep = true): void => {
  const line = JSON.stringify(value);
  cases.push(line);
  if (keep) kept.push(line);
};
add({ kind: "pictures", pictures: Object.fromEntries(Object.entries(PICTURES).map(([k, v]) => [k, b64(v)])) });

for (let i = 0; i < 6000; i++) {
  const scene: any = { width: num(20, 100), height: num(20, 80), items: Array.from({ length: 1 + int(6) }, item) };
  if (chance(0.3)) scene.background = colour();
  const states = [state(), state(), state()];
  const options: any = { scale: pick([0.25, 0.5, 1, 1, 1.5, 2, 3.3]), paper: pick(["light", "light", "dark", "sepia"]) };
  if (chance(0.2)) options.area = { x: num(0, 40), y: num(0, 30), w: num(5, 60), h: num(5, 50) };
  const real = { ...scene, items: scene.items.map((it: any) => (it.type === "image" ? { ...it, bytes: PICTURES[it.picture] } : it)) };
  let want: unknown;
  try {
    const images = new ImageCache();
    const out = renderScene(real, { ...options, state: (s: number) => states[s] }, fonts, images);
    want = [out.width, out.height, sha(out.rgba)];
  } catch (e) {
    want = { error: String(e).slice(0, 80) };
  }
  add({ kind: "scene", scene, states, options, want }, i % 12 === 0);
}

// ---- Canvas operations the scenes do not reach ----

const noise = (n: number): Uint8Array => Uint8Array.from({ length: n }, () => (chance(0.3) ? 0 : int(256)));
const BLENDS = [undefined, (b: number, s: number) => b * s, (b: number, s: number) => b + s - b * s];
for (let i = 0; i < 1500; i++) {
  const w = 1 + int(30), h = 1 + int(24);
  const background = chance(0.6) ? colour() : null;
  const c = new Canvas(w, h, background ? parseColor(background) : undefined);
  const blend = int(3);
  c.blendFn = BLENDS[blend];
  const d = path();
  const even = chance(0.5);
  const polys = flattenPath(d, { a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 });
  const mask = c.coverageMask(polys, even);
  if (chance(0.5)) c.clipMask = mask;
  const corners = Array.from({ length: 6 }, () => num(-5, 35));
  const colours = Array.from({ length: 9 }, () => int(256));
  const opacity = num(0, 1);
  c.fillTriangle(corners[0]!, corners[1]!, colours.slice(0, 3), corners[2]!, corners[3]!, colours.slice(3, 6), corners[4]!, corners[5]!, colours.slice(6), opacity);
  const layer = noise(12 * 9 * 4);
  const at = [int(30) - 10, int(20) - 10];
  c.drawLayer(layer, at[0]!, at[1]!, 12, 9, opacity);
  c.fillPolylines(polys, () => parseColor("#3366cc80"), even);
  const sigma = pick([0, 0.01, 0.3, 1, 2.5, 7, num(0, 12)]);
  const radius = pick([0, 0.4, 1, 2, -1, -3, 100]);
  const plane = alphaPlane(c.rgba, w, h);
  blurPlane(plane, w, h, sigma);
  const shaped = morph(plane, w, h, radius);
  add({
    kind: "canvas", w, h, background, blend, path: d, even, mask: mask ? [mask.x0, mask.y0, mask.w, mask.h, sha(mask.data)] : null,
    corners, colours, opacity, layer: b64(layer), at, useMask: c.clipMask !== undefined, sigma, radius,
    want: [sha(c.rgba), sha(new Uint8Array(shaped.buffer)), sha(blurRgba(c.rgba, w, h, sigma))],
  }, i % 10 === 0);
}

// drawImage with random pictures, placements, crops, flips, opacities, clips and blend functions
for (let i = 0; i < 2000; i++) {
  const w = 1 + int(30), h = 1 + int(24), background = chance(0.5) ? colour() : null;
  const c = new Canvas(w, h, background ? parseColor(background) : undefined);
  const blend = int(3);
  c.blendFn = BLENDS[blend];
  const clip = chance(0.3) ? [int(10), int(10), 10 + int(25), 8 + int(20)] : null;
  if (clip) c.clipBox = { x0: clip[0]!, y0: clip[1]!, x1: clip[2]!, y1: clip[3]! };
  const pw = chance(0.2) ? 40 + int(60) : 1 + int(16), ph = chance(0.2) ? 40 + int(60) : 1 + int(16);
  const pixels = Uint8Array.from({ length: pw * ph * 4 }, (_, k) => (k % 4 === 3 && chance(0.5) ? 255 : int(256)));
  const at = [num(-10, 25), num(-10, 20), num(-2, 40), num(-2, 30)];
  const crop = chance(0.4) ? { l: num(-0.1, 0.6), t: num(-0.1, 0.6), r: num(-0.1, 0.6), b: num(-0.1, 0.6) } : null;
  const opacity = chance(0.5) ? 1 : num(0, 1), flipH = chance(0.3), flipV = chance(0.3);
  c.drawImage({ width: pw, height: ph, rgba: pixels }, at[0]!, at[1]!, at[2]!, at[3]!, crop ?? undefined, opacity, flipH, flipV);
  add({ kind: "image", w, h, background, blend, clip, pw, ph, pixels: b64(pixels), at, crop, opacity, flipH, flipV, want: sha(c.rgba) }, i % 20 === 0);
}

const out = process.argv.slice(process.argv.indexOf("--") + 1).filter((a) => a.endsWith(".jsonl"));
writeFileSync(out[0]!, `${kept.join("\n")}\n`);
if (out[1]) writeFileSync(out[1], `${cases.join("\n")}\n`);
console.log(`${kept.length} kept of ${cases.length}; errors ${cases.filter((c) => c.includes('"error"')).length}`);
