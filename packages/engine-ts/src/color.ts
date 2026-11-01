// Shared helpers: units and colours.

export const EMU_PER_PT = 12700;
export const emuToPt = (e: number) => e / EMU_PER_PT;
export const twipToPt = (t: number) => t / 20;

const HEX = /^[0-9a-fA-F]{6}$/;
export function hex6(v: string | undefined): string | undefined {
  return v && HEX.test(v) ? `#${v.toLowerCase()}` : undefined;
}

export function clamp01(x: number): number { return Math.min(1, Math.max(0, x)); }

export function rgb(hex: string): [number, number, number] {
  const h = hex.replace("#", "");
  return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16)];
}
export function toHex(r: number, g: number, b: number): string {
  const c = (x: number) => Math.round(Math.min(255, Math.max(0, x))).toString(16).padStart(2, "0");
  return `#${c(r)}${c(g)}${c(b)}`;
}
export function mix(a: string, b: string, t: number): string {
  // Linear interpolation per RGB channel
  const [r1, g1, b1] = rgb(a), [r2, g2, b2] = rgb(b);
  return toHex(r1 + (r2 - r1) * t, g1 + (g2 - g1) * t, b1 + (b2 - b1) * t);
}

// Standard RGB -> HSL conversion (all channels 0..1) used to adjust lightness without shifting hue
function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  r /= 255; g /= 255; b /= 255;
  const mx = Math.max(r, g, b), mn = Math.min(r, g, b);
  const l = (mx + mn) / 2;
  // Grey: no hue or saturation
  if (mx === mn) return [0, 0, l];
  // Chroma: the spread between the largest and smallest channel
  const d = mx - mn;
  const s = l > 0.5 ? d / (2 - mx - mn) : d / (mx + mn);
  // Hue sector depends on which channel is largest
  const h = mx === r ? (g - b) / d + (g < b ? 6 : 0) : mx === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h / 6, s, l];
}
function hslToRgb(h: number, s: number, l: number): [number, number, number] {
  if (s === 0) return [l * 255, l * 255, l * 255];
  // HSL -> RGB helper values (standard formulation)
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s, p = 2 * l - q;
  // Piecewise hue-to-channel function
  const f = (t: number) => {
    if (t < 0) t += 1; if (t > 1) t -= 1;
    // The four branches of the standard hue ramp
    if (t < 1 / 6) return p + (q - p) * 6 * t;
    if (t < 1 / 2) return q;
    if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * 6;
    return p;
  };
  return [f(h + 1 / 3) * 255, f(h) * 255, f(h - 1 / 3) * 255];
}

/** Excel/Word "tint" (-1..1): negative darkens, positive lightens, in HSL lightness. */
export function applyTint(color: string, tint: number): string {
  if (!tint) return color;
  const [r, g, b] = rgb(color);
  const [h, s, l] = rgbToHsl(r, g, b);
  // Excel/Word tint: negative values darken (scale lightness down), positive values lighten toward white
  const nl = tint < 0 ? l * (1 + tint) : l * (1 - tint) + tint;
  const [nr, ng, nb] = hslToRgb(h, s, clamp01(nl));
  return toHex(nr, ng, nb);
}

/** DrawingML lumMod/lumOff (fractions). */
export function applyLum(color: string, mod: number, off: number): string {
  const [r, g, b] = rgb(color);
  const [h, s, l] = rgbToHsl(r, g, b);
  // DrawingML lumMod scales lightness, lumOff shifts it; both are fractions
  const [nr, ng, nb] = hslToRgb(h, s, clamp01(l * mod + off));
  return toHex(nr, ng, nb);
}

/** Approximate relative luminance, to choose readable text on a fill. */
export function luminance(color: string): number {
  const [r, g, b] = rgb(color);
  return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
}
