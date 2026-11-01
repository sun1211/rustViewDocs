// PNG decoder (all colour types, bit depths 1-16, Adam7 interlace, tRNS). Inflate via fflate.

import { unzlibSync } from "fflate";
import type { DecodedImage } from "./types.js";

const SIG = [137, 80, 78, 71, 13, 10, 26, 10];

/** Decodes a PNG to straight-alpha RGBA, or undefined when invalid or above `maxPixels`. */
export function decodePng(b: Uint8Array, maxPixels: number): DecodedImage | undefined {
  // Signature check, then walk the chunks
  if (b.length < 33 || !SIG.every((v, i) => b[i] === v)) return undefined;
  const u32 = (o: number): number => ((b[o]! << 24) | (b[o + 1]! << 16) | (b[o + 2]! << 8) | b[o + 3]!) >>> 0;
  let w = 0, h = 0, depth = 0, ctype = 0, interlace = 0;
  let palette: Uint8Array | undefined, trns: Uint8Array | undefined;
  const idat: Uint8Array[] = [];
  // 1. Walk chunks: length, type, data, CRC (CRC is not verified: damaged files still show what they can)
  for (let p = 8; p + 8 <= b.length;) {
    const len = u32(p), type = String.fromCharCode(b[p + 4]!, b[p + 5]!, b[p + 6]!, b[p + 7]!);
    const data = b.subarray(p + 8, Math.min(b.length, p + 8 + len));
    if (type === "IHDR") { w = u32(p + 8); h = u32(p + 12); depth = b[p + 16]!; ctype = b[p + 17]!; interlace = b[p + 20]!; }
    else if (type === "PLTE") palette = data;
    else if (type === "tRNS") trns = data;
    else if (type === "IDAT") idat.push(data);
    else if (type === "IEND") break;
    p += 12 + len;
  }
  // 2. Check the size before allocating anything
  // Size limit and a supported bit depth / colour type
  if (!w || !h || w * h > maxPixels || ![1, 2, 4, 8, 16].includes(depth)) return undefined;
  const channels = ({ 0: 1, 2: 3, 3: 1, 4: 2, 6: 4 } as Record<number, number>)[ctype];
  if (!channels) return undefined;
  let raw: Uint8Array;
  // Concatenate the IDAT chunks and inflate them as one zlib stream
  try {
    const all = new Uint8Array(idat.reduce((a, c) => a + c.length, 0));
    let o = 0;
    for (const c of idat) { all.set(c, o); o += c.length; }
    raw = unzlibSync(all);
  } catch {
    return undefined;
  }
  // RGBA output; bytes per pixel for the filters (at least one)
  const out = new Uint8Array(w * h * 4);
  const bpp = Math.max(1, (channels * depth) >> 3);
  let pos = 0;
  // 3. One pass (or seven Adam7 passes): unfilter rows, then convert pixels to RGBA
  const passes = interlace ? [[0, 0, 8, 8], [4, 0, 8, 8], [0, 4, 4, 8], [2, 0, 4, 4], [0, 2, 2, 4], [1, 0, 2, 2], [0, 1, 1, 2]] : [[0, 0, 1, 1]];
  for (const [x0, y0, dx, dy] of passes as [number, number, number, number][]) {
    const pw = Math.ceil((w - x0) / dx), ph = Math.ceil((h - y0) / dy);
    if (pw <= 0 || ph <= 0) continue;
    const stride = Math.ceil((pw * channels * depth) / 8);
    let prev = new Uint8Array(stride);
    // Each scanline: filter byte, unfilter against the previous line, then write its pixels
    for (let y = 0; y < ph; y++) {
      if (pos + 1 + stride > raw.length) return { width: w, height: h, rgba: out };
      const filter = raw[pos]!;
      const line = raw.slice(pos + 1, pos + 1 + stride);
      pos += 1 + stride;
      unfilter(line, prev, bpp, filter);
      for (let x = 0; x < pw; x++) writePixel(out, ((y0 + y * dy) * w + x0 + x * dx) * 4, line, x, ctype, depth, palette, trns);
      prev = line;
    }
  }
  return { width: w, height: h, rgba: out };
}

/** Reverses a PNG row filter in place (None, Sub, Up, Average, Paeth). */
function unfilter(line: Uint8Array, prev: Uint8Array, bpp: number, f: number): void {
  // Filters: none, sub, up, average, Paeth; each byte is predicted from its neighbours
  for (let i = 0; i < line.length; i++) {
    const a = i >= bpp ? line[i - bpp]! : 0, up = prev[i] ?? 0, c = i >= bpp ? prev[i - bpp] ?? 0 : 0;
    let v = 0;
    if (f === 1) v = a; else if (f === 2) v = up; else if (f === 3) v = (a + up) >> 1;
    else if (f === 4) { const p = a + up - c, pa = Math.abs(p - a), pb = Math.abs(p - up), pc = Math.abs(p - c); v = pa <= pb && pa <= pc ? a : pb <= pc ? up : c; }
    // Add the prediction modulo 256, in place
    line[i] = (line[i]! + v) & 255;
  }
}

/** Reads sample `n` of a row at the given bit depth, scaled to 0..255. */
function sample(line: Uint8Array, n: number, depth: number): number {
  if (depth === 8) return line[n]!;
  if (depth === 16) return line[n * 2]!;
  // Sub-byte samples are packed MSB first
  const per = 8 / depth, byte = line[Math.floor(n / per)] ?? 0, shift = 8 - depth * ((n % per) + 1);
  const v = (byte >> shift) & ((1 << depth) - 1);
  return Math.round((v * 255) / ((1 << depth) - 1));
}

/** Writes one RGBA pixel from a row according to the colour type. */
function writePixel(out: Uint8Array, o: number, line: Uint8Array, x: number, ctype: number, depth: number, palette?: Uint8Array, trns?: Uint8Array): void {
  // Grey, RGB, palette, grey+alpha and RGBA, at the given bit depth; tRNS supplies alpha
  switch (ctype) {
    case 0: { const g = sample(line, x, depth); out[o] = out[o + 1] = out[o + 2] = g; out[o + 3] = trns && trns.length >= 2 && g === sample(trns, 0, 16 === depth ? 16 : 8) ? 0 : 255; break; }
    case 2: { out[o] = sample(line, x * 3, depth); out[o + 1] = sample(line, x * 3 + 1, depth); out[o + 2] = sample(line, x * 3 + 2, depth); out[o + 3] = 255; break; }
    case 3: {
      // Palette index (raw value, not scaled), alpha from tRNS
      const per = 8 / depth, byte = line[Math.floor(x / per)] ?? 0;
      const idx = depth === 8 ? line[x]! : (byte >> (8 - depth * ((x % per) + 1))) & ((1 << depth) - 1);
      out[o] = palette?.[idx * 3] ?? 0; out[o + 1] = palette?.[idx * 3 + 1] ?? 0; out[o + 2] = palette?.[idx * 3 + 2] ?? 0; out[o + 3] = trns?.[idx] ?? 255;
      break;
    }
    case 4: { const g = sample(line, x * 2, depth); out[o] = out[o + 1] = out[o + 2] = g; out[o + 3] = sample(line, x * 2 + 1, depth); break; }
    default: { out[o] = sample(line, x * 4, depth); out[o + 1] = sample(line, x * 4 + 1, depth); out[o + 2] = sample(line, x * 4 + 2, depth); out[o + 3] = sample(line, x * 4 + 3, depth); }
  }
}
