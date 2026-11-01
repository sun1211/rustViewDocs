// GIF decoder: first frame only (animated GIFs show frame 1, as DeckCraft does without gif_times).

import type { DecodedImage } from "./types.js";

/** Decodes the first frame of a GIF, or undefined when invalid or too large. */
export function decodeGif(b: Uint8Array, maxPixels: number): DecodedImage | undefined {
  // Header and logical screen size, capped by maxPixels
  if (b.length < 13 || String.fromCharCode(b[0]!, b[1]!, b[2]!) !== "GIF") return undefined;
  const u16 = (o: number): number => (b[o] ?? 0) | ((b[o + 1] ?? 0) << 8);
  const w = u16(6), h = u16(8);
  if (!w || !h || w * h > maxPixels) return undefined;
  let p = 13, gct: Uint8Array | undefined, transparent = -1;
  // Global colour table follows the screen descriptor when flagged
  if (b[10]! & 0x80) { const n = 3 * (1 << ((b[10]! & 7) + 1)); gct = b.subarray(p, p + n); p += n; }
  // Walk blocks: extensions (graphic control gives transparency), then the first image
  while (p < b.length) {
    const block = b[p++];
    if (block === 0x21) {
      // Extension: graphic control extension carries the transparent index
      const label = b[p++];
      if (label === 0xf9 && (b[p + 1]! & 1)) transparent = b[p + 4]!;
      while (p < b.length && b[p]! > 0) p += b[p]! + 1;
      p++;
    } else if (block === 0x2c) {
      const fx = u16(p), fy = u16(p + 2), fw = u16(p + 4), fh = u16(p + 6), flags = b[p + 8]!;
      p += 9;
      let ct = gct;
      if (flags & 0x80) { const n = 3 * (1 << ((flags & 7) + 1)); ct = b.subarray(p, p + n); p += n; }
      const minCode = b[p++] ?? 2;
      // Concatenate the image data sub-blocks
      const parts: number[] = [];
      while (p < b.length && b[p]! > 0) { const n = b[p]!; for (let i = 1; i <= n; i++) parts.push(b[p + i] ?? 0); p += n + 1; }
      const idx = lzw(Uint8Array.from(parts), minCode, fw * fh);
      // Paint the frame's indices into a canvas-sized RGBA buffer, honouring interlace and transparency
      const out = new Uint8Array(w * h * 4);
      const interlaced = (flags & 0x40) !== 0;
      const rows = interlaced ? interlaceOrder(fh) : Array.from({ length: fh }, (_, i) => i);
      for (let r = 0; r < fh; r++) for (let x = 0; x < fw; x++) {
        const ci = idx[r * fw + x] ?? 0, y = (rows[r] ?? r) + fy, xx = x + fx;
        if (xx >= w || y >= h || ci === transparent) continue;
        const o = (y * w + xx) * 4;
        out[o] = ct?.[ci * 3] ?? 0; out[o + 1] = ct?.[ci * 3 + 1] ?? 0; out[o + 2] = ct?.[ci * 3 + 2] ?? 0; out[o + 3] = 255;
      }
      return { width: w, height: h, rgba: out };
    } else break;
  }
  return undefined;
}

/** Row order of an interlaced GIF (passes 8/8, 8/4, 4/2, 2/1). */
function interlaceOrder(h: number): number[] {
  const out: number[] = [];
  for (const [start, step] of [[0, 8], [4, 8], [2, 4], [1, 2]] as const) for (let y = start; y < h; y += step) out.push(y);
  return out;
}

/** GIF LZW decompression producing at most `max` indices. */
function lzw(data: Uint8Array, minCode: number, max: number): Uint8Array {
  // Variable-width LZW: codes grow from minCode+1 bits up to 12; clear resets the table
  const out = new Uint8Array(max);
  const clear = 1 << minCode, eoi = clear + 1;
  let size = minCode + 1, next = eoi + 1, prev = -1, o = 0, bits = 0, acc = 0, i = 0;
  const prefix = new Int32Array(4096), suffix = new Uint8Array(4096), first = new Uint8Array(4096);
  for (let k = 0; k < clear; k++) { prefix[k] = -1; suffix[k] = k; first[k] = k; }
  const stack = new Uint8Array(4097);
  while (o < max) {
    // Read the next code (LSB-first bit packing)
    while (bits < size && i < data.length) { acc |= data[i++]! << bits; bits += 8; }
    if (bits < size) break;
    const code = acc & ((1 << size) - 1);
    acc >>= size; bits -= size;
    if (code === clear) { size = minCode + 1; next = eoi + 1; prev = -1; continue; }
    if (code === eoi) break;
    let c = code, sp = 0;
    // KwKwK case: the code is not in the table yet
    if (c >= next) { if (prev < 0) break; stack[sp++] = first[prev]!; c = prev; }
    while (c >= 0 && sp < 4096) { stack[sp++] = suffix[c]!; c = prefix[c]!; }
    while (sp > 0 && o < max) out[o++] = stack[--sp]!;
    if (prev >= 0 && next < 4096) { prefix[next] = prev; suffix[next] = stack[0]!; first[next] = first[prev]!; next++; if (next === 1 << size && size < 12) size++; }
    prev = code;
  }
  return out;
}
