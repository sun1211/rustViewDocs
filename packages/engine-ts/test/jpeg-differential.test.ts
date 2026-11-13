// [F-PERF-10] The faster JPEG decoder gives exactly the bytes of the decoder it replaced, on valid and on damaged files. The old
// decoder is kept verbatim in fixtures/jpeg-reference.ts; every picture here is decoded by both and the outputs must be equal,
// or both must give `undefined`. A decoder that is faster and different is a decoder that changes how every photo looks.
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { decodeJpeg } from "../src/image/jpeg.js";
import { encodeJpeg, type JpegOptions } from "./fixtures/jpeg-encoder.js";
import { decodeJpegReference } from "./fixtures/jpeg-reference.js";
import { photoPixels } from "./fixtures/photos.js";

/** Byte equality at native speed (a deep `toEqual` over large arrays is far too slow for thousands of cases). */
const sameBytes = (a: Uint8Array, b: Uint8Array): boolean => a.length === b.length && Buffer.compare(Buffer.from(a.buffer, a.byteOffset, a.length), Buffer.from(b.buffer, b.byteOffset, b.length)) === 0;

/** Deterministic pseudo-random numbers (a xorshift), so a failing case can be rerun by its number. */
function random(seed: number): () => number {
  let s = (seed * 2654435761) >>> 0 || 1;
  // Warm up: the first outputs of a xorshift from a small seed are poorly mixed
  for (let i = 0; i < 4; i++) { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; }
  return () => { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; return s / 4294967296; };
}

/** Both decoders on the same bytes: equal pictures (size and every byte), or both undefined. Returns whether it decoded. */
function agree(bytes: Uint8Array, label: string, maxPixels = 1_000_000): boolean {
  const want = decodeJpegReference(bytes, maxPixels), got = decodeJpeg(bytes, maxPixels);
  // 1. Both refuse, or both accept: a difference here is already a different decoder
  expect(got === undefined, `${label}: one decoder refused and the other did not`).toBe(want === undefined);
  if (!want || !got) return false;
  // 2. The same size and, byte for byte, the same pixels (only a mismatch pays for the readable diff)
  expect([got.width, got.height], label).toEqual([want.width, want.height]);
  if (!sameBytes(got.rgba, want.rgba)) expect(got.rgba, label).toEqual(want.rgba);
  return true;
}

describe("JPEG decoder equals the reference decoder", () => {
  const images = join(dirname(fileURLToPath(import.meta.url)), "fixtures/images");
  const real = readdirSync(images).filter((f) => f.endsWith(".jpg")).map((f) => [f, new Uint8Array(readFileSync(join(images, f)))] as const);

  it("[F-PERF-10] every committed real JPEG (progressive, restarts, 4:2:2, grey, Apple's encoder) decodes to the same bytes", () => {
    // These are the files the test encoder cannot make: progressive scans, tables from the libjpeg optimiser, odd sampling
    expect(real.length).toBeGreaterThanOrEqual(9);
    for (const [name, bytes] of real) expect(agree(bytes, name), name).toBe(true);
  });

  it("[F-PERF-10] 500 encoder-made JPEGs of random sizes, layouts and restart intervals decode to the same bytes", () => {
    // Every colour layout in turn; a third of the cases carry restart markers
    const layouts: readonly NonNullable<JpegOptions["layout"]>[] = ["gray", "444", "420", "cmyk", "ycck"];
    for (let n = 0; n < 500; n++) {
      const next = random(n + 1);
      // 1 to 64 pixels a side: below, on and above the 8 and 16 pixel block edges
      const w = 1 + Math.floor(next() * 64), h = 1 + Math.floor(next() * 64);
      const layout = layouts[n % layouts.length]!;
      const restart = n % 3 === 0 ? 1 + Math.floor(next() * 5) : undefined;
      const quality = [20, 50, 80, 95, 100][n % 5]!;
      // Encode, then decode with both decoders and compare
      const bytes = encodeJpeg(w, h, photoPixels(w, h, n + 1), { layout, quality, ...(restart ? { restart } : {}) });
      expect(agree(bytes, `case ${n}: ${w}x${h} ${layout} q${quality} restart ${restart}`), `case ${n}`).toBe(true);
    }
  });

  it("[F-PERF-10] flat, gradient, stripe and checkerboard pictures at every quality decode to the same bytes", () => {
    // These drive the shortcuts on purpose: flat blocks (DC only), single live rows and columns, and the highest frequencies
    const make = (w: number, h: number, f: (x: number, y: number) => readonly [number, number, number]): Uint8Array => {
      // One opaque pixel per (x, y) from the picture's function
      const px = new Uint8Array(w * h * 4);
      for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const [r, g, b] = f(x, y); px.set([r, g, b, 255], (y * w + x) * 4); }
      return px;
    };
    const pictures: readonly (readonly [string, (x: number, y: number) => readonly [number, number, number]])[] = [
      ["flat grey", () => [128, 128, 128]], ["flat white", () => [255, 255, 255]], ["flat black", () => [0, 0, 0]], ["flat colour", () => [200, 40, 90]],
      ["horizontal ramp", (x) => [x * 4, x * 4, x * 4]], ["vertical ramp", (_x, y) => [y * 5, 255 - y * 5, 128]],
      ["vertical stripes", (x) => (x % 2 ? [255, 255, 255] : [0, 0, 0])], ["horizontal stripes", (_x, y) => (y % 2 ? [255, 0, 0] : [0, 0, 255])],
      ["checkerboard", (x, y) => ((x + y) % 2 ? [255, 255, 255] : [0, 0, 0])], ["8 px blocks", (x, y) => (((x >> 3) + (y >> 3)) % 2 ? [220, 220, 20] : [20, 20, 220])],
    ];
    for (const [name, f] of pictures) {
      // An odd size, so the last blocks of each row and column are partial, then every layout at every quality
      const px = make(61, 45, f);
      for (const layout of ["gray", "444", "420", "cmyk", "ycck"] as const) {
        for (const quality of [1, 10, 50, 90, 100]) expect(agree(encodeJpeg(61, 45, px, { layout, quality }), `${name} ${layout} q${quality}`), name).toBe(true);
      }
    }
  });

  it("[F-PERF-10] 5,000 damaged JPEGs (flipped bytes, truncations, damaged markers, cut and doubled segments) give the same answer", () => {
    // Bases: small and medium encoder-made files of every layout and the real files that are small enough to mutate quickly
    const bases: (readonly [string, Uint8Array])[] = [
      ...(["gray", "444", "420", "cmyk", "ycck"] as const).map((layout, i) => [`made ${layout}`, encodeJpeg(37 + i, 29 + i, photoPixels(37 + i, 29 + i, 50 + i), { layout, quality: 85 })] as const),
      ["made restart", encodeJpeg(48, 40, photoPixels(48, 40, 77), { layout: "420", restart: 2 })],
      ...real.filter(([, b]) => b.length < 3000),
    ];
    let decoded = 0;
    for (let n = 0; n < 5000; n++) {
      const next = random(n + 9001);
      const [name, base] = bases[n % bases.length]!;
      const bytes = Uint8Array.from(base);
      // One to four mutations of a random kind
      let out: Uint8Array = bytes;
      for (let m = 0, count = 1 + Math.floor(next() * 4); m < count; m++) {
        const kind = Math.floor(next() * 5), at = Math.floor(next() * out.length);
        if (kind === 0) { const c = Uint8Array.from(out); c[at] = Math.floor(next() * 256); out = c; }
        else if (kind === 1) { const c = Uint8Array.from(out); c[at] = c[at]! ^ (1 << Math.floor(next() * 8)); out = c; }
        else if (kind === 2) out = out.slice(0, Math.max(2, at));
        else if (kind === 3) {
          // Damage a marker: pick a 0xFF in the file and turn the byte after it into another marker code
          const marks: number[] = [];
          for (let i = 0; i + 1 < out.length; i++) if (out[i] === 0xff && out[i + 1] !== 0) marks.push(i);
          if (marks.length) { const c = Uint8Array.from(out); c[marks[Math.floor(next() * marks.length)]! + 1] = [0xc0, 0xc2, 0xc4, 0xda, 0xdb, 0xdd, 0xd0, 0xd9, 0xee, 0x01][Math.floor(next() * 10)]!; out = c; }
        } else {
          // Cut a stretch out of the file, or double it
          const len = 1 + Math.floor(next() * 20), end = Math.min(out.length, at + len);
          out = next() < 0.5 ? Uint8Array.from([...out.subarray(0, at), ...out.subarray(end)]) : Uint8Array.from([...out.subarray(0, end), ...out.subarray(at)]);
        }
      }
      if (agree(out, `mutation ${n} of ${name}`)) decoded++;
    }
    // A test that only ever sees refusals proves nothing: a good share of the damaged files must still decode (best effort)
    expect(decoded).toBeGreaterThan(1500);
  }, 120_000);

  it("[F-PERF-10] pictures at and above the pixel budget are refused by both decoders", () => {
    // The budget is checked before any allocation: a 1x1 budget refuses everything, a large one accepts
    const jpg = encodeJpeg(20, 20, photoPixels(20, 20, 3), { layout: "420" });
    expect(decodeJpeg(jpg, 399)).toBeUndefined();
    expect(decodeJpegReference(jpg, 399)).toBeUndefined();
    expect(decodeJpeg(jpg, 400)?.width).toBe(20);
  });
});
