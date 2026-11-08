// Colour conversion for vector art: the authoring models (CMYK, Gray as ink, Lab) to display sRGB with the reference's
// profile-free formulas, hex parsing for effect parameters, and the OKLab mix of Perceptual gradients.
// Engine: $VECTORCRAFT color Color::to_rgb_uncalibrated, cms::naive_cmyk_to_rgb, cms::lab::lab_to_srgb, libraries::{oklab_to_srgb, srgb_to_oklab}.

/** Display colour, components 0..1. */
export type Rgb01 = readonly [number, number, number];

/** Clamps to 0..1 (NaN becomes 0). */
function clamp01(v: number): number {
  return Number.isFinite(v) ? Math.min(1, Math.max(0, v)) : 0;
}

/** CMYK (0..1 each) to sRGB with the naive formula `(1 − c)(1 − k)`. */
export function cmykToRgb(c: number, m: number, y: number, k: number): Rgb01 {
  // Each channel is what the ink leaves, scaled by what black leaves
  const kk = 1 - clamp01(k);
  return [(1 - clamp01(c)) * kk, (1 - clamp01(m)) * kk, (1 - clamp01(y)) * kk];
}

/** Gray as ink (0 white, 1 black) to sRGB: every channel `1 − k`. */
export function grayToRgb(k: number): Rgb01 {
  // Ink percentage, not light: 0 is paper white
  const v = 1 - clamp01(k);
  return [v, v, v];
}

/** sRGB transfer function (linear light to encoded). */
function encode(v: number): number {
  return v <= 0.0031308 ? 12.92 * v : 1.055 * Math.pow(v, 1 / 2.4) - 0.055;
}

/** CIE L*a*b* (D50) to sRGB: Lab to XYZ (D50), Bradford adaptation to D65, linear sRGB, gamma encoding. */
export function labToRgb(l: number, a: number, b: number): Rgb01 {
  // 1. Lab to XYZ relative to the D50 white
  const fy = (l + 16) / 116, fx = fy + a / 500, fz = fy - b / 200;
  const inv = (t: number): number => (t * t * t > 216 / 24389 ? t * t * t : (116 * t - 16) / (24389 / 27));
  const x = 0.9642 * inv(fx), y = l > 8 ? Math.pow((l + 16) / 116, 3) : l / (24389 / 27), z = 0.8249 * inv(fz);
  // 2. XYZ (D50) to linear sRGB through the Bradford-adapted matrix
  const r = 3.1338561 * x - 1.6168667 * y - 0.4906146 * z;
  const g = -0.9787684 * x + 1.9161415 * y + 0.0334540 * z;
  const bl = 0.0719453 * x - 0.2289914 * y + 1.4052427 * z;
  // 3. Gamma encoding, clipped to the sRGB gamut
  return [clamp01(encode(r)), clamp01(encode(g)), clamp01(encode(bl))];
}

/** Parses `#rgb` or `#rrggbb` (any case); undefined when it is not a colour. */
export function parseHex(s: unknown): Rgb01 | undefined {
  // Only hexadecimal digits after the hash; three-digit form doubles each digit
  if (typeof s !== "string") return undefined;
  const m = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(s.trim());
  if (!m) return undefined;
  let h = m[1]!;
  if (h.length === 3) h = h.split("").map((c) => c + c).join("");
  return [parseInt(h.slice(0, 2), 16) / 255, parseInt(h.slice(2, 4), 16) / 255, parseInt(h.slice(4, 6), 16) / 255];
}

/** sRGB (0..1) to OKLab. */
export function toOklab(c: Rgb01): readonly [number, number, number] {
  // Linearise, then the OKLab matrices (Ottosson)
  const dec = (v: number): number => (v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4));
  const r = dec(c[0]), g = dec(c[1]), b = dec(c[2]);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s];
}

/** OKLab to sRGB (0..1, clipped). */
export function fromOklab(lab: readonly [number, number, number]): Rgb01 {
  // The inverse matrices, cubing the cone responses, then gamma encoding
  const l = Math.pow(lab[0] + 0.3963377774 * lab[1] + 0.2158037573 * lab[2], 3);
  const m = Math.pow(lab[0] - 0.1055613458 * lab[1] - 0.0638541728 * lab[2], 3);
  const s = Math.pow(lab[0] - 0.0894841775 * lab[1] - 1.291485548 * lab[2], 3);
  return [clamp01(encode(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s)), clamp01(encode(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s)), clamp01(encode(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s))];
}

/** Mixes two display colours at `t` in display RGB (Classic) or in OKLab (Perceptual). */
export function mixColors(a: Rgb01, b: Rgb01, t: number, perceptual: boolean): Rgb01 {
  // Classic gradients mix channel by channel; Perceptual ones mix lightness and chroma
  if (!perceptual) return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
  const p = toOklab(a), q = toOklab(b);
  return fromOklab([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t]);
}
