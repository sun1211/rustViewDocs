// Reducing a picture before it is drawn smaller than it is. Sampling a large image at its output pixels (bilinear looks at four source pixels) skips most of
// what lies between them, which shows as speckle and jagged edges; averaging whole blocks first (a box filter) keeps what each output pixel covers.

/** A straight-alpha RGBA picture. */
export interface Picture { readonly width: number; readonly height: number; readonly rgba: Uint8Array }

/**
 * A cache of reduced copies: returns the copy kept for this picture and factor pair, or makes it with `make` and keeps it. The caller
 * owns it (the engine's picture cache, which has a byte budget); without one a reduction is made again every time it is needed.
 */
export type ReducedCopies = (img: Picture, bx: number, by: number, make: () => Picture) => Picture;

/** Most source pixels one reduction reads (a guard against a hostile picture size); larger ones are not reduced. */
const MAX_SOURCE_PIXELS = 128 * 1024 * 1024;

/**
 * The picture averaged in blocks of `fx` × `fy` pixels (alpha-weighted, so transparent pixels do not darken the edges), or the picture itself when no
 * reduction applies. The result is `floor(width / fx)` × `floor(height / fy)` pixels. `cached` keeps the copy between draws.
 */
export function reduceBox(img: Picture, fx: number, fy: number, cached?: ReducedCopies): Picture {
  // 1. Nothing to do for factors below two, tiny pictures or absurd sizes
  const bx = Math.max(1, Math.floor(fx)), by = Math.max(1, Math.floor(fy));
  if ((bx === 1 && by === 1) || img.width * img.height > MAX_SOURCE_PIXELS || img.width < bx || img.height < by) return img;
  // 2. The caller's cache (if any) keeps the copy for this picture and factor pair
  return cached ? cached(img, bx, by, () => averageBlocks(img, bx, by)) : averageBlocks(img, bx, by);
}

/** The block averages of a picture: each output pixel is the alpha-weighted mean of a bx × by block of the source. */
function averageBlocks(img: Picture, bx: number, by: number): Picture {
  // 1. The reduced size and the destination
  const w = Math.floor(img.width / bx), h = Math.floor(img.height / by);
  const out = new Uint8Array(w * h * 4);
  const d = img.rgba;
  const blockArea = bx * by;
  // 2. Each output pixel sums the alpha-weighted colours of its bx × by block, row by row
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      let r = 0, g = 0, b = 0, a = 0;
      for (let j = 0; j < by; j++) {
        let o = ((y * by + j) * img.width + x * bx) * 4;
        for (let i = 0; i < bx; i++, o += 4) { const wa = d[o + 3]!; r += d[o]! * wa; g += d[o + 1]! * wa; b += d[o + 2]! * wa; a += wa; }
      }
      const p = (y * w + x) * 4;
      // Colours weighted by alpha; the alpha itself is the plain average
      if (a > 0) { out[p] = Math.round(r / a); out[p + 1] = Math.round(g / a); out[p + 2] = Math.round(b / a); }
      out[p + 3] = Math.round(a / blockArea);
    }
  }
  // 3. The reduced picture
  return { width: w, height: h, rgba: out };
}
