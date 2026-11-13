// The photo fixture builders (performance round 3, phase 0) make files the engine reads and draws, so later tests and probes
// can rely on them. They are test-only code: nothing here ships.
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { decodeImage } from "../src/image/decode.js";
import { encodeJpeg } from "./fixtures/jpeg-encoder.js";
import { photoDeck, photoDocx, photoJpeg, photoPixels, photoPng, scanPdf } from "./fixtures/photos.js";
import { openBytes } from "./helpers.js";

/** Mean absolute difference per colour channel between two RGBA buffers. */
function meanDiff(a: Uint8Array, b: Uint8Array): number {
  // Alpha is skipped: JPEG has none
  let s = 0, n = 0;
  for (let i = 0; i < a.length; i += 4) for (let k = 0; k < 3; k++) { s += Math.abs(a[i + k]! - b[i + k]!); n++; }
  return s / n;
}

describe("photo fixtures", () => {
  it("makes the same pixels for the same seed, and different pixels for another", () => {
    // Deterministic noise: the fixtures must be reproducible on every machine
    expect(photoPixels(33, 21, 4)).toEqual(photoPixels(33, 21, 4));
    expect(photoPixels(33, 21, 4)).not.toEqual(photoPixels(33, 21, 5));
  });

  it("encodes a PNG that decodes to exactly the pixels", () => {
    // Lossless: every byte comes back (odd sizes included)
    const px = photoPixels(37, 29, 2);
    const img = decodeImage(photoPng(37, 29, 2));
    expect(img?.width).toBe(37);
    expect(img?.rgba).toEqual(px);
  });

  it("encodes JPEGs the decoder reads back close to the input, in every layout, with and without restarts", () => {
    // Odd sizes cross the MCU edge (16 px for 4:2:0); the tolerance covers quantisation and chroma averaging
    const px = photoPixels(45, 37, 3);
    for (const layout of ["gray", "444", "420", "cmyk", "ycck"] as const) {
      for (const restart of [undefined, 1, 3]) {
        const jpg = encodeJpeg(45, 37, px, { layout, ...(restart ? { restart } : {}), quality: 92 });
        const img = decodeImage(jpg);
        expect(img, `${layout} restart ${restart}`).toBeDefined();
        expect([img!.width, img!.height]).toEqual([45, 37]);
        // Colour layouts reproduce the picture; grey, CMYK and YCCK are checked for validity only (different colour meaning)
        if (layout === "444" || layout === "420") expect(meanDiff(img!.rgba, px), `${layout} restart ${restart}`).toBeLessThan(layout === "420" ? 14 : 6);
      }
    }
  });

  it("builds a photo document of every kind that the engine opens and draws", async () => {
    // Small pictures keep the test fast; the structure is the same as the 12 MP probes
    const word = await openBytes("p.docx", photoDocx({ count: 3, w: 120, h: 80 }));
    expect(word.kind === "word" && word.pageCount).toBe(3);
    const page = await word.render({ page: 0, scale: 1 });
    // The picture covers a large part of the page: far from paper white everywhere in its middle
    const mid = (Math.floor(page.height / 3) * page.width + Math.floor(page.width / 2)) * 4;
    expect(page.rgba[mid]! + page.rgba[mid + 1]! + page.rgba[mid + 2]!).toBeLessThan(700);
    const deck = await openBytes("p.pptx", photoDeck({ count: 4, w: 120, h: 80 }));
    expect(deck.kind === "slides" && deck.slideCount).toBe(4);
    const slide = await deck.render({ slide: 2, scale: 0.2 });
    // The master photo is drawn on a slide that has no picture of its own: the corner is not paper white
    expect(slide.rgba[0]! + slide.rgba[1]! + slide.rgba[2]!).toBeLessThan(750);
    for (const filter of ["dct", "flate"] as const) {
      const pdf = await openBytes("p.pdf", scanPdf({ count: 2, w: 100, h: 130, filter }));
      expect(pdf.kind === "pdf" && pdf.pageCount).toBe(2);
      const pg = await pdf.render({ page: 1, scale: 0.5 });
      expect(pg.rgba[(Math.floor(pg.height / 2) * pg.width + Math.floor(pg.width / 2)) * 4]!, filter).toBeLessThan(255);
    }
  });

  it("makes JPEGs whose Huffman codes are longer than nine bits", () => {
    // A noisy picture needs many AC symbols; the longest code length is read from the DHT counts. The decoder's lookahead
    // table (F-PERF-10) must cross this boundary, so the fixtures have to contain such codes.
    const jpg = photoJpeg(160, 120, 7, { layout: "444", quality: 95 });
    let longest = 0;
    for (let p = 2; p + 4 < jpg.length;) {
      if (jpg[p] !== 0xff) break;
      const marker = jpg[p + 1]!, len = (jpg[p + 2]! << 8) | jpg[p + 3]!;
      if (marker === 0xc4) for (let q = p + 4; q < p + 2 + len;) { const counts = jpg.subarray(q + 1, q + 17); counts.forEach((c, i) => { if (c > 0) longest = Math.max(longest, i + 1); }); q += 17 + counts.reduce((a, c) => a + c, 0); }
      if (marker === 0xda) break;
      p += 2 + len;
    }
    expect(longest).toBeGreaterThan(9);
  });

  it("lists every committed test JPEG in the README with its SHA-256, and every one decodes", () => {
    // The README is the provenance record (there is no licence question because the pixels are ours); it must not drift
    const dir = join(dirname(fileURLToPath(import.meta.url)), "fixtures/images");
    const readme = readFileSync(join(dir, "README.md"), "utf8");
    const files = readdirSync(dir).filter((f) => f.endsWith(".jpg"));
    expect(files.length).toBeGreaterThanOrEqual(9);
    for (const f of files) {
      const bytes = new Uint8Array(readFileSync(join(dir, f)));
      expect(readme, f).toContain(createHash("sha256").update(bytes).digest("hex"));
      // Each real file is valid for the decoder under test (the differential test compares it with the old decoder)
      expect(decodeImage(bytes), f).toBeDefined();
    }
  });
});
