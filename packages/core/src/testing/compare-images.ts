// Pixel comparison for golden-image tests (convention §2 image tests).

import type { Bitmap } from "../domain/models.js";

/** Result of comparing two bitmaps. */
export interface ImageDiff { readonly sameSize: boolean; readonly differentPixels: number; readonly ratio: number; readonly maxChannelDelta: number }

/** Counts pixels whose channels differ by more than `threshold` (0-255). Sizes must match to compare pixels. */
export function compareImages(a: Bitmap, b: Bitmap, threshold = 16): ImageDiff {
  // Different sizes cannot be compared pixel by pixel: report every pixel as different
  if (a.width !== b.width || a.height !== b.height) return { sameSize: false, differentPixels: a.width * a.height, ratio: 1, maxChannelDelta: 255 };
  let diff = 0, maxDelta = 0;
  for (let i = 0; i < a.rgba.length; i += 4) {
    // Largest channel difference of this pixel
    let d = 0;
    for (let c = 0; c < 4; c++) d = Math.max(d, Math.abs((a.rgba[i + c] ?? 0) - (b.rgba[i + c] ?? 0)));
    if (d > threshold) diff++;
    if (d > maxDelta) maxDelta = d;
  }
  const total = a.width * a.height;
  return { sameSize: true, differentPixels: diff, ratio: total ? diff / total : 0, maxChannelDelta: maxDelta };
}
