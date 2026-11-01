// Image decoding dispatch with a pixel budget (check before allocating, convention §11.2).

import { decodeBmp } from "./bmp.js";
import { decodeGif } from "./gif.js";
import { decodeJpeg } from "./jpeg.js";
import { decodePng } from "./png.js";

import type { DecodedImage } from "./types.js";

export type { DecodedImage };

/** Largest image (pixels) decoded for display. */
export const MAX_IMAGE_PIXELS = 40_000_000;

/** Decodes by content signature (the MIME type in the file can be wrong). */
export function decodeImage(bytes: Uint8Array, maxPixels = MAX_IMAGE_PIXELS): DecodedImage | undefined {
  // Signatures: PNG, JPEG, GIF, BMP
  if (bytes[0] === 0x89 && bytes[1] === 0x50) return decodePng(bytes, maxPixels);
  if (bytes[0] === 0xff && bytes[1] === 0xd8) return decodeJpeg(bytes, maxPixels);
  if (bytes[0] === 0x47 && bytes[1] === 0x49) return decodeGif(bytes, maxPixels);
  if (bytes[0] === 0x42 && bytes[1] === 0x4d) return decodeBmp(bytes, maxPixels);
  return undefined;
}

/** Reads width and height without decoding (for layout of pictures whose size is not stored). */
export function imageSize(b: Uint8Array): { readonly w: number; readonly h: number } | undefined {
  // PNG IHDR
  if (b[0] === 0x89 && b[1] === 0x50 && b.length > 24) return { w: ((b[16]! << 24) | (b[17]! << 16) | (b[18]! << 8) | b[19]!) >>> 0, h: ((b[20]! << 24) | (b[21]! << 16) | (b[22]! << 8) | b[23]!) >>> 0 };
  // GIF screen descriptor
  if (b[0] === 0x47 && b[1] === 0x49 && b.length > 10) return { w: b[6]! | (b[7]! << 8), h: b[8]! | (b[9]! << 8) };
  // JPEG: walk to the first SOF marker
  if (b[0] === 0xff && b[1] === 0xd8) {
    for (let p = 2; p + 9 < b.length;) {
      if (b[p] !== 0xff) { p++; continue; }
      const m = b[p + 1]!;
      if (m >= 0xc0 && m <= 0xcf && m !== 0xc4 && m !== 0xc8 && m !== 0xcc) return { w: (b[p + 7]! << 8) | b[p + 8]!, h: (b[p + 5]! << 8) | b[p + 6]! };
      p += 2 + ((b[p + 2]! << 8) | b[p + 3]!);
    }
  }
  return undefined;
}
