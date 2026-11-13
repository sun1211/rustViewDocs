// [F-PERF-24] JPEG pictures drawn small are decoded at 1/2, 1/4 or 1/8 of their size (performance round 3, N-6b, decision D-1 b).
// The reduced decode is not byte-identical to "decode in full, then box-reduce" (it is the same filter applied inside the transform,
// with the rounding in a different place), so these tests hold it to the tolerance the owner agreed: a largest channel difference of
// 8 and a mean of 1 against today's output on the photo fixtures. Denominator 1 stays byte-identical to the reference decoder.
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import type { Bitmap } from "@viewdocs/core";
import { createTsEngine } from "../src/index.js";
import { decodeImage, reductionFor, reductionOf } from "../src/image/decode.js";
import { decodeJpeg, type JpegScale } from "../src/image/jpeg.js";
import { ImageCache } from "../src/scene/render-scene.js";
import { encodeJpeg } from "./fixtures/jpeg-encoder.js";
import { decodeJpegReference } from "./fixtures/jpeg-reference.js";
import { buildPdf } from "./fixtures/pdf.js";
import { photoDeck, photoDocx, photoJpeg, photoPixels, photoPng, scanPdf } from "./fixtures/photos.js";
import { LIMITS, PACK } from "./helpers.js";

/** The tolerance of decision D-1 (b): the largest difference in any colour channel, and the mean over the compared pixels. */
const MAX_DIFF = 8, MEAN_DIFF = 1;

/** Byte equality at native speed (a deep `toEqual` over large arrays is far too slow). */
const sameBytes = (a: Uint8Array, b: Uint8Array): boolean => a.length === b.length && Buffer.compare(Buffer.from(a.buffer, a.byteOffset, a.length), Buffer.from(b.buffer, b.byteOffset, b.length)) === 0;

/** The full decode averaged over d × d blocks (the box reduction): the picture the reduced decode stands in for. */
function boxReduced(rgba: Uint8Array, w: number, h: number, d: number): { readonly w: number; readonly h: number; readonly rgba: Uint8Array } {
  // 1. The reduced size is rounded up: a partial block at the right or bottom edge is a pixel too
  const ow = Math.ceil(w / d), oh = Math.ceil(h / d), out = new Uint8Array(ow * oh * 4);
  // 2. Each output pixel is the mean of the source pixels of its block that are inside the picture
  for (let y = 0; y < oh; y++) for (let x = 0; x < ow; x++) {
    const sum = [0, 0, 0];
    let n = 0;
    for (let j = 0; j < d; j++) for (let i = 0; i < d; i++) {
      const sx = x * d + i, sy = y * d + j;
      if (sx >= w || sy >= h) continue;
      const o = (sy * w + sx) * 4;
      sum[0]! += rgba[o]!; sum[1]! += rgba[o + 1]!; sum[2]! += rgba[o + 2]!; n++;
    }
    const o = (y * ow + x) * 4;
    out[o] = Math.round(sum[0]! / n); out[o + 1] = Math.round(sum[1]! / n); out[o + 2] = Math.round(sum[2]! / n); out[o + 3] = 255;
  }
  return { w: ow, h: oh, rgba: out };
}

/** Largest and mean channel difference of two equally sized RGBA buffers over the pixels `use` accepts (alpha is not compared). */
function diff(a: Uint8Array, b: Uint8Array, width: number, use: (x: number, y: number) => boolean = () => true): { readonly max: number; readonly mean: number; readonly n: number } {
  let max = 0, sum = 0, n = 0;
  for (let i = 0; i < a.length; i += 4) {
    // 1. Only the accepted pixels count
    if (!use((i / 4) % width, Math.floor(i / 4 / width))) continue;
    // 2. Red, green and blue each add one difference to the largest and to the sum
    for (let k = 0; k < 3; k++) { const e = Math.abs(a[i + k]! - b[i + k]!); if (e > max) max = e; sum += e; n++; }
  }
  // 3. An empty selection has a mean of zero (the caller checks `n`)
  return { max, mean: n === 0 ? 0 : sum / n, n };
}

const DENOMS: readonly JpegScale[] = [2, 4, 8];
const images = join(dirname(fileURLToPath(import.meta.url)), "fixtures/images");
const real = readdirSync(images).filter((f) => f.endsWith(".jpg")).map((f) => [f, new Uint8Array(readFileSync(join(images, f)))] as const);

describe("the reduced JPEG decoder", () => {
  it("[F-PERF-24] denominator 1 is the exact full decode: the reference decoder's bytes on every real JPEG and on encoder-made ones", () => {
    // 1. Real files (progressive, restarts, 4:2:2, grey, Apple's encoder)
    for (const [name, bytes] of real) {
      const want = decodeJpegReference(bytes, 1_000_000), got = decodeJpeg(bytes, 1_000_000, 1);
      expect(got === undefined, name).toBe(want === undefined);
      if (want && got) { expect([got.width, got.height], name).toEqual([want.width, want.height]); expect(sameBytes(got.rgba, want.rgba), name).toBe(true); }
    }
    // 2. Encoder-made files in every layout
    for (const layout of ["gray", "444", "420", "cmyk", "ycck"] as const) {
      const bytes = encodeJpeg(61, 43, photoPixels(61, 43, 5), { layout, quality: 80 });
      expect(sameBytes(decodeJpeg(bytes, 1_000_000, 1)!.rgba, decodeJpegReference(bytes, 1_000_000)!.rgba), layout).toBe(true);
    }
  });

  it("[F-PERF-24] at 1/2, 1/4 and 1/8 the picture is ceil(size / d) and its interior is within the agreed tolerance of the box-reduced full decode", () => {
    // Real files and encoder-made photos in the layouts that carry colour; the last reduced row and column are left out of the
    // comparison because the box reduction there averages only the pixels inside the picture while the transform sees the whole block
    const cases: (readonly [string, Uint8Array])[] = [...real];
    for (const layout of ["gray", "444", "420"] as const) for (const quality of [60, 92]) cases.push([`encoded ${layout} q${quality}`, encodeJpeg(301, 203, photoPixels(301, 203, 7), { layout, quality })]);
    let compared = 0;
    for (const [name, bytes] of cases) {
      const full = decodeJpeg(bytes, 100_000_000, 1);
      if (!full) continue;
      for (const d of DENOMS) {
        const got = decodeJpeg(bytes, 100_000_000, d)!;
        // 1. The size is the full size divided by d, rounded up
        expect([got.width, got.height], `${name} 1/${d}`).toEqual([Math.ceil(full.width / d), Math.ceil(full.height / d)]);
        // 2. The interior (whole blocks inside the picture) matches the box reduction within the tolerance
        const ref = boxReduced(full.rgba, full.width, full.height, d);
        const innerW = Math.floor(full.width / d), innerH = Math.floor(full.height / d);
        const e = diff(got.rgba, ref.rgba, got.width, (x, y) => x < innerW - 1 && y < innerH - 1);
        // A picture too small to have an interior at this size has nothing to compare
        if (e.n === 0) continue;
        compared++;
        expect(e.max, `${name} 1/${d} largest channel difference`).toBeLessThanOrEqual(MAX_DIFF);
        expect(e.mean, `${name} 1/${d} mean channel difference`).toBeLessThanOrEqual(MEAN_DIFF);
      }
    }
    // The loop must have compared real pictures, not skipped them all
    expect(compared).toBeGreaterThanOrEqual(30);
  });

  it("[F-PERF-24] the pixel budget is checked against the full size, whatever the reduction", () => {
    // 200 × 100 = 20,000 pixels: a budget under that refuses the picture at every denominator, a budget of it accepts them all
    const bytes = photoJpeg(200, 100, 3);
    for (const d of [1, ...DENOMS] as const) {
      expect(decodeJpeg(bytes, 19_999, d), `1/${d} over the budget`).toBeUndefined();
      expect(decodeJpeg(bytes, 20_000, d), `1/${d} within the budget`).toBeDefined();
    }
  });

  it("[F-PERF-24] damaged files never throw at any reduction, and a picture that decodes has the size the full decode would give", () => {
    // Truncated at many points, and bytes flipped at pseudo-random places: the decoder answers a picture or undefined, never an exception
    const good = photoJpeg(90, 70, 9);
    let state = 12345;
    const next = (): number => { state = (Math.imul(state, 1103515245) + 12345) >>> 0; return state / 4294967296; };
    for (let n = 0; n < 120; n++) {
      const bytes = n < 40 ? good.slice(0, Math.floor((good.length * (n + 1)) / 41)) : Uint8Array.from(good, (v, i) => (i > 20 && next() < 0.002 ? (v ^ 0xff) : v));
      for (const d of DENOMS) {
        const full = decodeJpeg(bytes, 1_000_000, 1), reduced = decodeJpeg(bytes, 1_000_000, d);
        // Both refuse or both give a picture; a picture is d times smaller in each direction
        expect(reduced === undefined, `case ${n} 1/${d}`).toBe(full === undefined);
        if (full && reduced) expect([reduced.width, reduced.height]).toEqual([Math.ceil(full.width / d), Math.ceil(full.height / d)]);
      }
    }
  });

  it("[F-PERF-24] other formats ignore the reduction: a PNG decodes in full whatever is asked", () => {
    const png = photoPng(40, 30, 2);
    expect(decodeImage(png, undefined, 8)?.width).toBe(40);
  });
});

describe("choosing the reduction", () => {
  const jpg = (w: number, h: number): Uint8Array => photoJpeg(w, h, 1);

  it("[F-PERF-24] it is the largest of 8, 4 and 2 that divides the painter's block size floor(f) on both axes, only from a block of 8 up, else 1", () => {
    // Source pixels per device pixel f: the painter averages blocks of floor(f); a decode at 1/d gives the same block size only when d
    // divides it, so 9, 11, 13 and the like are not reduced (a 16-pixel block instead of a 17-pixel one is a different filter). Page-sized
    // draws (a block under 8) are never reduced: zooming a page would decode its picture again at every new divisor
    const table: readonly (readonly [number, JpegScale])[] = [
      [1, 1], [1.99, 1], [2, 1], [4, 1], [6, 1], [7.99, 1], [8, 8], [8.99, 8], [9, 1], [10, 2], [11, 1], [12, 4], [13, 1], [14, 2], [16, 8], [17, 1], [24, 8], [50, 2],
    ];
    for (const [f, d] of table) expect(reductionOf(f), `${f} source pixels per device pixel`).toBe(d);
    // Both axes must allow it: blocks of 8 and 3 have no common divisor; 8 and 16 share 8; 12 and 20 share 4; 4 and 16 are page-sized on one axis
    expect(reductionOf(8, 3)).toBe(1);
    expect(reductionOf(8, 16)).toBe(8);
    expect(reductionOf(12, 20)).toBe(4);
    expect(reductionOf(4, 16)).toBe(1);
    const b = jpg(800, 600);
    // 800 × 600 into 100 × 75 is 8 per pixel on both axes; into 50 × 37.5, 16; into 80 × 60, 10; into 100 × 150 the vertical axis is page-sized
    expect(reductionFor(b, 100, 75)).toBe(8);
    expect(reductionFor(b, 50, 37.5)).toBe(8);
    expect(reductionFor(b, 80, 60)).toBe(2);
    expect(reductionFor(b, 100, 150)).toBe(1);
    expect(reductionFor(b, 800, 600)).toBe(1);
  });

  it("[F-PERF-24] a crop counts only the part of the picture that shows, and what cannot be sized or is not a JPEG is not reduced", () => {
    const b = jpg(800, 600);
    // Into 40 × 30: 20 source pixels per device pixel on both axes (4); with half of the width cropped away, 400 pixels show across 40 (10
    // on that axis, 20 on the other), so only 2 divides both
    expect(reductionFor(b, 40, 30)).toBe(4);
    expect(reductionFor(b, 40, 30, { l: 0.25, t: 0, r: 0.25, b: 0 })).toBe(2);
    // PNG, GIF-like and garbage are never reduced; a zero or negative device size is not either
    expect(reductionFor(photoPng(800, 600, 1), 10, 10)).toBe(1);
    expect(reductionFor(new Uint8Array([0xff, 0xd8, 0xff]), 10, 10)).toBe(1);
    expect(reductionFor(b, 0, 10)).toBe(1);
    expect(reductionFor(b, 10, -1)).toBe(1);
  });
});

describe("the picture cache keeps a copy per reduction", () => {
  it("[F-PERF-24] a reduced copy is decoded once and hit again; a full decode that exists already serves every size, one made later does not replace the copy", () => {
    // A decoder that records the reductions it was asked for
    const asked: (JpegScale | undefined)[] = [];
    const cache = new ImageCache((bytes, d) => { asked.push(d); return decodeImage(bytes, undefined, d); });
    // 1. Reduced first: the copy is made once and then hit; the full picture, asked for later, is a decode of its own
    const first = photoJpeg(64, 48, 2);
    const half = cache.get(first, 2), halfAgain = cache.get(first, 2), full = cache.get(first, 1);
    expect(asked).toEqual([2, 1]);
    expect([half?.width, full?.width]).toEqual([32, 64]);
    expect(halfAgain).toBe(half);
    // 2. Full first: every later size is the full picture itself (nothing is decoded again, and the painter reduces it as it always did)
    asked.length = 0;
    const second = photoJpeg(64, 48, 3);
    const whole = cache.get(second, 1);
    expect(cache.get(second, 8)).toBe(whole);
    expect(cache.get(second, 2)).toBe(whole);
    expect(asked).toEqual([1]);
  });

  it("[F-PERF-24] with reduced decoding off every picture is asked for in full", () => {
    const b = photoJpeg(800, 600, 1);
    expect(new ImageCache(undefined, undefined, true).reductionFor(b, 100, 75)).toBe(8);
    expect(new ImageCache(undefined, undefined, false).reductionFor(b, 100, 75)).toBe(1);
  });
});

/** An engine with the font pack, with reduced JPEG decoding on or off. */
async function engineWith(reducedJpeg: boolean): Promise<ReturnType<typeof createTsEngine>> {
  const e = createTsEngine({ reducedJpeg });
  await e.registerFonts(PACK);
  return e;
}

/** The compared region of a render: the rectangle that is not paper white in the reference (the picture), so margins do not dilute the mean. */
function inkBounds(b: Bitmap): { readonly x0: number; readonly y0: number; readonly x1: number; readonly y1: number } {
  let x0 = b.width, y0 = b.height, x1 = -1, y1 = -1;
  // Every pixel darker than paper white in any channel extends the rectangle
  for (let y = 0; y < b.height; y++) for (let x = 0; x < b.width; x++) {
    const o = (y * b.width + x) * 4;
    if (b.rgba[o]! < 235 || b.rgba[o + 1]! < 235 || b.rgba[o + 2]! < 235) { if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
  }
  return { x0, y0, x1, y1 };
}

describe("drawn pictures against today's output", () => {
  it("[F-PERF-24] a Word page with a photo, at overview sizes that decode it at 1/2, 1/4 and 1/8 and at sizes that do not, differs from the full decode within the tolerance", async () => {
    // A 1200 × 900 photo across the 468 pt text width: f = 1200 / (468 · scale) source pixels per device pixel, and the reduction the
    // choice makes from floor(f). Reduced (overview sizes): f 8.5 (1/8), 10.5 (1/2), 12.5 (1/4), 16.5 (1/8). Not reduced: the page-sized
    // draws 2.5, 3.3, 5.5 and 7.5, and the sizes whose block has no divisor, 9.5 and 17.5
    const bytes = photoDocx({ count: 1, w: 1200, h: 900 });
    const scales: readonly (readonly [number, JpegScale])[] = [[8.5, 8], [10.5, 2], [12.5, 4], [16.5, 8], [2.5, 1], [3.3, 1], [5.5, 1], [7.5, 1], [9.5, 1], [17.5, 1]].map(([f, d]) => [1200 / (468 * f!), d!] as const);
    for (const [scale, d] of scales) {
      const [on, off] = [await engineWith(true), await engineWith(false)];
      const a = await (await on.open({ name: "p.docx", bytes, limits: LIMITS })).render({ page: 0, scale });
      const b = await (await off.open({ name: "p.docx", bytes, limits: LIMITS })).render({ page: 0, scale });
      expect([a.width, a.height]).toEqual([b.width, b.height]);
      // The picture's rectangle: the tolerance is judged over the photo, not over the white around it
      const r = inkBounds(b);
      const e = diff(a.rgba, b.rgba, a.width, (x, y) => x >= r.x0 && x <= r.x1 && y >= r.y0 && y <= r.y1);
      expect(e.n, `scale ${scale}: the photo was found`).toBeGreaterThan(1000);
      expect(e.max, `scale ${scale} (1/${d}) largest channel difference`).toBeLessThanOrEqual(MAX_DIFF);
      expect(e.mean, `scale ${scale} (1/${d}) mean channel difference`).toBeLessThanOrEqual(MEAN_DIFF);
      // The reduced copy is a fraction of the full picture; where the choice is 1 nothing differs at all
      if (d > 1) expect(on.pictureBytes, `scale ${scale}: the engine keeps less`).toBeLessThan(off.pictureBytes);
      else expect(sameBytes(a.rgba, b.rgba), `scale ${scale}: no reduction, identical output`).toBe(true);
    }
  });

  it("[F-PERF-24] a slide whose master photo is drawn at 3.3 source pixels per device pixel is not reduced and is identical", async () => {
    // 1200 × 900 into the 360 × 270 slide of scale 0.5: a block of 3 has no power-of-two divisor, so the picture is decoded in full
    const bytes = photoDeck({ count: 1, w: 1200, h: 900 });
    const [on, off] = [await engineWith(true), await engineWith(false)];
    const slide = async (e: Awaited<ReturnType<typeof engineWith>>, scale: number): Promise<Bitmap> => {
      const doc = await e.open({ name: "d.pptx", bytes, limits: LIMITS });
      if (doc.kind !== "slides") throw new Error("not a deck");
      return doc.render({ slide: 0, scale });
    };
    const [a, b] = [await slide(on, 0.5), await slide(off, 0.5)];
    expect([a.width, a.height]).toEqual([360, 270]);
    expect(sameBytes(a.rgba, b.rgba)).toBe(true);
    // At 0.2 (8.3 per device pixel) the master photo is decoded at 1/8 and stays within the tolerance
    const [c, d] = [await slide(on, 0.2), await slide(off, 0.2)];
    const e = diff(c.rgba, d.rgba, c.width);
    expect(e.max).toBeLessThanOrEqual(MAX_DIFF);
    expect(e.mean).toBeLessThanOrEqual(MEAN_DIFF);
  });

  it("[F-PERF-24] a thumbnail drawn after the page reuses the full decode and gives the full-decode bytes; drawn first it decodes reduced and keeps little", async () => {
    // A 1200 × 900 photo on the page: scale 1 is page-sized (2.6 source pixels per device pixel); scale 0.0417 makes a thumbnail of 16.4
    const bytes = photoDocx({ count: 1, w: 1200, h: 900 });
    const thumb = 1200 / (468 * 16.5);
    // 1. Page first, thumbnail after: the thumbnail is made from the full decode already kept, byte for byte what an engine without reduced decoding draws
    const [on, off] = [await engineWith(true), await engineWith(false)];
    const docOn = await on.open({ name: "p.docx", bytes, limits: LIMITS });
    await docOn.render({ page: 0, scale: 1 });
    const kept = on.pictureBytes;
    const small = await docOn.render({ page: 0, scale: thumb });
    // (only the small reduced copy of the full picture is added: a second decode, even at 1/8, would add far more than this)
    expect(on.pictureBytes - kept, "no second decode").toBeLessThan(60_000);
    const want = await (await off.open({ name: "p.docx", bytes, limits: LIMITS })).render({ page: 0, scale: thumb });
    expect(sameBytes(small.rgba, want.rgba)).toBe(true);
    // 2. Thumbnail first: only the reduced copy (a 1/8 picture, about a sixty-fourth of the full one) is kept; the page then decodes the full one
    const fresh = await engineWith(true);
    const docFresh = await fresh.open({ name: "p.docx", bytes, limits: LIMITS });
    await docFresh.render({ page: 0, scale: thumb });
    expect(fresh.pictureBytes).toBeLessThan(200_000);
    await docFresh.render({ page: 0, scale: 1 });
    expect(fresh.pictureBytes).toBeGreaterThan(4_000_000);
  });

  it("[F-PERF-24] a page-sized draw is the same bytes whatever was drawn before it", async () => {
    // Scale 1 (a page), then an overview, then scale 1 again: page-sized draws are never reduced, so the second is the first
    const doc = await (await engineWith(true)).open({ name: "p.docx", bytes: photoDocx({ count: 1, w: 1200, h: 900 }), limits: LIMITS });
    const first = await doc.render({ page: 0, scale: 1 });
    await doc.render({ page: 0, scale: 0.0417 });
    const again = await doc.render({ page: 0, scale: 1 });
    expect(sameBytes(again.rgba, first.rgba)).toBe(true);
  });

  it("[F-PERF-24] a scanned PDF page drawn small differs from the full decode within the tolerance", async () => {
    // A 1800 × 2400 JPEG over a 612 × 792 pt page: f = 1800 / (612 · scale) = 8.2 at scale 0.36 (1/8), 10.9 at 0.27 (1/2: a block of 10),
    // 16.3 at 0.18 (1/8); 2.9 at scale 1, 4.4 at 0.67 and 5.9 at 0.5 are page-sized, and 9.8 at 0.3 has a block of 9 (not reduced)
    const bytes = scanPdf({ count: 1, w: 1800, h: 2400, filter: "dct" });
    for (const scale of [0.36, 0.27, 0.18, 1, 0.67, 0.5, 0.3]) {
      const [on, off] = [await engineWith(true), await engineWith(false)];
      const a = await (await on.open({ name: "s.pdf", bytes, limits: LIMITS })).render({ page: 0, scale });
      const b = await (await off.open({ name: "s.pdf", bytes, limits: LIMITS })).render({ page: 0, scale });
      expect([a.width, a.height]).toEqual([b.width, b.height]);
      // The scan covers the whole page, so the whole bitmap is compared
      const e = diff(a.rgba, b.rgba, a.width);
      expect(e.max, `scale ${scale} largest channel difference`).toBeLessThanOrEqual(MAX_DIFF);
      expect(e.mean, `scale ${scale} mean channel difference`).toBeLessThanOrEqual(MEAN_DIFF);
      // Reduced where the choice says so, identical where it does not
      if (scale >= 0.5 || scale === 0.3) expect(sameBytes(a.rgba, b.rgba), `scale ${scale}: no reduction, identical output`).toBe(true);
      else expect(on.pictureBytes, `scale ${scale}: the engine keeps less`).toBeLessThan(off.pictureBytes);
    }
  });

  it("[F-PERF-24] a JPEG that carries a soft mask is not reduced: the output is byte-identical with the option on and off", async () => {
    // The mask is resampled onto the picture, so reducing the colour data first would lose the mask's detail: such images stay in full
    const w = 1000, h = 1000, jpeg = photoJpeg(w, h, 4), mask = Uint8Array.from({ length: w * h }, (_, i) => ((i % w) + Math.floor(i / w)) % 256);
    const pdf = buildPdf({
      1: "<< /Type /Catalog /Pages 2 0 R >>", 2: "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
      3: "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /XObject << /Im0 5 0 R >> >> >>",
      4: (c) => c.stream("", "q 200 0 0 200 0 0 cm /Im0 Do Q\n", true),
      5: (c) => c.stream(`/Type /XObject /Subtype /Image /Width ${w} /Height ${h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /SMask 6 0 R`, jpeg, false),
      6: (c) => c.stream(`/Type /XObject /Subtype /Image /Width ${w} /Height ${h} /ColorSpace /DeviceGray /BitsPerComponent 8`, mask, true),
    }, { root: 1 });
    // 1000 pixels into 200: five per device pixel, so an unmasked JPEG would be decoded at 1/4
    const [on, off] = [await engineWith(true), await engineWith(false)];
    const a = await (await on.open({ name: "m.pdf", bytes: pdf, limits: LIMITS })).render({ page: 0, scale: 1 });
    const b = await (await off.open({ name: "m.pdf", bytes: pdf, limits: LIMITS })).render({ page: 0, scale: 1 });
    expect(sameBytes(a.rgba, b.rgba)).toBe(true);
    // And it stayed in full in the cache
    expect(on.pictureBytes).toBe(off.pictureBytes);
  });
});
