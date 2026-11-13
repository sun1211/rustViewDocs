// [F-PERF-02] [F-PERF-03] [F-PERF-05] [F-PERF-08] The fast paths of the text metrics and the page background give exactly the numbers and
// bytes of the plain definitions they replaced, and a picture shared by many slides is inflated and decoded once (the
// end-to-end output of every document must not move when the engine gets faster).
import { createHash } from "node:crypto";
import { describe, expect, it } from "vitest";
import type { SlidesHandle, WordHandle } from "@viewdocs/core";
import { Canvas, parseColor, type Rgba } from "../src/raster/canvas.js";
import { FontDb } from "../src/fonts/font-db.js";
import { decodeImage } from "../src/image/decode.js";
import { OpcPackage } from "../src/package/opc.js";
import { ImageCache } from "../src/scene/render-scene.js";
import { readPptx } from "../src/slides/deck.js";
import { createSlidesHandle } from "../src/slides/handle.js";
import { openWordFormat } from "../src/word/open.js";
import type { FontSpec } from "../src/scene/scene.js";
import { photoDeck, photoDocx } from "./fixtures/photos.js";
import { LIMITS, PACK, countingSlides } from "./helpers.js";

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

/** Opens a deck with a decoder that counts its calls, so the number of decodes is an observable. */
function countingDeck(bytes: Uint8Array): { readonly handle: SlidesHandle; readonly decodes: () => number } {
  const { handle, images } = countingSlides(bytes);
  return { handle, decodes: () => images.decodes };
}

/** SHA-256 of a byte array (short), to see whether anything wrote into it. */
const digest = (b: Uint8Array): string => createHash("sha256").update(b).digest("hex").slice(0, 16);

describe("pictures shared between slides", () => {
  it("[F-PERF-05] a media part is the same array on every read, and an XML part is not kept", () => {
    // The picture cache is keyed by array identity, so the same picture must come back as the same array
    const pkg = new OpcPackage(photoDeck({ count: 2, w: 64, h: 48 }), LIMITS);
    const a = pkg.bytes("ppt/media/master.jpg"), b = pkg.bytes("ppt/media/master.jpg"), c = pkg.bytes("PPT/Media/Master.JPG");
    expect(a).toBeDefined();
    expect(b).toBe(a);
    // Part names are case-insensitive, and the spelling the caller used must not make a second copy
    expect(c).toBe(a);
    // XML parts are parsed once and dropped: two reads are two arrays (nothing to gain by holding their bytes)
    expect(pkg.bytes("ppt/presentation.xml")).not.toBe(pkg.bytes("ppt/presentation.xml"));
  });

  it("[F-PERF-05] every slide of a deck with a photo on the master shares one decode, and draws the bytes a fresh engine draws", async () => {
    // Eight slides show the master photo; before the change each one inflated the part again and decoded it again
    const bytes = photoDeck({ count: 8, w: 320, h: 240 });
    const shared = countingDeck(bytes);
    const sharedBitmaps: Uint8Array[] = [];
    for (let i = 0; i < 8; i++) sharedBitmaps.push((await shared.handle.render({ slide: i, scale: 0.5 })).rgba);
    expect(shared.decodes()).toBe(1);
    // A fresh handle per slide has nothing cached from the others: its pixels are the reference
    for (let i = 0; i < 8; i++) {
      const fresh = countingDeck(bytes);
      expect((await fresh.handle.render({ slide: i, scale: 0.5 })).rgba, `slide ${i}`).toEqual(sharedBitmaps[i]);
    }
  }, 60_000);

  it("[F-PERF-05] a Word document whose drawings show one picture decodes it once, and draws the bytes a fresh engine draws", async () => {
    // Three pages show the same media part: each drawing reads the part, so before the change it was decoded three times
    const bytes = photoDocx({ count: 3, w: 160, h: 100, sharedPart: true });
    const open = (images: ImageCache) => {
      const fonts = new FontDb(); fonts.add(PACK);
      return openWordFormat("docx", bytes, { fonts, images, limits: LIMITS, encrypted: false }, undefined, new OpcPackage(bytes, LIMITS)) as WordHandle;
    };
    let calls = 0;
    const shared = open(new ImageCache((b) => { calls++; return decodeImage(b); }));
    const pages: Uint8Array[] = [];
    for (let i = 0; i < 3; i++) pages.push((await shared.render({ page: i, scale: 1 })).rgba);
    expect(calls).toBe(1);
    // The same pictures on a fresh handle draw the same pixels
    const fresh = open(new ImageCache());
    for (let i = 0; i < 3; i++) expect((await fresh.render({ page: i, scale: 1 })).rgba, `page ${i}`).toEqual(pages[i]);
  }, 60_000);

  it("[F-PERF-05] rendering never writes into the shared picture bytes", async () => {
    // Callers share one array per picture, so a writer anywhere would corrupt every later draw
    // 1. Fingerprint the shared master picture before anything is drawn
    const bytes = photoDeck({ count: 3, w: 160, h: 120 });
    const pkg = new OpcPackage(bytes, LIMITS);
    const media = pkg.bytes("ppt/media/master.jpg")!;
    const before = digest(media);
    const images = new ImageCache();
    const fonts = new FontDb(); fonts.add(PACK);
    const handle = createSlidesHandle(readPptx(pkg), { fonts, images, limits: LIMITS, encrypted: false });
    for (let i = 0; i < 3; i++) { await handle.render({ slide: i, scale: 1 }); await handle.render({ slide: i, scale: 0.1 }); }
    expect(digest(pkg.bytes("ppt/media/master.jpg")!)).toBe(before);
    expect(pkg.bytes("ppt/media/master.jpg")).toBe(media);
  });
});

// ---- Canvas.drawImage against the per-pixel definition it replaced (F-PERF-08) -----------------------------------------

/** A picture as the canvas takes it. */
interface Pic { readonly width: number; readonly height: number; readonly rgba: Uint8Array }

/** `blend` exactly as it was written before `blendRgba`: one colour object, one coverage, the clip and blend function of the canvas. */
function referenceBlend(canvas: Canvas, i: number, c: Rgba, cov: number): void {
  // 1. Source alpha scaled by coverage; nothing to do when transparent
  let sa = c.a * cov;
  if (sa <= 0) return;
  // 2. A clipped item paints only inside its box and mask
  const cb = canvas.clipBox, cm = canvas.clipMask;
  if (cb || cm) {
    const p = i >> 2, x = p % canvas.width, y = (p - x) / canvas.width;
    if (cb && (x < cb.x0 || x >= cb.x1 || y < cb.y0 || y >= cb.y1)) return;
    if (cm) {
      const mx = x - cm.x0, my = y - cm.y0;
      if (mx < 0 || my < 0 || mx >= cm.w || my >= cm.h) return;
      sa *= cm.data[my * cm.w + mx]! / 255;
      if (sa <= 0) return;
    }
  }
  const d = canvas.rgba;
  const da = d[i + 3]! / 255;
  let sr = c.r, sg = c.g, sb = c.b;
  // 3. A blend function replaces the source colour by its mix with the backdrop
  const bf = canvas.blendFn;
  if (bf && da > 0) {
    sr = (1 - da) * sr + da * 255 * bf(d[i]! / 255, sr / 255);
    sg = (1 - da) * sg + da * 255 * bf(d[i + 1]! / 255, sg / 255);
    sb = (1 - da) * sb + da * 255 * bf(d[i + 2]! / 255, sb / 255);
  }
  // 4. Straight-alpha source-over, renormalised by the output alpha
  const oa = sa + da * (1 - sa);
  const k = da * (1 - sa);
  d[i] = Math.round((sr * sa + d[i]! * k) / oa);
  d[i + 1] = Math.round((sg * sa + d[i + 1]! * k) / oa);
  d[i + 2] = Math.round((sb * sa + d[i + 2]! * k) / oa);
  d[i + 3] = Math.round(oa * 255);
}

/** `sampleBilinear` as it was: closures and an object per sample. */
function referenceSample(img: Pic, u: number, v: number): Rgba {
  // Neighbours clamped to the picture, then a bilinear mix as a closure per channel (what the fast path writes out)
  const cl = (n: number, m: number): number => Math.min(m - 1, Math.max(0, n));
  // Weights from the position inside the cell; edge pixels repeat
  const fu = Math.floor(u), fv = Math.floor(v);
  const x0 = cl(fu, img.width), y0 = cl(fv, img.height), x1 = cl(fu + 1, img.width), y1 = cl(fv + 1, img.height);
  const fx = Math.min(1, Math.max(0, u - fu)), fy = Math.min(1, Math.max(0, v - fv));
  const at = (x: number, y: number, k: number): number => img.rgba[(y * img.width + x) * 4 + k]!;
  const mixc = (k: number): number => (at(x0, y0, k) * (1 - fx) + at(x1, y0, k) * fx) * (1 - fy) + (at(x0, y1, k) * (1 - fx) + at(x1, y1, k) * fx) * fy;
  return { r: mixc(0), g: mixc(1), b: mixc(2), a: mixc(3) / 255 };
}

/** `reduceBox` as it was, without its cache. */
function referenceReduce(img: Pic, fx: number, fy: number): Pic {
  // 1. Nothing to do for factors below two, tiny pictures or absurd sizes
  const bx = Math.max(1, Math.floor(fx)), by = Math.max(1, Math.floor(fy));
  if ((bx === 1 && by === 1) || img.width * img.height > 128 * 1024 * 1024 || img.width < bx || img.height < by) return img;
  // 2. Each output pixel averages a bx × by block, alpha-weighted
  const w = Math.floor(img.width / bx), h = Math.floor(img.height / by);
  const out = new Uint8Array(w * h * 4);
  const d = img.rgba;
  const blockArea = bx * by;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    let r = 0, g = 0, b = 0, a = 0;
    for (let j = 0; j < by; j++) {
      let o = ((y * by + j) * img.width + x * bx) * 4;
      for (let i = 0; i < bx; i++, o += 4) { const wa = d[o + 3]!; r += d[o]! * wa; g += d[o + 1]! * wa; b += d[o + 2]! * wa; a += wa; }
    }
    // 3. Colours weighted by alpha; the alpha itself is the plain average
    const p = (y * w + x) * 4;
    if (a > 0) { out[p] = Math.round(r / a); out[p + 1] = Math.round(g / a); out[p + 2] = Math.round(b / a); }
    out[p + 3] = Math.round(a / blockArea);
  }
  return { width: w, height: h, rgba: out };
}

/** `drawImage` as it was: a sample object, a spread copy and a blend call for every destination pixel. */
function referenceDrawImage(canvas: Canvas, img: Pic, dx: number, dy: number, dw: number, dh: number, crop?: { readonly l: number; readonly t: number; readonly r: number; readonly b: number }, opacity = 1, flipH = false, flipV = false): void {
  // 1. The source window after cropping, and the reduction when drawn much smaller than it is
  if (dw <= 0 || dh <= 0 || img.width <= 0 || img.height <= 0) return;
  const c = crop ?? { l: 0, t: 0, r: 0, b: 0 };
  let sx = c.l * img.width, sy = c.t * img.height, sw = Math.max(1e-6, (1 - c.l - c.r) * img.width), sh = Math.max(1e-6, (1 - c.t - c.b) * img.height);
  const reduced = referenceReduce(img, sw / dw, sh / dh);
  // The window follows the reduced picture's size
  if (reduced !== img) {
    const kx = reduced.width / img.width, ky = reduced.height / img.height;
    sx *= kx; sw *= kx; sy *= ky; sh *= ky;
    img = reduced;
  }
  // 2. Every destination pixel: map its centre back into the source (mirrored when flipped), sample, composite
  const x0 = Math.max(0, Math.floor(dx)), x1 = Math.min(canvas.width, Math.ceil(dx + dw)), y0 = Math.max(0, Math.floor(dy)), y1 = Math.min(canvas.height, Math.ceil(dy + dh));
  for (let y = y0; y < y1; y++) {
    for (let x = x0; x < x1; x++) {
      const fu = (x + 0.5 - dx) / dw, fv = (y + 0.5 - dy) / dh;
      const u = sx + (flipH ? 1 - fu : fu) * sw - 0.5, v = sy + (flipV ? 1 - fv : fv) * sh - 0.5;
      // 3. A sample object, a spread copy and a blend call per pixel: the cost the fast path removes
      const px = referenceSample(img, u, v);
      if (px.a > 0) referenceBlend(canvas, (y * canvas.width + x) * 4, { ...px, a: px.a * opacity }, 1);
    }
  }
}

/** Deterministic pseudo-random numbers (a xorshift), so a failing case can be rerun by its number. */
function random(seed: number): () => number {
  let s = (seed * 2654435761) >>> 0 || 1;
  return () => { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; return s / 4294967296; };
}

describe("picture drawing", () => {
  it("[F-PERF-08] drawImage gives the bytes of the per-pixel definition for 2,000 random pictures, placements, crops, flips, opacities and clips", () => {
    for (let n = 0; n < 2000; n++) {
      const next = random(n + 1);
      // 1. A picture of 1 to 300 pixels a side: opaque, random alpha (with zeros), or mostly transparent
      const big = n % 40 === 0;
      const w = 1 + Math.floor(next() * (big ? 300 : 40)), h = 1 + Math.floor(next() * (big ? 300 : 40));
      const mode = n % 3;
      const rgba = new Uint8Array(w * h * 4);
      for (let i = 0; i < rgba.length; i += 4) {
        rgba[i] = Math.floor(next() * 256); rgba[i + 1] = Math.floor(next() * 256); rgba[i + 2] = Math.floor(next() * 256);
        rgba[i + 3] = mode === 0 ? 255 : mode === 1 ? (next() < 0.2 ? 0 : Math.floor(next() * 256)) : (next() < 0.8 ? 0 : 255);
      }
      // 2. A canvas of 12 to 60 pixels over paper or a half-drawn background, and a placement: fractional, partly off-canvas,
      //    smaller than the picture (box reduction) or larger (enlarged)
      const cw = 12 + Math.floor(next() * 48), ch = 12 + Math.floor(next() * 28);
      const background = n % 4 === 0 ? undefined : parseColor(n % 4 === 1 ? "#ffffff" : n % 4 === 2 ? "#336699cc" : "#ff000080");
      const a = new Canvas(cw, ch, background), b = new Canvas(cw, ch, background);
      const dw = 0.5 + next() * (n % 5 === 0 ? 400 : 60), dh = 0.5 + next() * (n % 5 === 0 ? 400 : 60);
      const dx = -20 + next() * (cw + 10), dy = -20 + next() * (ch + 10);
      // 3. Crop on some pictures (edges may even overlap, which clamps the window), flips, opacity
      const crop = n % 3 === 1 ? { l: next() * 0.4, t: next() * 0.4, r: next() * 0.4, b: next() * 0.4 } : undefined;
      const opacity = n % 6 === 0 ? 0 : n % 6 === 1 ? 1 : next();
      const flipH = next() < 0.3, flipV = next() < 0.3;
      // 4. State the item was drawn in: a clip box, a clip mask and a blend function on some cases
      for (const c of [a, b]) {
        if (n % 8 === 1) c.clipBox = { x0: 5, y0: 4, x1: Math.max(6, cw - 7), y1: Math.max(5, ch - 3) };
        if (n % 8 === 2) { const mw = 10 + (n % 17), mh = 8 + (n % 13); c.clipMask = { x0: 3, y0: 2, w: mw, h: mh, data: Uint8Array.from({ length: mw * mh }, (_, i) => (i * 37) % 256) }; }
        if (n % 8 === 3) c.blendFn = (back, src) => back * src;
        if (n % 8 === 4) c.blendFn = (back, src) => 1 - (1 - back) * (1 - src);
      }
      // The picture object is shared: the new code may reduce it through the engine's cache, the reference never does
      const img = { width: w, height: h, rgba };
      a.drawImage(img, dx, dy, dw, dh, crop, opacity, flipH, flipV);
      referenceDrawImage(b, img, dx, dy, dw, dh, crop, opacity, flipH, flipV);
      expect(a.rgba, `case ${n}: ${w}x${h} -> ${dw.toFixed(1)}x${dh.toFixed(1)} at ${dx.toFixed(1)},${dy.toFixed(1)}`).toEqual(b.rgba);
    }
  }, 120_000);

  it("[F-PERF-08] a non-finite crop paints nothing, as the alpha of NaN always did", () => {
    // A hostile crop (NaN or infinite) must not draw garbage where the old arithmetic skipped the pixel
    // Three hostile crops: not a number, and infinite on each side
    for (const crop of [{ l: NaN, t: 0, r: 0, b: 0 }, { l: 0, t: Infinity, r: 0, b: 0 }, { l: 0, t: 0, r: -Infinity, b: 0 }]) {
      const rgba = Uint8Array.from({ length: 4 * 4 * 4 }, (_, i) => (i % 4 === 3 ? 255 : i * 3));
      const a = new Canvas(10, 10, parseColor("#ffffff")), b = new Canvas(10, 10, parseColor("#ffffff"));
      a.drawImage({ width: 4, height: 4, rgba }, 1, 1, 8, 8, crop);
      referenceDrawImage(b, { width: 4, height: 4, rgba }, 1, 1, 8, 8, crop);
      expect(a.rgba, JSON.stringify(crop)).toEqual(b.rgba);
    }
  });
});
