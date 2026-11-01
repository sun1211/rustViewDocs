// BMP decoder: uncompressed 24- and 32-bit bitmaps (the forms Office embeds).

import type { DecodedImage } from "./types.js";

/** Decodes a BMP, or undefined when unsupported, invalid or too large. */
export function decodeBmp(b: Uint8Array, maxPixels: number): DecodedImage | undefined {
  // "BM" header with a BITMAPINFOHEADER
  if (b.length < 54 || b[0] !== 0x42 || b[1] !== 0x4d) return undefined;
  const u32 = (o: number): number => ((b[o] ?? 0) | ((b[o + 1] ?? 0) << 8) | ((b[o + 2] ?? 0) << 16) | ((b[o + 3] ?? 0) << 24)) >>> 0;
  const i32 = (o: number): number => u32(o) | 0;
  const off = u32(10), w = i32(18), hRaw = i32(22), bpp = (b[28] ?? 0) | ((b[29] ?? 0) << 8), comp = u32(30);
  const h = Math.abs(hRaw);
  // Only BI_RGB (and BI_BITFIELDS for 32-bit, assumed BGRA) are supported
  if (w <= 0 || h <= 0 || w * h > maxPixels || (bpp !== 24 && bpp !== 32) || (comp !== 0 && comp !== 3)) return undefined;
  const stride = Math.ceil((w * bpp) / 32) * 4;
  const out = new Uint8Array(w * h * 4);
  for (let y = 0; y < h; y++) {
    // Positive height means bottom-up rows
    const src = off + (hRaw > 0 ? h - 1 - y : y) * stride;
    for (let x = 0; x < w; x++) {
      const s = src + x * (bpp / 8), d = (y * w + x) * 4;
      out[d] = b[s + 2] ?? 0; out[d + 1] = b[s + 1] ?? 0; out[d + 2] = b[s] ?? 0; out[d + 3] = bpp === 32 && comp === 3 ? b[s + 3] ?? 255 : 255;
    }
  }
  return { width: w, height: h, rgba: out };
}
