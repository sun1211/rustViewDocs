// Gaussian blur of pixel layers: three box passes per axis (the standard approximation of a Gaussian by repeated box
// filters), on premultiplied float planes so colours do not bleed from transparent pixels. Pixels outside the layer count
// as transparent, so callers leave a margin of about three sigma around the content.
// Engine: $VECTORCRAFT render fx/pixels.rs (σ = radius / 2 in pixels), effects::pixel::gaussian_rgba.

/** Most pixels one blur may touch (a layer is a tile of a page; bigger ones are left unblurred). */
export const MAX_BLUR_PIXELS = 16 * 1024 * 1024;

/** Sizes of the three boxes whose repeated application approximates a Gaussian of `sigma` (Kutskir's "boxes for Gauss"). */
function boxSizes(sigma: number): [number, number, number] {
  // 1. Ideal width of a box for three passes, then the nearest odd integers below and above it
  const ideal = Math.sqrt((12 * sigma * sigma) / 3 + 1);
  let lower = Math.floor(ideal);
  if (lower % 2 === 0) lower--;
  const upper = lower + 2;
  // 2. How many of the three boxes use the smaller width
  const m = Math.round((12 * sigma * sigma - 3 * lower * lower - 12 * lower - 9) / (-4 * lower - 4));
  return [m > 0 ? lower : upper, m > 1 ? lower : upper, m > 2 ? lower : upper];
}

/** One box pass along rows (`stride` 1) or columns (`stride` = row length) of a plane, radius `r`, zero outside. */
function boxPass(src: Float32Array, dst: Float32Array, lines: number, length: number, lineStep: number, stride: number, r: number): void {
  const scale = 1 / (2 * r + 1);
  for (let line = 0; line < lines; line++) {
    const base = line * lineStep;
    // 1. The window starts covering [-r, r] around index 0: indexes below 0 add nothing
    let sum = 0;
    for (let i = 0; i <= r && i < length; i++) sum += src[base + i * stride]!;
    // 2. Slide: add the entering sample, drop the leaving one
    for (let i = 0; i < length; i++) {
      dst[base + i * stride] = sum * scale;
      const enter = i + r + 1, leave = i - r;
      if (enter < length) sum += src[base + enter * stride]!;
      if (leave >= 0) sum -= src[base + leave * stride]!;
    }
  }
}

/** Blurs a plane in place with a Gaussian of `sigma` pixels (three box passes on each axis). */
export function blurPlane(plane: Float32Array, w: number, h: number, sigma: number): void {
  // A sigma below a twentieth of a pixel changes nothing visible
  if (!(sigma > 0.05) || w === 0 || h === 0 || w * h > MAX_BLUR_PIXELS) return;
  const scratch = new Float32Array(plane.length);
  const radii = boxSizes(Math.min(sigma, 1e4)).map((s) => (s - 1) / 2);
  // Each radius is one row pass (plane to scratch) and one column pass (scratch back to plane)
  for (const r of radii) {
    boxPass(plane, scratch, h, w, w, 1, r);
    boxPass(scratch, plane, w, h, 1, w, r);
  }
}

/** The alpha channel of straight RGBA as a 0..1 float plane. */
export function alphaPlane(rgba: Uint8Array, w: number, h: number): Float32Array {
  // One float per pixel, read from every fourth byte
  const out = new Float32Array(w * h);
  for (let i = 0; i < out.length; i++) out[i] = rgba[i * 4 + 3]! / 255;
  return out;
}

/** Blurs straight-alpha RGBA with a Gaussian of `sigma` pixels; returns a new array (the input is left alone). */
export function blurRgba(rgba: Uint8Array, w: number, h: number, sigma: number): Uint8Array {
  // 1. Premultiplied planes (colour times alpha) so transparent pixels carry no colour into the blur
  const n = w * h;
  if (!(sigma > 0.05) || n === 0 || n > MAX_BLUR_PIXELS) return rgba;
  const planes = [0, 1, 2, 3].map(() => new Float32Array(n));
  for (let i = 0; i < n; i++) {
    const a = rgba[i * 4 + 3]! / 255;
    planes[0]![i] = (rgba[i * 4]! / 255) * a; planes[1]![i] = (rgba[i * 4 + 1]! / 255) * a; planes[2]![i] = (rgba[i * 4 + 2]! / 255) * a; planes[3]![i] = a;
  }
  // 2. Blur every plane
  for (const p of planes) blurPlane(p, w, h, sigma);
  // 3. Back to straight alpha
  const out = new Uint8Array(n * 4);
  for (let i = 0; i < n; i++) {
    const a = planes[3]![i]!;
    if (a <= 1 / 512) continue;
    out[i * 4] = Math.min(255, Math.round((planes[0]![i]! / a) * 255)); out[i * 4 + 1] = Math.min(255, Math.round((planes[1]![i]! / a) * 255));
    out[i * 4 + 2] = Math.min(255, Math.round((planes[2]![i]! / a) * 255)); out[i * 4 + 3] = Math.min(255, Math.round(a * 255));
  }
  return out;
}

/** The plane grown (positive `r`, a maximum filter) or shrunk (negative, a minimum filter) by `r` pixels with a square window, in two separable passes. */
export function morph(plane: Float32Array, w: number, h: number, r: number): Float32Array {
  const k = Math.min(64, Math.round(Math.abs(r)));
  // Return early for the degenerate or already-answered case
  if (k < 1 || w === 0 || h === 0) return plane;
  const grow = r > 0;
  const pick = (a: number, b: number): number => (grow ? Math.max(a, b) : Math.min(a, b));
  // Prepare edge
  const edge = grow ? 0 : 1;
  const pass = (src: Float32Array, horizontal: boolean): Float32Array => {
    // Each output is the extreme of its window; outside the plane counts as empty (grow) or full (shrink)
    const out = new Float32Array(src.length);
    // Walk the items in turn
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      let v = grow ? 0 : 1;
      for (let d = -k; d <= k; d++) {
        const xx = horizontal ? x + d : x, yy = horizontal ? y : y + d;
        v = pick(v, xx < 0 || yy < 0 || xx >= w || yy >= h ? edge : src[yy * w + xx]!);
      }
      out[y * w + x] = v;
    }
    return out;
  };
  return pass(pass(plane, true), false);
}
