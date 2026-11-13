// JPEG decoder: baseline and progressive Huffman, 1/3/4 components (YCbCr, grey, Adobe CMYK/YCCK), restart markers.
// Structure follows the well-known pdf.js `jpg.js` approach, reduced to what document images use.

import type { DecodedImage } from "./types.js";

/** Zig-zag order of the 64 DCT coefficients. */
const ZIGZAG = new Int32Array([0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63]);

interface Huff {
  /** (length << 16 | code) → symbol: the definition of the code, used bit by bit for long codes and near the end of the data. */
  readonly lookup: Map<number, number>;
  /** For the next 9 bits of the stream: (length << 8 | symbol) of the code they start with, or 0 when it is longer than 9 bits. */
  readonly fast: Int16Array;
}
interface Component {
  readonly id: number; readonly h: number; readonly v: number; readonly tq: number;
  bw: number; bh: number; blocks: Int16Array; pred: number; dc?: Huff; ac?: Huff; eobrun: number;
}

/** Builds a (length << 16 | code) → symbol map from DHT counts and symbols. */
function buildHuff(counts: Uint8Array, symbols: Uint8Array): Huff {
  // Canonical Huffman: codes of one length are consecutive; the key packs (length, code)
  const lookup = new Map<number, number>();
  let code = 0, k = 0;
  for (let len = 1; len <= 16; len++) {
    for (let i = 0; i < (counts[len - 1] ?? 0); i++) lookup.set((len << 16) | code++, symbols[k++] ?? 0);
    // Moving to the next length doubles the code space
    code <<= 1;
  }
  // The 9-bit table is read off the map itself, shortest code first, so it can only ever say what the map says
  const fast = new Int16Array(512);
  for (let len = 1; len <= 9; len++) {
    for (let c = 0; c < 1 << len; c++) {
      const sym = lookup.get((len << 16) | c);
      if (sym === undefined) continue;
      // Every 9-bit window that starts with this code decodes to it, unless a shorter code already claimed the window
      for (let w = c << (9 - len), end = (c + 1) << (9 - len); w < end; w++) if (fast[w] === 0) fast[w] = (len << 8) | sym;
    }
  }
  return { lookup, fast };
}

/** Sizes a JPEG can be decoded at: 1 is the full picture, 2, 4 and 8 are halves, quarters and eighths of it in each direction. */
export type JpegScale = 1 | 2 | 4 | 8;

/**
 * Decodes a JPEG to RGBA, or undefined when invalid, unsupported (arithmetic coding) or too large. With `scaleDenom` above 1 the picture
 * is decoded at 1/2, 1/4 or 1/8 of its size in each direction, straight from the DCT coefficients (only the low frequencies are
 * transformed, as libjpeg's scaled decoding does): the result is `ceil(width / scaleDenom)` × `ceil(height / scaleDenom)` pixels. At 1
 * it is the exact full-size decode. The pixel budget is checked against the full size either way.
 */
export function decodeJpeg(data: Uint8Array, maxPixels: number, scaleDenom: JpegScale = 1): DecodedImage | undefined {
  try { return decode(data, maxPixels, scaleDenom); } catch { return undefined; }
}

function decode(d: Uint8Array, maxPixels: number, scaleDenom: JpegScale): DecodedImage | undefined {
  // SOI marker required
  if (d[0] !== 0xff || d[1] !== 0xd8) return undefined;
  const qt: Int32Array[] = [];
  const dcT: Huff[] = [], acT: Huff[] = [];
  let comps: Component[] = [];
  let width = 0, height = 0, progressive = false, restart = 0, adobe = -1, mcusX = 0, mcusY = 0, hmax = 1, vmax = 1;
  let p = 2;
  const u16 = (o: number): number => ((d[o] ?? 0) << 8) | (d[o + 1] ?? 0);
  // 1. Marker loop: tables, frame header, scans
  while (p + 4 <= d.length) {
    if (d[p] !== 0xff) { p++; continue; }
    const m = d[p + 1]!;
    p += 2;
    if (m === 0xd8 || (m >= 0xd0 && m <= 0xd7) || m === 0x01 || m === 0xff) continue;
    if (m === 0xd9) break;
    const len = u16(p), end = p + len;
    if (m === 0xdb) {
      // DQT: 8- or 16-bit quantisation tables
      for (let q = p + 2; q < end;) {
        const pq = d[q]! >> 4, tq = d[q]! & 15;
        const t = new Int32Array(64);
        q++;
        for (let i = 0; i < 64; i++) { t[ZIGZAG[i]!] = pq ? u16(q) : d[q]!; q += pq ? 2 : 1; }
        qt[tq] = t;
      }
    } else if (m === 0xc4) {
      // DHT: Huffman tables (class 0 = DC, 1 = AC)
      for (let q = p + 2; q < end;) {
        const tc = d[q]! >> 4, th = d[q]! & 15;
        const counts = d.subarray(q + 1, q + 17);
        const n = counts.reduce((a, c) => a + c, 0);
        const t = buildHuff(counts, d.subarray(q + 17, q + 17 + n));
        if (tc === 0) dcT[th] = t; else acT[th] = t;
        q += 17 + n;
      }
    } else if (m === 0xc0 || m === 0xc1 || m === 0xc2) {
      // SOF0/1 baseline/extended, SOF2 progressive
      progressive = m === 0xc2;
      height = u16(p + 3); width = u16(p + 5);
      const nc = d[p + 7]!;
      if (!width || !height || width * height > maxPixels || nc < 1 || nc > 4) return undefined;
      comps = [];
      for (let i = 0; i < nc; i++) { const q = p + 8 + i * 3; comps.push({ id: d[q]!, h: d[q + 1]! >> 4 || 1, v: d[q + 1]! & 15 || 1, tq: d[q + 2]!, bw: 0, bh: 0, blocks: new Int16Array(0), pred: 0, eobrun: 0 }); }
      hmax = Math.max(...comps.map((c) => c.h)); vmax = Math.max(...comps.map((c) => c.v));
      mcusX = Math.ceil(width / (8 * hmax)); mcusY = Math.ceil(height / (8 * vmax));
      // Blocks per component, padded to whole MCUs
      for (const c of comps) { c.bw = mcusX * c.h; c.bh = mcusY * c.v; c.blocks = new Int16Array(c.bw * c.bh * 64); }
    } else if (m >= 0xc3 && m <= 0xcf && m !== 0xc4 && m !== 0xc8 && m !== 0xcc) {
      // Lossless, hierarchical and arithmetic-coded JPEGs are not supported
      return undefined;
    } else if (m === 0xdd) restart = u16(p + 2);
    else if (m === 0xee && String.fromCharCode(d[p + 2]!, d[p + 3]!, d[p + 4]!, d[p + 5]!, d[p + 6]!) === "Adobe") adobe = d[p + 13] ?? 0;
    else if (m === 0xda) {
      // SOS: decode one scan, then continue after its entropy-coded data
      const ns = d[p + 2]!;
      const sc: Component[] = [];
      for (let i = 0; i < ns; i++) {
        const q = p + 3 + i * 2;
        const c = comps.find((x) => x.id === d[q]);
        if (!c) return undefined;
        const dcIdx = d[q + 1]! >> 4, acIdx = d[q + 1]! & 15;
        const dcTable = dcT[dcIdx], acTable = acT[acIdx];
        if (dcTable) c.dc = dcTable;
        if (acTable) c.ac = acTable;
        sc.push(c);
      }
      const q = p + 3 + ns * 2;
      const ss = d[q]!, se = d[q + 1]!, ah = d[q + 2]! >> 4, al = d[q + 2]! & 15;
      p = decodeScan(d, end, sc, mcusX, mcusY, restart, progressive, ss, se, ah, al, { width, height, hmax, vmax });
      continue;
    }
    p = end;
  }
  if (!width || comps.length === 0) return undefined;
  return toRgba(comps, qt, width, height, hmax, vmax, adobe, scaleDenom);
}

/** Decodes the entropy-coded data of one scan; returns the offset after it. */
function decodeScan(d: Uint8Array, start: number, sc: Component[], mcusX: number, mcusY: number, restart: number, progressive: boolean, ss: number, se: number, ah: number, al: number, frame: { width: number; height: number; hmax: number; vmax: number }): number {
  let p = start, bitBuf = 0, bitCnt = 0;
  // Bit reader with 0xFF00 unstuffing; a marker (or the end of the data) ends the bits: reads then return zeros. It buffers up to
  // 24 bits so a Huffman code can be looked up at once; the bits it hands out, and the zeros after a marker, are exactly those of
  // a reader that takes one byte at a time (it never reads past a marker, so a restart or the end of the scan is found as before).
  const fill = (): void => {
    // Append whole bytes while there is room; 0xFF00 is a stuffed 0xFF, any other marker stops the refill without moving on
    while (bitCnt <= 16 && p < d.length) {
      const b = d[p]!;
      if (b === 0xff) { if (d[p + 1] === 0) p++; else return; }
      p++;
      // Keep only the live bits before shifting a byte in (consumed bits stay behind in the word)
      bitBuf = ((bitBuf & ((1 << bitCnt) - 1)) << 8) | b; bitCnt += 8;
    }
  };
  const bit = (): number => {
    // Out of bits: refill; at a marker or the end there is nothing more, and the stream reads as zeros
    if (bitCnt === 0) { fill(); if (bitCnt === 0) return 0; }
    // Take the next most significant bit
    bitCnt--;
    return (bitBuf >> bitCnt) & 1;
  };
  const receive = (n: number): number => {
    // Up to 16 bits at once when they are there; longer counts (a damaged table) and the tail before a marker go bit by bit
    if (n <= 16) {
      if (bitCnt < n) fill();
      if (bitCnt >= n) { bitCnt -= n; return (bitBuf >> bitCnt) & ((1 << n) - 1); }
    }
    // Bit by bit: the fallback is the definition (zeros once a marker or the end is reached)
    let v = 0;
    for (let i = 0; i < n; i++) v = (v << 1) | bit();
    return v;
  };
  const extend = (v: number, n: number): number => (n === 0 ? 0 : v < 1 << (n - 1) ? v - (1 << n) + 1 : v);
  const huff = (t: Huff | undefined): number => {
    if (!t) return 0;
    // Fast path: the next 9 bits index the table; it needs 9 real bits (fewer remain only before a marker or the end)
    if (bitCnt < 9) fill();
    if (bitCnt >= 9) {
      const e = t.fast[(bitBuf >> (bitCnt - 9)) & 511]!;
      if (e !== 0) { bitCnt -= e >> 8; return e & 255; }
    }
    // Slow path (codes of 10 to 16 bits, and the end of the data): bit by bit until a (length, code) pair is in the table; a bad code decodes as 0
    let code = 0;
    for (let len = 1; len <= 16; len++) { code = (code << 1) | bit(); const s = t.lookup.get((len << 16) | code); if (s !== undefined) return s; }
    return 0;
  };
  const decodeBlock = (c: Component, off: number): void => {
    // Coefficients land in this block's slot of the component plane
    const b = c.blocks;
    if (!progressive) {
      // Baseline: DC difference then run-length AC coefficients
      const t = huff(c.dc);
      c.pred += extend(receive(t), t);
      b[off] = c.pred;
      // Baseline AC: run/size pairs until end of block (s=0, r<15), or ZRL which skips 16
      for (let k = 1; k < 64;) {
        const rs = huff(c.ac), s = rs & 15, r = rs >> 4;
        if (s === 0) { if (r < 15) break; k += 16; continue; }
        k += r;
        if (k > 63) break;
        b[off + ZIGZAG[k]!] = extend(receive(s), s);
        k++;
      }
      return;
    }
    if (ss === 0) {
      // Progressive DC: first pass stores the shifted value, refinements add one bit
      if (ah === 0) { const t = huff(c.dc); c.pred += extend(receive(t), t); b[off] = c.pred << al; } else if (bit()) b[off] = b[off]! | (1 << al);
      return;
    }
    if (ah === 0) {
      // Progressive AC first pass with end-of-band runs
      if (c.eobrun > 0) { c.eobrun--; return; }
      for (let k = ss; k <= se;) {
        const rs = huff(c.ac), s = rs & 15, r = rs >> 4;
        if (s === 0) { if (r < 15) { c.eobrun = (1 << r) - 1 + (r ? receive(r) : 0); break; } k += 16; continue; }
        k += r;
        if (k > 63) break;
        b[off + ZIGZAG[k]!] = extend(receive(s), s) * (1 << al);
        k++;
      }
      return;
    }
    // Progressive AC refinement
    let k = ss;
    const p1 = 1 << al, m1 = -1 << al;
    if (c.eobrun <= 0) {
      for (; k <= se;) {
        const rs = huff(c.ac), s = rs & 15;
        let r = rs >> 4, val = 0;
        if (s === 0) { if (r < 15) { c.eobrun = (1 << r) + (r ? receive(r) : 0); break; } } else val = bit() ? p1 : m1;
        while (k <= se) {
          const z = off + ZIGZAG[k]!;
          if (b[z] !== 0) { if (bit() && (b[z]! & p1) === 0) b[z] = b[z]! >= 0 ? b[z]! + p1 : b[z]! + m1; }
          else { if (r === 0) { if (val !== 0) b[z] = val; k++; break; } r--; }
          k++;
        }
      }
    }
    if (c.eobrun > 0) {
      for (; k <= se; k++) { const z = off + ZIGZAG[k]!; if (b[z] !== 0 && bit() && (b[z]! & p1) === 0) b[z] = b[z]! >= 0 ? b[z]! + p1 : b[z]! + m1; }
      c.eobrun--;
    }
  };
  for (const c of sc) { c.pred = 0; c.eobrun = 0; }
  const single = sc.length === 1;
  // Non-interleaved scans walk only the component's real blocks (not the MCU padding); interleaved scans walk MCUs
  const c0 = sc[0]!;
  const perLine = Math.ceil(Math.ceil((frame.width * c0.h) / frame.hmax) / 8), perCol = Math.ceil(Math.ceil((frame.height * c0.v) / frame.vmax) / 8);
  const total = single ? perLine * perCol : mcusX * mcusY;
  for (let n = 0; n < total; n++) {
    // Restart interval: realign to the next marker and reset predictors
    if (restart && n > 0 && n % restart === 0) {
      bitCnt = 0;
      while (p + 1 < d.length && !(d[p] === 0xff && d[p + 1]! >= 0xd0 && d[p + 1]! <= 0xd7)) p++;
      p += 2;
      for (const c of sc) { c.pred = 0; c.eobrun = 0; }
    }
    if (single) {
      // Block (row, col) in the component grid, stored with the padded stride
      decodeBlock(c0, (Math.floor(n / perLine) * c0.bw + (n % perLine)) * 64);
    } else {
      const mx = n % mcusX, my = Math.floor(n / mcusX);
      for (const c of sc) for (let v = 0; v < c.v; v++) for (let h = 0; h < c.h; h++) decodeBlock(c, ((my * c.v + v) * c.bw + mx * c.h + h) * 64);
    }
  }
  // Skip to the next marker (end of this scan)
  while (p + 1 < d.length && !(d[p] === 0xff && d[p + 1] !== 0 && !(d[p + 1]! >= 0xd0 && d[p + 1]! <= 0xd7))) p++;
  return p;
}

/** Dequantises, inverse-DCTs, upsamples and converts colour. */
function toRgba(comps: Component[], qt: Int32Array[], fullW: number, fullH: number, hmax: number, vmax: number, adobe: number, scaleDenom: JpegScale): DecodedImage {
  // A reduced decode makes N × N samples of every block (N = 8 / scaleDenom) and a picture of that many pixels
  const N = 8 / scaleDenom;
  const w = Math.ceil(fullW / scaleDenom), h = Math.ceil(fullH / scaleDenom);
  // Scratch for the inverse DCT, shared by every block (the transform writes what it reads, so nothing carries over)
  const tmp = new Float32Array(64), pass = new Float32Array(64), rows = new Int32Array(8), lasts = new Int32Array(8);
  const planes = comps.map((c) => {
    // Missing quantisation table: identity
    const q = qt[c.tq] ?? new Int32Array(64).fill(1);
    // A subsampled component gets proportionally more samples per block, so that one of its samples covers the same picture area as
    // one reduced pixel (a half-width chroma plane at 1/4 size has 4 samples per block, not 2); where that is not a power of two up
    // to 8 it keeps N per block and is read at its own ratio
    const sx = c.h / hmax, sy = c.v / vmax;
    const per = (ratio: number): number => { const r = N / ratio; return r === 1 || r === 2 || r === 4 || r === 8 ? r : N; };
    const nx = N < 8 ? per(sx) : 8, ny = N < 8 ? per(sy) : 8;
    const pw = c.bw * nx, plane = new Uint8Array(pw * c.bh * ny);
    // Dequantise and inverse-DCT each 8x8 block into the plane, level-shifted by 128
    for (let by = 0; by < c.bh; by++) for (let bx = 0; bx < c.bw; bx++) {
      const off = (by * c.bw + bx) * 64;
      // Reduced: the block's coefficients go through the reduction matrices to nx × ny samples
      if (N < 8) { reducedBlock(c.blocks, off, q, nx, ny, tmp, pass, plane, pw, bx * nx, by * ny); continue; }
      for (let i = 0; i < 64; i++) tmp[i] = c.blocks[off + i]! * q[i]!;
      // A flat block (DC only, or empty) is one value: it is written as eight rows of eight equal bytes
      if (idct8x8(tmp, pass, rows, lasts)) {
        const v = Math.min(255, Math.max(0, Math.round(tmp[0]! + 128)));
        for (let y = 0; y < 8; y++) { const at = (by * 8 + y) * pw + bx * 8; plane.fill(v, at, at + 8); }
        continue;
      }
      for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) plane[(by * 8 + y) * pw + bx * 8 + x] = Math.min(255, Math.max(0, Math.round(tmp[y * 8 + x]! + 128)));
    }
    // Where a reduced output pixel finds its sample: the plane's samples per reduced pixel (1 when it was made to match)
    return { plane, pw, sx: (sx * nx) / N, sy: (sy * ny) / N };
  });
  const out = new Uint8Array(w * h * 4);
  // Colour transform: 3 components are YCbCr unless Adobe says RGB; 4 are CMYK or YCCK (Adobe transform 2)
  const n = comps.length;
  const ycc = n === 3 ? adobe !== 0 : n === 4 && adobe === 2;
  // Each plane is read at its subsampling ratio (nearest neighbour): the source column of a pixel depends on x alone and the
  // source row on y alone, so both are worked out once per column and once per row, not once per pixel
  const cols = planes.map((pl) => { const a = new Int32Array(w); for (let x = 0; x < w; x++) a[x] = Math.floor(x * pl.sx); return a; });
  const rowAt = (pl: { readonly sy: number; readonly pw: number }, y: number): number => Math.floor(y * pl.sy) * pl.pw;
  const p0 = planes[0]!, p1 = planes[1], p2 = planes[2], p3 = planes[3];
  const c0 = cols[0]!, c1 = cols[1], c2 = cols[2], c3 = cols[3];
  const clamp = (v: number): number => Math.min(255, Math.max(0, Math.round(v)));
  // The common case first: three components, no per-pixel decisions (YCbCr or RGB is fixed for the whole picture)
  if (n === 3) {
    const pl0 = p0.plane, pl1 = p1!.plane, pl2 = p2!.plane, col1 = c1!, col2 = c2!;
    for (let y = 0; y < h; y++) {
      const r0 = rowAt(p0, y), r1 = rowAt(p1!, y), r2 = rowAt(p2!, y);
      let o = y * w * 4;
      for (let x = 0; x < w; x++, o += 4) {
        // A sample outside its plane (a damaged header) reads as 0, as it always did
        const s0 = pl0[r0 + c0[x]!] ?? 0, s1 = pl1[r1 + col1[x]!] ?? 0, s2 = pl2[r2 + col2[x]!] ?? 0;
        if (ycc) {
          const cb = s1 - 128, cr = s2 - 128;
          out[o] = clamp(s0 + 1.402 * cr); out[o + 1] = clamp(s0 - 0.344136 * cb - 0.714136 * cr); out[o + 2] = clamp(s0 + 1.772 * cb);
        } else { out[o] = clamp(s0); out[o + 1] = clamp(s1); out[o + 2] = clamp(s2); }
        out[o + 3] = 255;
      }
    }
    return { width: w, height: h, rgba: out };
  }
  for (let y = 0; y < h; y++) {
    const r0 = rowAt(p0, y), r1 = p1 ? rowAt(p1, y) : 0, r2 = p2 ? rowAt(p2, y) : 0, r3 = p3 ? rowAt(p3, y) : 0;
    let o = y * w * 4;
    for (let x = 0; x < w; x++, o += 4) {
      // A sample outside its plane (a damaged header) reads as 0, as it always did
      const s0 = p0.plane[r0 + c0[x]!] ?? 0;
      let r = s0, g = s0, b = s0;
      if (n >= 3) {
        const s1 = p1!.plane[r1 + c1![x]!] ?? 0, s2 = p2!.plane[r2 + c2![x]!] ?? 0;
        if (ycc) { const Y = s0, cb = s1 - 128, cr = s2 - 128; r = Y + 1.402 * cr; g = Y - 0.344136 * cb - 0.714136 * cr; b = Y + 1.772 * cb; }
        else { r = s0; g = s1; b = s2; }
        if (n === 4) {
          // Adobe stores CMYK inverted; K darkens every channel
          const k = (p3!.plane[r3 + c3![x]!] ?? 0) / 255;
          r = (adobe >= 0 ? r : 255 - r) * k; g = (adobe >= 0 ? g : 255 - g) * k; b = (adobe >= 0 ? b : 255 - b) * k;
        }
      }
      out[o] = clamp(r); out[o + 1] = clamp(g); out[o + 2] = clamp(b); out[o + 3] = 255;
    }
  }
  return { width: w, height: h, rgba: out };
}

/**
 * The 1-D reduction matrices: row k of `REDUCE[n]` (n samples per 8, n = 1, 2, 4, 8) holds the weights that turn the block's 8
 * dequantised coefficients of one axis into the average of the 8 / n samples the full inverse DCT would make there, i.e. the
 * inverse DCT and the box filter folded into one step: M[k][u] = c(u) / 2 · mean over x of cos((2x + 1) · u · π / 16). The
 * transform of a block at 1/2, 1/4 or 1/8 size is therefore the box reduction of the full decode, without making the full-size pixels.
 */
const REDUCE: Readonly<Record<number, Float32Array>> = (() => {
  // The matrix for n output samples per axis, as 32-bit floats (the arithmetic of the block transform)
  const make = (n: number): Float32Array => {
    // 1. Each output sample covers `per` of the 8 full-size samples
    const per = 8 / n, m = new Float32Array(n * 8);
    for (let k = 0; k < n; k++) for (let u = 0; u < 8; u++) {
      // 2. The mean of the basis function over those samples, scaled as the inverse DCT scales it
      let sum = 0;
      for (let x = k * per; x < (k + 1) * per; x++) sum += Math.cos(((2 * x + 1) * u * Math.PI) / 16);
      m[k * 8 + u] = ((u === 0 ? Math.SQRT1_2 : 1) / 2) * (sum / per);
    }
    return m;
  };
  // One matrix per number of samples a reduced block makes (8 is the full-size transform's own basis)
  return { 1: make(1), 2: make(2), 4: make(4), 8: make(8) };
})();

/**
 * One block at a reduced size: its dequantised coefficients go through the reduction matrix of each axis (horizontal first, then
 * vertical), giving `nx` × `ny` samples that are level-shifted by 128, rounded and clamped into the plane at (px, py). A block with
 * only a DC coefficient is one value and is written without any arithmetic.
 */
function reducedBlock(blocks: Int16Array, off: number, q: Int32Array, nx: number, ny: number, coef: Float32Array, pass: Float32Array, plane: Uint8Array, pw: number, px: number, py: number): void {
  // 1. Dequantise, and note the last row with any coefficient (the rows below contribute nothing)
  let last = -1, ac = false;
  for (let v = 0; v < 8; v++) {
    let any = false;
    for (let u = 0; u < 8; u++) { const c = blocks[off + v * 8 + u]! * q[v * 8 + u]!; coef[v * 8 + u] = c; if (c !== 0) { any = true; if (v > 0 || u > 0) ac = true; } }
    if (any) last = v;
  }
  // 2. Flat block: every sample is the block mean (the DC coefficient over 8)
  if (!ac) {
    const flat = Math.min(255, Math.max(0, Math.round(Math.fround(coef[0]! / 8) + 128)));
    for (let y = 0; y < ny; y++) plane.fill(flat, (py + y) * pw + px, (py + y) * pw + px + nx);
    return;
  }
  const mx = REDUCE[nx]!, my = REDUCE[ny]!;
  // 3. Horizontal pass: each coefficient row becomes nx samples
  for (let v = 0; v <= last; v++) for (let k = 0; k < nx; k++) {
    let s = 0;
    for (let u = 0; u < 8; u++) s += mx[k * 8 + u]! * coef[v * 8 + u]!;
    pass[v * nx + k] = s;
  }
  // 4. Vertical pass over the rows that exist, then the level shift, rounding and clamping into the plane
  for (let x = 0; x < nx; x++) for (let y = 0; y < ny; y++) {
    let s = 0;
    for (let v = 0; v <= last; v++) s += my[y * 8 + v]! * pass[v * nx + x]!;
    plane[(py + y) * pw + px + x] = Math.min(255, Math.max(0, Math.round(Math.fround(s) + 128)));
  }
}

/** The 1-D basis of the inverse DCT: c(u) · cos((2x + 1) · u · π / 16), rounded to 32-bit floats once (it never changes). */
const COS = (() => {
  const t = new Float32Array(64);
  for (let x = 0; x < 8; x++) for (let u = 0; u < 8; u++) t[x * 8 + u] = (u === 0 ? Math.SQRT1_2 : 1) * Math.cos(((2 * x + 1) * u * Math.PI) / 16);
  return t;
})();

/**
 * Separable floating-point 8×8 inverse DCT in place; `t` is scratch for the row pass, `rows` and `lasts` for the live rows and the
 * last live coefficient of each. Adding a zero product changes no sum, so a row of zeros transforms to zeros and the trailing
 * zeros of a row add nothing: they are skipped. The same bytes, a fraction of the work (a photograph's blocks have few live
 * coefficients). Returns true for a flat block (only the DC coefficient, or none): every sample then equals `b[0]`.
 */
function idct8x8(b: Float32Array, t: Float32Array, rows: Int32Array, lasts: Int32Array): boolean {
  // 1. Which rows hold a non-zero coefficient, and where the last one of each sits
  let nz = 0;
  for (let y = 0; y < 8; y++) {
    const o = y * 8;
    const last = b[o + 7] !== 0 ? 7 : b[o + 6] !== 0 ? 6 : b[o + 5] !== 0 ? 5 : b[o + 4] !== 0 ? 4 : b[o + 3] !== 0 ? 3 : b[o + 2] !== 0 ? 2 : b[o + 1] !== 0 ? 1 : b[o] !== 0 ? 0 : -1;
    if (last >= 0) { rows[nz] = y; lasts[nz] = last; nz++; }
  }
  // 2. Empty block: every output is zero (b is all zeros already)
  if (nz === 0) return true;
  // 3. DC only: both passes reduce to one product each, rounded to 32 bits where the full transform stores to a Float32Array
  if (nz === 1 && rows[0] === 0 && lasts[0] === 0) {
    const row = Math.fround((COS[0]! * b[0]!) / 2);
    b[0] = Math.fround((COS[0]! * row) / 2);
    return true;
  }
  // 4. Rows pass, only for live rows and up to their last live coefficient
  for (let k = 0; k < nz; k++) {
    const y = rows[k]!, last = lasts[k]!;
    for (let x = 0; x < 8; x++) { let s = 0; for (let u = 0; u <= last; u++) s += COS[x * 8 + u]! * b[y * 8 + u]!; t[y * 8 + x] = s / 2; }
  }
  // 5. Columns pass: the sum runs over the live rows only, in the same ascending order as the full sum
  for (let x = 0; x < 8; x++) for (let y = 0; y < 8; y++) {
    let s = 0;
    for (let k = 0; k < nz; k++) { const v = rows[k]!; s += COS[y * 8 + v]! * t[v * 8 + x]!; }
    b[y * 8 + x] = s / 2;
  }
  return false;
}
