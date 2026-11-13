// Image decoding dispatch with a pixel budget (check before allocating, convention §11.2).

import { decodeBmp } from "./bmp.js";
import { decodeGif } from "./gif.js";
import { decodeJpeg, type JpegScale } from "./jpeg.js";
import { decodePng } from "./png.js";

import type { DecodedImage } from "./types.js";

export type { DecodedImage };

/** Largest image (pixels) decoded for display. */
export const MAX_IMAGE_PIXELS = 40_000_000;

/**
 * Decodes by content signature (the MIME type in the file can be wrong). A JPEG can be decoded at 1/2, 1/4 or 1/8 size (`scaleDenom`,
 * see `decodeJpeg`); every other format is decoded in full whatever is asked.
 */
export function decodeImage(bytes: Uint8Array, maxPixels = MAX_IMAGE_PIXELS, scaleDenom: JpegScale = 1): DecodedImage | undefined {
  // Signatures: PNG, JPEG, GIF, BMP
  if (bytes[0] === 0x89 && bytes[1] === 0x50) return decodePng(bytes, maxPixels);
  if (bytes[0] === 0xff && bytes[1] === 0xd8) return decodeJpeg(bytes, maxPixels, scaleDenom);
  if (bytes[0] === 0x47 && bytes[1] === 0x49) return decodeGif(bytes, maxPixels);
  if (bytes[0] === 0x42 && bytes[1] === 0x4d) return decodeBmp(bytes, maxPixels);
  return undefined;
}

/**
 * The reduction (1, 2, 4 or 8) at which a picture is decoded when it is drawn into a box of `deviceW` × `deviceH` device pixels: the
 * largest one that keeps at least one source pixel for every device pixel and leaves the painter the same kind of work as before
 * (see `reductionOf`). Sizes are those of the part of the picture that shows (a `crop` hides the rest). Only JPEGs can be decoded
 * reduced; anything else, and anything that cannot be sized, is 1.
 */
export function reductionFor(bytes: Uint8Array, deviceW: number, deviceH: number, crop?: { readonly l: number; readonly t: number; readonly r: number; readonly b: number }): JpegScale {
  // 1. Only JPEGs decode at a reduced size
  if (bytes[0] !== 0xff || bytes[1] !== 0xd8) return 1;
  const size = imageSize(bytes);
  if (!size || !(deviceW > 0) || !(deviceH > 0)) return 1;
  // 2. Source pixels per device pixel along each axis, over the part of the picture that shows (a crop hides the rest)
  const fx = (size.w * Math.max(0, 1 - (crop?.l ?? 0) - (crop?.r ?? 0))) / deviceW, fy = (size.h * Math.max(0, 1 - (crop?.t ?? 0) - (crop?.b ?? 0))) / deviceH;
  return reductionOf(fx, fy);
}

/**
 * The reduction for a picture that has `fx` × `fy` source pixels per device pixel. Drawn smaller than it is, the painter averages
 * whole blocks of `floor(f)` pixels on each axis and then samples bilinearly. A decode at 1/d followed by the painter's own averaging
 * of `floor(f / d)` gives the very same block size, `d · floor(f / d) = floor(f)`, when d divides `floor(f)`; the result is then
 * today's output apart from the rounding inside the transform. A d that does not divide it would average a different block (16
 * instead of 17), which is a different filter, so the picture is decoded in full instead. The choice is the largest of 8, 4 and 2
 * that divides the block size of both axes; 1 when none does, and 1 for every draw whose block is under `MIN_REDUCED_BLOCK`.
 */
export function reductionOf(fx: number, fy: number = fx): JpegScale {
  // The painter's block size on each axis
  const bx = Math.floor(fx), by = Math.floor(fy);
  // Page-sized draws are never reduced (see `MIN_REDUCED_BLOCK`)
  if (bx < MIN_REDUCED_BLOCK || by < MIN_REDUCED_BLOCK) return 1;
  for (const d of [8, 4, 2] as const) {
    if (bx % d === 0 && by % d === 0) return d;
  }
  return 1;
}

/**
 * The smallest painter block size (source pixels per device pixel, whole) at which a picture is decoded reduced: overviews and
 * thumbnails. A page-sized draw is zoomed in and out, and every step to a block size with another divisor would decode the picture
 * again (measured on a photo document: a zoom step took 718 ms instead of 97 ms), and a page decoded reduced is decoded again in full
 * for the next zoom level; an overview has one size for as long as it is shown, so reducing it is a pure gain.
 */
export const MIN_REDUCED_BLOCK = 8;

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
