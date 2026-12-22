// Records what `$SRC` reads from images and metafiles: the ones it ships as fixtures, encoder-made and random ones,
// and damaged copies of them. Run from the `$SRC` checkout:
//   pnpm exec vite-node <this file> -- <images.jsonl> [<full.jsonl>]
// The first file gets a sample that is committed, the second every case.
import { createHash } from "node:crypto";
import { mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { crc32, deflateSync } from "node:zlib";

const ENGINE = `${process.cwd()}/packages/engine-ts`;
const { decodeImage, imageSize, reductionFor } = await import(`${ENGINE}/src/image/decode.ts`);
const { decodeJpeg } = await import(`${ENGINE}/src/image/jpeg.ts`);
const { decodeGif } = await import(`${ENGINE}/src/image/gif.ts`);
const { parseMetafile, metafileItems } = await import(`${ENGINE}/src/image/metafile.ts`);
const { encodeJpeg } = await import(`${ENGINE}/test/fixtures/jpeg-encoder.ts`);
const { photoPixels, pngOf } = await import(`${ENGINE}/test/fixtures/photos.ts`);
const { sampleEmf, sampleWmf } = await import(`${ENGINE}/test/fixtures/metafile.ts`);

// v1.0 builds a new GIF dictionary entry from the last pixel of the run; the format says the first. The port follows the
// format, so its answers are recorded from the same file with that one statement corrected.
const gifSource = readFileSync(`${ENGINE}/src/image/gif.ts`, "utf8");
const gifFixed = gifSource
  .replace("while (sp > 0 && o < max) out[o++] = stack[--sp]!;", "const head = stack[sp - 1]!;\n    while (sp > 0 && o < max) out[o++] = stack[--sp]!;")
  .replace("suffix[next] = stack[0]!", "suffix[next] = head");
if (gifFixed === gifSource || !gifFixed.includes("suffix[next] = head")) throw new Error("gif.ts no longer matches the correction");
const gifDir = mkdtempSync(join(tmpdir(), "vd-gif-"));
writeFileSync(join(gifDir, "gif-fixed.ts"), gifFixed);
const { decodeGif: decodeGifFixed } = await import(join(gifDir, "gif-fixed.ts"));

const [outSample, outFull] = process.argv.slice(2).filter((a) => a.endsWith(".jsonl")) as [string, string | undefined];
const sample: string[] = [], full: string[] = [];
const add = (row: unknown, inSample: boolean) => { const line = JSON.stringify(row); full.push(line); if (inSample) sample.push(line); };
const b64 = (b: Uint8Array) => Buffer.from(b).toString("base64");
const sha = (b: Uint8Array) => createHash("sha256").update(b).digest("hex").slice(0, 16);
const pic = (p: any) => (p ? `${p.width}x${p.height}:${sha(p.rgba)}` : null);

/** Deterministic pseudo-random numbers (the xorshift of `jpeg-differential.test.ts`). */
function random(seed: number): () => number {
  let s = (seed * 2654435761) >>> 0 || 1;
  for (let i = 0; i < 4; i++) { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; }
  return () => { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; return s / 4294967296; };
}
const int = (next: () => number, n: number) => Math.floor(next() * n);
const pick = <T>(next: () => number, list: readonly T[]): T => list[int(next, list.length)]!;
const cat = (...p: Uint8Array[]): Uint8Array => { const o = new Uint8Array(p.reduce((a, x) => a + x.length, 0)); let i = 0; for (const x of p) { o.set(x, i); i += x.length; } return o; };
const u8 = (...v: number[]) => Uint8Array.from(v, (x) => x & 255);
const u16 = (...v: number[]) => { const b = new Uint8Array(v.length * 2), d = new DataView(b.buffer); v.forEach((x, i) => d.setUint16(i * 2, x & 0xffff, true)); return b; };
const u32 = (...v: number[]) => { const b = new Uint8Array(v.length * 4), d = new DataView(b.buffer); v.forEach((x, i) => d.setUint32(i * 4, x >>> 0, true)); return b; };
const f32 = (...v: number[]) => { const b = new Uint8Array(v.length * 4), d = new DataView(b.buffer); v.forEach((x, i) => d.setFloat32(i * 4, x, true)); return b; };
const be32 = (v: number) => u8(v >>> 24, v >>> 16, v >>> 8, v);
const noise = (next: () => number, n: number) => Uint8Array.from({ length: n }, () => int(next, 256));

/** One to four mutations of a random kind (`jpeg-differential.test.ts`). */
function mutate(next: () => number, base: Uint8Array): Uint8Array {
  let out: Uint8Array = Uint8Array.from(base);
  for (let m = 0, count = 1 + int(next, 4); m < count; m++) {
    const kind = int(next, 5), at = int(next, out.length);
    if (kind === 0) { const c = Uint8Array.from(out); c[at] = int(next, 256); out = c; }
    else if (kind === 1) { const c = Uint8Array.from(out); c[at] = c[at]! ^ (1 << int(next, 8)); out = c; }
    else if (kind === 2) out = out.slice(0, Math.max(2, at));
    else if (kind === 3) {
      const marks: number[] = [];
      for (let i = 0; i + 1 < out.length; i++) if (out[i] === 0xff && out[i + 1] !== 0) marks.push(i);
      if (marks.length) { const c = Uint8Array.from(out); c[marks[int(next, marks.length)]! + 1] = pick(next, [0xc0, 0xc2, 0xc4, 0xda, 0xdb, 0xdd, 0xd0, 0xd9, 0xee, 0x01]); out = c; }
    } else {
      const len = 1 + int(next, 20), end = Math.min(out.length, at + len);
      out = next() < 0.5 ? cat(out.subarray(0, at), out.subarray(end)) : cat(out.subarray(0, end), out.subarray(at));
    }
  }
  return out;
}

// ---- JPEG: every scale ----------------------------------------------------------------------------------------------

function jpeg(name: string, bytes: Uint8Array, inSample: boolean, max = 1_000_000) {
  add({ kind: "jpeg", name, max, bytes: b64(bytes), out: [1, 2, 4, 8].map((d) => pic(decodeJpeg(bytes, max, d))) }, inSample);
}
const imageDir = `${ENGINE}/test/fixtures/images`;
const real = readdirSync(imageDir).filter((f) => f.endsWith(".jpg")).sort().map((f) => [f, new Uint8Array(readFileSync(join(imageDir, f)))] as const);
for (const [name, bytes] of real) jpeg(name, bytes, true);
const layouts = ["gray", "444", "420", "cmyk", "ycck"] as const;
for (let n = 0; n < 500; n++) {
  const next = random(n + 1);
  const w = 1 + int(next, 64), h = 1 + int(next, 64), layout = layouts[n % 5]!;
  const restart = n % 3 === 0 ? 1 + int(next, 5) : undefined, quality = [20, 50, 80, 95, 100][n % 5]!;
  jpeg(`made ${n}: ${w}x${h} ${layout} q${quality} r${restart}`, encodeJpeg(w, h, photoPixels(w, h, n + 1), { layout, quality, ...(restart ? { restart } : {}) }), n % 40 === 0);
}
const patterns: ((x: number, y: number) => number[])[] = [
  () => [128, 128, 128], () => [255, 255, 255], () => [0, 0, 0], () => [200, 40, 90], (x) => [x * 4, x * 4, x * 4], (_x, y) => [y * 5, 255 - y * 5, 128],
  (x) => (x % 2 ? [255, 255, 255] : [0, 0, 0]), (_x, y) => (y % 2 ? [255, 0, 0] : [0, 0, 255]), (x, y) => ((x + y) % 2 ? [255, 255, 255] : [0, 0, 0]),
  (x, y) => (((x >> 3) + (y >> 3)) % 2 ? [220, 220, 20] : [20, 20, 220]),
];
patterns.forEach((f, p) => {
  const px = new Uint8Array(61 * 45 * 4);
  for (let y = 0; y < 45; y++) for (let x = 0; x < 61; x++) px.set([...f(x, y), 255], (y * 61 + x) * 4);
  for (const layout of layouts) for (const quality of [1, 10, 50, 90, 100]) jpeg(`pattern ${p} ${layout} q${quality}`, encodeJpeg(61, 45, px, { layout, quality }), p % 3 === 0 && quality === 1);
});
const bases: (readonly [string, Uint8Array])[] = [
  ...layouts.map((layout, i) => [`made ${layout}`, encodeJpeg(37 + i, 29 + i, photoPixels(37 + i, 29 + i, 50 + i), { layout, quality: 85 })] as const),
  ["made restart", encodeJpeg(48, 40, photoPixels(48, 40, 77), { layout: "420", restart: 2 })],
  ...real.filter(([, b]) => b.length < 3000),
];
for (let n = 0; n < 5000; n++) {
  const next = random(n + 9001);
  const [name, base] = bases[n % bases.length]!;
  jpeg(`mutation ${n} of ${name}`, mutate(next, base), n % 100 === 0);
}

// ---- PNG, GIF, BMP ---------------------------------------------------------------------------------------------------

function image(name: string, bytes: Uint8Array, inSample: boolean, max = 1_000_000) {
  const gif = bytes[0] === 0x47 && bytes[1] === 0x49;
  const size = imageSize(bytes);
  add({ kind: "image", name, max, bytes: b64(bytes), out: pic(gif ? decodeGifFixed(bytes, max) : decodeImage(bytes, max)),
    size: size ? [size.w, size.h] : null, reduction: [reductionFor(bytes, 3, 2), reductionFor(bytes, 40, 40, { l: 0.25, t: 0, r: 0.25, b: 0.5 })] }, inSample);
}

const chunk = (type: string, data: Uint8Array, badCrc = false) => {
  const body = cat(Buffer.from(type, "latin1"), data);
  return cat(be32(data.length), body, be32(crc32(body) ^ (badCrc ? 1 : 0)));
};
const SIG = u8(137, 80, 78, 71, 13, 10, 26, 10);
function randomPng(next: () => number): Uint8Array {
  const ctype = pick(next, [0, 2, 3, 4, 6]), depth = pick(next, ctype === 0 ? [1, 2, 4, 8, 16] : ctype === 3 ? [1, 2, 4, 8] : [8, 16]);
  const w = 1 + int(next, 20), h = 1 + int(next, 20), interlace = int(next, 2);
  const channels = ({ 0: 1, 2: 3, 3: 1, 4: 2, 6: 4 } as Record<number, number>)[ctype]!;
  const passes = interlace ? [[0, 0, 8, 8], [4, 0, 8, 8], [0, 4, 4, 8], [2, 0, 4, 4], [0, 2, 2, 4], [1, 0, 2, 2], [0, 1, 1, 2]] : [[0, 0, 1, 1]];
  const rows: Uint8Array[] = [];
  for (const [x0, y0, dx, dy] of passes as number[][]) {
    const pw = Math.ceil((w - x0!) / dx!), ph = Math.ceil((h - y0!) / dy!);
    if (pw > 0) for (let y = 0; y < ph; y++) rows.push(u8(int(next, 6)), noise(next, Math.ceil((pw * channels * depth) / 8)));
  }
  const raw = cat(...rows), z = deflateSync(next() < 0.15 ? raw.subarray(0, int(next, raw.length + 1)) : raw, { level: int(next, 10) });
  const parts = [SIG, chunk("IHDR", cat(be32(w), be32(h), u8(depth, ctype, 0, 0, interlace)), next() < 0.1)];
  if (ctype === 3) parts.push(chunk("PLTE", noise(next, 3 * (1 + int(next, 1 << depth)))));
  if (next() < 0.4) parts.push(chunk("tRNS", ctype === 3 ? noise(next, int(next, 1 << depth)) : u8(0, int(next, 4), 0, int(next, 4), 0, int(next, 4))));
  if (next() < 0.5) parts.push(chunk("IDAT", z));
  else { const cut = int(next, z.length); parts.push(chunk("IDAT", z.subarray(0, cut)), chunk("IDAT", z.subarray(cut), true)); }
  if (next() < 0.9) parts.push(chunk("IEND", new Uint8Array(0)));
  return cat(...parts);
}

/** LZW in the plainest form that still grows the dictionary: greedy longest match. */
function lzwEncode(pixels: number[], minCode: number): Uint8Array {
  const clear = 1 << minCode, eoi = clear + 1;
  let size = minCode + 1, next = eoi + 1, acc = 0, bits = 0;
  const out: number[] = [], table = new Map<string, number>();
  const emit = (code: number) => { acc |= code << bits; bits += size; while (bits >= 8) { out.push(acc & 255); acc >>>= 8; bits -= 8; } };
  emit(clear);
  let run = "";
  for (const p of pixels) {
    const longer = run === "" ? `${p}` : `${run},${p}`;
    if (run === "" || table.has(longer)) { run = longer; continue; }
    emit(run.includes(",") ? table.get(run)! : Number(run));
    if (next < 4096) { table.set(longer, next); if (next === 1 << size && size < 12) size++; next++; }
    else { emit(clear); table.clear(); size = minCode + 1; next = eoi + 1; }
    run = `${p}`;
  }
  if (run !== "") emit(run.includes(",") ? table.get(run)! : Number(run));
  emit(eoi);
  if (bits > 0) out.push(acc & 255);
  return Uint8Array.from(out);
}
function randomGif(next: () => number, big: boolean): Uint8Array {
  const w = 1 + int(next, big ? 150 : 16), h = 1 + int(next, big ? 150 : 16), minCode = 2 + int(next, 7);
  const fw = 1 + int(next, w + 3), fh = 1 + int(next, h + 3), local = next() < 0.3, interlaced = next() < 0.3;
  const colours = 1 << int(next, 4);
  // Few colours and repeats make long dictionary runs
  const palette = 1 + int(next, Math.min(1 << minCode, 5));
  let last = 0;
  const pixels = Array.from({ length: fw * fh }, () => (next() < 0.6 ? last : (last = int(next, palette))));
  const data = lzwEncode(pixels, minCode), blocks: Uint8Array[] = [];
  for (let i = 0; i < data.length; i += 255) blocks.push(u8(Math.min(255, data.length - i)), data.subarray(i, i + 255));
  const bits = Math.max(1, Math.log2(colours)) - 1;
  const parts = [Uint8Array.from(Buffer.from("GIF89a")), u16(w, h), u8(0x80 | bits, 0, 0), noise(next, 3 * (1 << (bits + 1)))];
  if (next() < 0.4) parts.push(u8(0x21, 0xf9, 4, int(next, 2), 0, 0, int(next, palette), 0));
  parts.push(u8(0x2c), u16(int(next, 3), int(next, 3), fw, fh), u8((local ? 0x80 : 0) | (interlaced ? 0x40 : 0)));
  if (local) parts.push(noise(next, 6));
  parts.push(u8(minCode), ...blocks, u8(0), u8(0x3b));
  return cat(...parts);
}
function randomBmp(next: () => number): Uint8Array {
  const w = 1 + int(next, 12), h = 1 + int(next, 12), bpp = pick(next, [24, 32, 32, 8, 16]), comp = pick(next, [0, 0, 3, 1]);
  const stride = Math.ceil((w * bpp) / 32) * 4;
  const off = 54 + pick(next, [0, 0, 12]);
  return cat(u8(0x42, 0x4d), u32(0, 0, off, 40, w, next() < 0.3 ? -h : h), u16(1, bpp), u32(comp, 0, 0, 0, 0, 0), noise(next, off - 54 + Math.max(0, stride * h - (next() < 0.2 ? int(next, stride * h) : 0))));
}
let gifDiffers = 0;
for (let n = 0; n < 1500; n++) {
  const next = random(n + 20001);
  const png = randomPng(next), gif = randomGif(next, n % 25 === 0), bmp = randomBmp(next);
  image(`png ${n}`, png, n % 15 === 0);
  image(`gif ${n}`, gif, n % 25 !== 0 && n % 15 === 0);
  if (pic(decodeGif(gif, 1_000_000)) !== pic(decodeGifFixed(gif, 1_000_000))) gifDiffers++;
  image(`bmp ${n}`, bmp, n % 15 === 0);
  image(`damaged png ${n}`, mutate(next, png), n % 30 === 0);
  image(`damaged gif ${n}`, mutate(next, gif), n % 25 !== 0 && n % 30 === 0);
  image(`damaged bmp ${n}`, mutate(next, bmp), n % 30 === 0);
}
// Cases whose input pixels are recorded too, so the port can be held to the picture that was encoded
const source = photoPixels(45, 37, 3);
for (const layout of ["gray", "444", "420", "cmyk", "ycck"] as const) {
  for (const restart of [0, 1, 3]) {
    const bytes = encodeJpeg(45, 37, source, { layout, quality: 92, ...(restart ? { restart } : {}) });
    add({ kind: "jpeg", name: `photo ${layout} restart ${restart}`, max: 1_000_000, bytes: b64(bytes), ...(layout === "444" || layout === "420" ? { input: b64(source) } : {}), out: [1, 2, 4, 8].map((d) => pic(decodeJpeg(bytes, 1_000_000, d))) }, true);
  }
}
const exact = photoPixels(37, 29, 2);
add({ kind: "image", name: "photo png lossless", max: 1_000_000, bytes: b64(pngOf(37, 29, exact)), input: b64(exact), out: pic(decodeImage(pngOf(37, 29, exact))) }, true);
image("photo png", pngOf(61, 43, photoPixels(61, 43, 3)), true);
image("photo png alpha", pngOf(33, 21, photoPixels(33, 21, 4), true), true);
image("over budget", pngOf(20, 10, photoPixels(20, 10, 1)), true, 199);
image("within budget", pngOf(20, 10, photoPixels(20, 10, 1)), true, 200);
for (const [name, bytes] of real) image(`size of ${name}`, bytes, false);

// ---- metafiles -------------------------------------------------------------------------------------------------------

const num = (v: number) => String(v);
const rgba = (c: number[]) => c.join(",");
/** Lines that pin every field of the picture and of its scene items. */
function describe(bytes: Uint8Array): string[] | null {
  const p = parseMetafile(bytes);
  if (!p) return null;
  const lines = [`size ${num(p.width)} ${num(p.height)}`];
  for (const i of p.items) {
    if (i.kind === "path") lines.push(`path ${i.d}|${i.fill ? rgba(i.fill) : "-"}|${i.stroke ? `${rgba(i.stroke.color)}/${num(i.stroke.width)}` : "-"}|${i.evenOdd}`);
    else if (i.kind === "bitmap") lines.push(`bitmap ${i.rect.map(num).join(" ")} ${i.width}x${i.height}:${sha(i.rgba)}`);
    else lines.push(`text ${JSON.stringify(i.text.toWellFormed())} ${[i.x, i.y, i.size].map(num).join(" ")} ${i.cell} ${JSON.stringify(i.font.toWellFormed())} ${i.bold} ${i.italic} ${rgba(i.color)} ${num(i.angle)} ${i.halign} ${i.valign}`);
  }
  for (const s of metafileItems(p, { x: 10, y: 20, w: 300, h: 200 }) as any[]) {
    if (s.type === "path") lines.push(`item path ${s.d}|${s.fill ?? "-"}|${s.stroke ?? "-"}|${s.strokeWidth === undefined ? "-" : num(s.strokeWidth)}`);
    else if (s.type === "image") lines.push(`item image ${[s.x, s.y, s.w, s.h].map(num).join(" ")} ${s.mime}`);
    else lines.push(`item text ${num(s.x)} ${num(s.y)} ${JSON.stringify(s.text.toWellFormed())} ${JSON.stringify(s.font.family.toWellFormed())} ${num(s.font.size)} ${s.font.bold} ${s.font.italic} ${s.color} ${num(s.width)} ${s.anchor ?? "-"} ${s.rotate === undefined ? "-" : num(s.rotate)} ${s.origin ? `${num(s.origin.x)},${num(s.origin.y)}` : "-"}`);
  }
  return lines;
}
function metafile(name: string, bytes: Uint8Array, inSample: boolean) {
  add({ kind: "metafile", name, bytes: b64(bytes), out: describe(bytes) }, inSample);
}

const coord = (next: () => number) => (next() < 0.04 ? pick(next, [0, -1, 2147483647, -2147483648, 100000]) : int(next, 1200) - 100);
const colour = (next: () => number) => u32(pick(next, [0, 0xffffff, 0xff, 0xff00, 0xff0000, int(next, 0x1000000)]));
const coords = (next: () => number, n: number) => u32(...Array.from({ length: n }, () => coord(next)));
const shorts = (next: () => number, n: number) => u16(...Array.from({ length: n }, () => coord(next)));
const rop = (next: () => number) => pick(next, [0x00cc0020, 0x00f00021, 0x42, 0x00ff0062, 0x008800c6, 0x00ee0086, 0x00660046, 0]);
function randomDib(next: () => number): { info: Uint8Array; bits: Uint8Array } {
  const w = 1 + int(next, 9), h = 1 + int(next, 9), bpp = pick(next, [1, 4, 8, 16, 24, 32]), comp = next() < 0.2 && bpp >= 16 ? 3 : next() < 0.05 ? 1 : 0;
  const used = next() < 0.3 ? int(next, 6) : 0;
  const colours = bpp <= 8 ? (used ? Math.min(used, 1 << bpp) : 1 << bpp) : Math.min(used, 256);
  const masks = comp === 3 ? u32(0xf800, 0x07e0, 0x001f) : new Uint8Array(0);
  const info = cat(u32(40, w, next() < 0.3 ? -h : h), u16(1, bpp), u32(comp, 0, 0, 0, used, 0), masks, noise(next, colours * 4));
  const stride = Math.ceil((w * bpp) / 32) * 4;
  // Mostly black and white, so the raster operations that drop them have something to drop
  const bits = next() < 0.3 ? Uint8Array.from({ length: stride * h }, () => pick(next, [0, 255])) : noise(next, Math.max(0, stride * h - (next() < 0.05 ? 1 : 0)));
  return { info, bits };
}
const emr = (type: number, ...payload: Uint8Array[]) => { const body = cat(...payload), pad = (4 - (body.length % 4)) % 4; return cat(u32(type, 8 + body.length + pad), body, new Uint8Array(pad)); };
const EMF_PLAIN = [9, 10, 11, 12, 17, 19, 20, 22, 24, 27, 33, 34, 35, 36, 54, 59, 60, 61, 62, 63, 64, 37, 40];
function emfRecord(next: () => number): Uint8Array {
  const group = int(next, 12);
  if (group === 0) return emr(pick(next, [42, 43]), coords(next, 4));
  if (group === 1) return next() < 0.3 ? emr(44, coords(next, 4), u32(int(next, 400) - 100, int(next, 400) - 100)) : emr(pick(next, [45, 46, 47]), coords(next, 8));
  if (group === 2) {
    const wide = next() < 0.5, type = wide ? pick(next, [4, 3, 6, 2, 5]) : pick(next, [87, 86, 89, 85, 88]), n = int(next, 9);
    return emr(type, coords(next, 4), u32(next() < 0.04 ? 3_000_000 : n), wide ? coords(next, n * 2) : shorts(next, n * 2));
  }
  if (group === 3) {
    const wide = next() < 0.5, counts = Array.from({ length: int(next, 4) }, () => int(next, 5)), total = counts.reduce((a, b) => a + b, 0);
    return emr(wide ? pick(next, [7, 8]) : pick(next, [90, 91]), coords(next, 4), u32(counts.length, total, ...counts), wide ? coords(next, total * 2) : shorts(next, total * 2));
  }
  if (group === 4) {
    const which = int(next, 4);
    if (which === 0) return emr(38, u32(int(next, 6), pick(next, [0, 0, 1, 5, 6])), u32(int(next, 60), 0), colour(next));
    if (which === 1) return emr(95, u32(int(next, 6), 0, 0, 0, 0, pick(next, [0, 0x10000, 5]), int(next, 40), pick(next, [0, 1])), colour(next), u32(0, 0));
    if (which === 2) return emr(39, u32(int(next, 6), pick(next, [0, 0, 1, 2])), colour(next), u32(0));
    const face = Buffer.from(pick(next, ["Arial", "  Times  ", "", "Courier New", "x"]), "utf16le");
    return emr(82, u32(int(next, 6), int(next, 100) - 50, 0, int(next, 7200) - 3600, 0, pick(next, [0, 400, 700])), u8(int(next, 2), 0, 0, 0, 0, 0, 0, 0), cat(face, new Uint8Array(64 - face.length)));
  }
  if (group === 5) return emr(37, u32(next() < 0.4 ? 0x80000000 + int(next, 21) : int(next, 6)));
  if (group === 6) {
    const text = Buffer.from(pick(next, ["Hi", "a b\0\0", "Zoë 漢字", "", "x".repeat(9)]), "utf16le");
    return emr(84, coords(next, 4), u32(1), f32(1, 1), coords(next, 2), u32(text.length / 2, 76, pick(next, [0, 0, 0, 0x10])), coords(next, 4), u32(0), text);
  }
  if (group === 7) {
    const { info, bits } = randomDib(next), type = pick(next, [76, 77, 80, 81, 114]), r = rop(next);
    const src = () => [int(next, 5) - 1, int(next, 5) - 1, int(next, 8), int(next, 8)];
    const blt = (head: number, parts: (o: number) => Uint8Array[]) => { const o = head; return emr(type, ...parts(o), info, bits); };
    if (type === 81) return blt(80, (o) => [coords(next, 4), coords(next, 2), u32(...src()), u32(o, info.length, o + info.length, bits.length, 0, r), coords(next, 2)]);
    if (type === 80) return blt(76, (o) => [coords(next, 4), coords(next, 2), u32(...src()), u32(o, info.length, o + info.length, bits.length, 0, int(next, 3), 8)]);
    // BITBLT family: dest x/y/w/h, rop, source x/y, transform, background, usage, bmi, bits, source size
    const o = type === 76 ? 100 : 108;
    const alpha = type === 114 ? u32((int(next, 2) << 24) | (pick(next, [255, 128, 0]) << 16)) : u32(r);
    const tail = type === 76 ? [] : [u32(int(next, 8), int(next, 8))];
    return emr(type, coords(next, 4), coords(next, 2), coords(next, 2), alpha, u32(int(next, 4) - 1, int(next, 4) - 1), f32(1, 0, 0, 1, 0, 0), u32(0, 0, o, info.length, o + info.length, bits.length), ...tail, info, bits);
  }
  if (group === 8) return emr(pick(next, [35, 36]), f32(...Array.from({ length: 6 }, () => pick(next, [1, 0, -1, 0.5, 2, 30, Infinity]))), u32(int(next, 6)));
  if (group === 9) return emr(pick(next, [34]), u32(int(next, 5) - 3));
  if (group === 10) return emr(pick(next, EMF_PLAIN), coords(next, 2));
  if (group === 11 && next() < 0.3) return emr(int(next, 130), noise(next, int(next, 25) * 4));
  return emr(pick(next, EMF_PLAIN), u32(int(next, 15)), coords(next, int(next, 3)));
}
function randomEmf(next: () => number): Uint8Array {
  const frame = next() < 0.8 ? [0, 0, 10000, 10000] : [coord(next), coord(next), coord(next), coord(next)];
  const device = next() < 0.85 ? [1000, 1000, 100, 100] : [pick(next, [0, 1920]), 1080, pick(next, [0, 508]), 286];
  const bounds = next() < 0.8 ? [0, 0, 1000, 1000] : [coord(next), coord(next), coord(next), coord(next)];
  const header = cat(u32(1, 88, ...bounds, ...frame, 0x464d4520, 0x10000, 0, 0), u16(4, 0), u32(0, 0, 0, ...device));
  const records = Array.from({ length: 1 + int(next, 40) }, () => emfRecord(next));
  return cat(header, ...records, emr(14, u32(0, 0, 20)));
}

const rec = (func: number, ...params: Uint8Array[]) => { const b = cat(...params); return cat(u32(3 + (b.length >> 1)), u16(func), b); };
function wmfRecord(next: () => number): Uint8Array {
  const group = int(next, 9), small = () => int(next, 6);
  if (group === 0) return rec(pick(next, [0x041b, 0x0418]), shorts(next, 4));
  if (group === 1) return next() < 0.3 ? rec(0x061c, shorts(next, 6)) : rec(pick(next, [0x0817, 0x081a, 0x0830]), shorts(next, 8));
  if (group === 2) {
    if (next() < 0.6) { const n = int(next, 7); return rec(pick(next, [0x0325, 0x0324]), u16(n), shorts(next, n * 2)); }
    const counts = Array.from({ length: int(next, 4) }, () => int(next, 5));
    return rec(0x0538, u16(counts.length, ...counts), shorts(next, counts.reduce((a, b) => a + b, 0) * 2));
  }
  if (group === 3) {
    const which = int(next, 4);
    if (which === 0) return rec(0x02fa, u16(pick(next, [0, 0, 1, 5]), int(next, 60), 0), colour(next));
    if (which === 1) return rec(0x02fc, u16(pick(next, [0, 0, 1, 2])), colour(next), u16(0));
    return rec(pick(next, [0x02fb, 0x00f7, 0x01f9, 0x0142, 0x06ff]), shorts(next, 4));
  }
  if (group === 4) return rec(pick(next, [0x012d, 0x012d, 0x01f0]), u16(next() < 0.4 ? 0x8000 + int(next, 21) : small()));
  if (group === 5) {
    const { info, bits } = randomDib(next), dib = cat(info, bits), r = rop(next), which = int(next, 3);
    const nums = () => u16(int(next, 8), int(next, 8), int(next, 5) - 1, int(next, 5) - 1);
    if (which === 0) return rec(0x0f43, u32(r), u16(0), nums(), shorts(next, 4), dib);
    if (next() < 0.25) return which === 1 ? rec(0x0b41, u32(r), nums(), u16(0), shorts(next, 4)) : rec(0x0940, u32(r), u16(0, 0, 0), shorts(next, 4));
    return which === 1 ? rec(0x0b41, u32(r), nums(), shorts(next, 4), dib) : rec(0x0940, u32(r), u16(int(next, 4) - 1, int(next, 4) - 1), shorts(next, 4), dib);
  }
  if (group === 6) return rec(pick(next, [0x020b, 0x020c, 0x020d, 0x020e, 0x0214, 0x0213]), shorts(next, 2));
  if (group === 7) return rec(pick(next, [0x0103, 0x0106, 0x0104]), u16(int(next, 14)));
  if (next() < 0.7) return rec(pick(next, [0x001e, 0x0127]), u16(int(next, 5) - 3));
  return rec(int(next, 0x1000), noise(next, int(next, 10) * 2));
}
function randomWmf(next: () => number): Uint8Array {
  const bounds = next() < 0.8 ? [0, 0, 1000, 1000] : [coord(next), coord(next), coord(next), coord(next)];
  const placeable = next() < 0.6 ? cat(u32(0x9ac6cdd7), u16(0, ...bounds, pick(next, [1000, 0, 96])), u32(0), u16(0)) : new Uint8Array(0);
  const header = cat(u16(1, 9, 0x300), u32(0), u16(8), u32(0), u16(0));
  const window = next() < 0.6 ? [rec(0x0103, u16(8)), rec(0x020c, u16(1000, 1000))] : [];
  const records = Array.from({ length: 1 + int(next, 40) }, () => wmfRecord(next));
  return cat(placeable, header, ...window, ...records, rec(0));
}

metafile("sample emf", sampleEmf(), true);
metafile("sample wmf", sampleWmf(), true);
metafile("zeros", new Uint8Array(40), true);
metafile("cut emf", sampleEmf().subarray(0, 90), true);
for (let n = 0; n < 6000; n++) {
  const next = random(n + 40001);
  const emf = randomEmf(next), wmf = randomWmf(next);
  metafile(`emf ${n}`, emf, n % 150 === 0);
  metafile(`wmf ${n}`, wmf, n % 150 === 0);
  if (n % 3 === 0) {
    metafile(`damaged emf ${n}`, mutate(next, emf), n % 300 === 0);
    metafile(`damaged wmf ${n}`, mutate(next, wmf), n % 300 === 0);
  }
}

writeFileSync(outSample, sample.join("\n") + "\n");
if (outFull) writeFileSync(outFull, full.join("\n") + "\n");
console.log(`sample ${sample.length} cases, full ${full.length} cases; gif files v1.0 draws differently: ${gifDiffers} of 1500`);
