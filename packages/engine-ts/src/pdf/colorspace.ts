// PDF colour spaces (ISO 32000-2 §8.6) converted to sRGB bytes: Device*, CalGray/CalRGB (treated as the device
// space), Lab, ICCBased (by component count: no profile engine), Indexed, Separation, DeviceN and Pattern.
// CMYK uses multilinear interpolation over the sixteen corners of the CMYK cube, anchored on process-ink colours,
// instead of an ICC profile (the reference converts through `moxcms` and an embedded CGATS profile: not copied).
// Engine: hayro-interpret color.rs (ColorSpace, MAX_COLOR_SPACE_DEPTH 32).

import type { PdfDocument } from "./document.js";
import { parseFunction, type PdfFunction } from "./functions.js";
import { PdfName, PdfStream, PdfString, dictOf, isArray, numberOf, type PdfDict, type PdfObj } from "./objects.js";

/** An RGB triple, bytes 0..255. */
export type Rgb = readonly [number, number, number];

/** A colour space: component count, initial colour, conversion to sRGB, and the default image decode. */
export interface ColorSpace {
  readonly name: string;
  /** Number of colour components (0 for a bare Pattern space). */
  readonly n: number;
  /** Initial colour (ISO 32000-2 Table 74). */
  readonly initial: readonly number[];
  /** sRGB for components in the space's natural ranges (0..1; Lab: L 0..100 and a, b ranges; Indexed: the index). */
  toRgb(c: readonly number[]): Rgb;
  /** Default /Decode ranges for an image with `bpc` bits per sample, one [min, max] per component. */
  decodeDefault(bpc: number): readonly (readonly [number, number])[];
  /** The underlying space of a Pattern space (undefined for a bare /Pattern). */
  readonly under?: ColorSpace;
}

/** Nesting limit for colour spaces that contain colour spaces. */
const MAX_DEPTH = 8;

const clamp01 = (x: number): number => (x < 0 ? 0 : x > 1 ? 1 : Number.isFinite(x) ? x : 0);
const byte = (x: number): number => Math.round(clamp01(x) * 255);

/** Gray: one component. */
export const DEVICE_GRAY: ColorSpace = {
  name: "DeviceGray", n: 1, initial: [0],
  toRgb: (c) => { const v = byte(c[0] ?? 0); return [v, v, v]; },
  decodeDefault: () => [[0, 1]],
};

/** RGB: three components. */
export const DEVICE_RGB: ColorSpace = {
  name: "DeviceRGB", n: 3, initial: [0, 0, 0],
  toRgb: (c) => [byte(c[0] ?? 0), byte(c[1] ?? 0), byte(c[2] ?? 0)],
  decodeDefault: () => [[0, 1], [0, 1], [0, 1]],
};

/** Corner colours of the CMYK cube at K = 0, indexed by c + 2m + 4y (process cyan, magenta, yellow and their overprints). */
const CMY_CORNERS: readonly Rgb[] = [
  [255, 255, 255], [0, 174, 239], [236, 0, 140], [46, 49, 146], [255, 242, 0], [0, 166, 81], [237, 28, 36], [54, 52, 53],
];
/** Black ink at 100 %: the darkest a K channel gets. */
const K_BLACK: Rgb = [35, 31, 32];

/** CMYK → sRGB: trilinear blend of the CMY corners, darkened towards process black by K. */
export function cmykToRgb(c: number, m: number, y: number, k: number): Rgb {
  const cc = clamp01(c), mm = clamp01(m), yy = clamp01(y), kk = clamp01(k);
  const out = [0, 0, 0];
  // Weight of each of the eight CMY corners is the product of per-axis weights
  for (let i = 0; i < 8; i++) {
    const w = ((i & 1) ? cc : 1 - cc) * ((i & 2) ? mm : 1 - mm) * ((i & 4) ? yy : 1 - yy);
    if (w === 0) continue;
    const corner = CMY_CORNERS[i]!;
    out[0]! += w * corner[0]; out[1]! += w * corner[1]; out[2]! += w * corner[2];
  }
  // K scales each channel towards the black ink colour
  return [
    Math.round(out[0]! * (1 - kk * (1 - K_BLACK[0] / 255))),
    Math.round(out[1]! * (1 - kk * (1 - K_BLACK[1] / 255))),
    Math.round(out[2]! * (1 - kk * (1 - K_BLACK[2] / 255))),
  ];
}

/** CMYK: four components; the initial colour is black. */
export const DEVICE_CMYK: ColorSpace = {
  name: "DeviceCMYK", n: 4, initial: [0, 0, 0, 1],
  toRgb: (c) => cmykToRgb(c[0] ?? 0, c[1] ?? 0, c[2] ?? 0, c[3] ?? 0),
  decodeDefault: () => [[0, 1], [0, 1], [0, 1], [0, 1]],
};

/** A Pattern space (optionally over an underlying space for uncoloured patterns). */
function patternSpace(under: ColorSpace | undefined): ColorSpace {
  return {
    // A pattern space with an underlying space is used for uncoloured patterns
    name: "Pattern", n: under?.n ?? 0, initial: under?.initial ?? [], toRgb: (c) => under?.toRgb(c) ?? [0, 0, 0],
    decodeDefault: () => [], ...(under ? { under } : {}),
  };
}

/** Lab (§8.6.5.4) with its white point and ranges, converted through XYZ (D50 adapted) to sRGB. */
function labSpace(doc: PdfDocument, d: PdfDict): ColorSpace {
  const wp = doc.array(d, "WhitePoint")?.map((x) => numberOf(x) ?? 1) ?? [0.9642, 1, 0.8249];
  const r = doc.array(d, "Range")?.map((x) => numberOf(x) ?? 0) ?? [-100, 100, -100, 100];
  const ra = [r[0] ?? -100, r[1] ?? 100], rb = [r[2] ?? -100, r[3] ?? 100];
  // Inverse of the Lab companding function
  const g = (t: number): number => (t >= 6 / 29 ? t * t * t : (108 / 841) * (t - 4 / 29));
  const gamma = (v: number): number => (v <= 0.0031308 ? 12.92 * v : 1.055 * Math.pow(v, 1 / 2.4) - 0.055);
  return {
    name: "Lab", n: 3, initial: [0, Math.max(ra[0]!, Math.min(0, ra[1]!)), Math.max(rb[0]!, Math.min(0, rb[1]!))],
    toRgb(c) {
      const L = Math.max(0, Math.min(100, c[0] ?? 0)), a = Math.max(ra[0]!, Math.min(ra[1]!, c[1] ?? 0)), b = Math.max(rb[0]!, Math.min(rb[1]!, c[2] ?? 0));
      // Lab → XYZ relative to the white point
      const m = (L + 16) / 116;
      const X = (wp[0] ?? 1) * g(m + a / 500), Y = (wp[1] ?? 1) * g(m), Z = (wp[2] ?? 1) * g(m - b / 200);
      // XYZ (D50) → linear sRGB (Bradford-adapted matrix), then the sRGB transfer curve
      const lr = 3.1338561 * X - 1.6168667 * Y - 0.4906146 * Z;
      const lg = -0.9787684 * X + 1.9161415 * Y + 0.033454 * Z;
      const lb = 0.0719453 * X - 0.2289914 * Y + 1.4052427 * Z;
      return [byte(gamma(clamp01(lr))), byte(gamma(clamp01(lg))), byte(gamma(clamp01(lb)))];
    },
    decodeDefault: () => [[0, 100], [ra[0]!, ra[1]!], [rb[0]!, rb[1]!]],
  };
}

/** Indexed (§8.6.6.3): a palette of at most 256 colours in a base space. */
function indexedSpace(doc: PdfDocument, a: readonly PdfObj[], depth: number, res: PdfDict | undefined): ColorSpace | undefined {
  const base = parseColorSpace(doc, a[1], res, depth + 1);
  // hival is the largest index; the palette has hival + 1 entries (at most 256)
  const hival = Math.trunc(numberOf(doc.resolve(a[2])) ?? 0);
  if (!base || base.n < 1 || hival < 0 || hival > 255) return undefined;
  // The palette is a string or a stream of base-space components, one byte each
  const lookup = doc.resolve(a[3]);
  const table = lookup instanceof PdfString ? lookup.bytes : lookup instanceof PdfStream ? doc.bytes(lookup, 1 << 20) : new Uint8Array(0);
  const dec = base.decodeDefault(8);
  // Precompute the palette: each entry's bytes are scaled into the base space's natural ranges
  const palette: Rgb[] = [];
  for (let i = 0; i <= hival; i++) {
    const comps: number[] = [];
    for (let j = 0; j < base.n; j++) {
      const v = (table[i * base.n + j] ?? 0) / 255;
      const [lo, hi] = dec[j] ?? [0, 1];
      comps.push(lo + v * (hi - lo));
    }
    palette.push(base.toRgb(comps));
  }
  return {
    name: "Indexed", n: 1, initial: [0],
    toRgb: (c) => palette[Math.max(0, Math.min(hival, Math.round(c[0] ?? 0)))] ?? [0, 0, 0],
    decodeDefault: (bpc) => [[0, 2 ** bpc - 1]],
  };
}

/** Separation and DeviceN (§8.6.6.4–5): tint components through a function into an alternate space. */
function tintSpace(doc: PdfDocument, kind: "Separation" | "DeviceN", a: readonly PdfObj[], depth: number, res: PdfDict | undefined): ColorSpace | undefined {
  const names = kind === "Separation" ? [doc.resolve(a[1])] : (doc.resolve(a[1]) as readonly PdfObj[] | undefined) ?? [];
  const n = isArray(names) ? names.length : 1;
  const alt = parseColorSpace(doc, a[2], res, depth + 1);
  const fn: PdfFunction | undefined = parseFunction(doc, a[3]);
  if (!alt || n < 1 || n > 32) return undefined;
  const allNone = isArray(names) && names.every((x) => x instanceof PdfName && x.name === "None");
  // Quick path for the common one-component case: 256 pre-evaluated tints
  const cache = n === 1 ? new Map<number, Rgb>() : undefined;
  const convert = (c: readonly number[]): Rgb => {
    // Without a usable tint function a Separation reads as a gray ramp (full tint = black)
    if (!fn) { const v = 255 - byte(c[0] ?? 0); return [v, v, v]; }
    return alt.toRgb(fn.eval(c));
  };
  return {
    name: kind, n, initial: new Array<number>(n).fill(1),
    toRgb(c) {
      // "None" colorants mark nothing: draw white (the page shows nothing there)
      if (allNone) return [255, 255, 255];
      if (!cache) return convert(c);
      const key = Math.round(clamp01(c[0] ?? 0) * 255);
      let rgb = cache.get(key);
      if (!rgb) { rgb = convert([key / 255]); cache.set(key, rgb); }
      return rgb;
    },
    decodeDefault: () => new Array<[number, number]>(n).fill([0, 1]),
  };
}

/** The colour space named by `/Name` or an array, looked up in the resources' /ColorSpace dictionary when it is a custom name. */
export function parseColorSpace(doc: PdfDocument, obj: PdfObj, resources: PdfDict | undefined, depth = 0): ColorSpace | undefined {
  if (depth > MAX_DEPTH) return undefined;
  const o = doc.resolve(obj);
  if (o instanceof PdfName) {
    switch (o.name) {
      case "DeviceGray": case "G": case "CalGray": return DEVICE_GRAY;
      case "DeviceRGB": case "RGB": case "CalRGB": return DEVICE_RGB;
      case "DeviceCMYK": case "CMYK": return DEVICE_CMYK;
      case "Pattern": return patternSpace(undefined);
      default: {
        // A resource name: look it up (a name that maps to itself would loop, so depth is counted)
        const dict = dictOf(doc.resolve(resources?.get("ColorSpace")));
        const found = dict?.get(o.name);
        return found === undefined ? undefined : parseColorSpace(doc, found, resources, depth + 1);
      }
    }
  }
  // Anything that is neither a name nor a non-empty array is no colour space
  if (!isArray(o) || o.length === 0) return undefined;
  // The first element names the family; the rest are its parameters
  const head = doc.resolve(o[0]);
  if (!(head instanceof PdfName)) return undefined;
  switch (head.name) {
    case "DeviceGray": case "G": return DEVICE_GRAY;
    case "DeviceRGB": case "RGB": return DEVICE_RGB;
    case "DeviceCMYK": case "CMYK": return DEVICE_CMYK;
    case "CalGray": return DEVICE_GRAY;
    case "CalRGB": return DEVICE_RGB;
    case "Lab": { const d = doc.dict(o[1]); return d ? labSpace(doc, d) : undefined; }
    case "ICCBased": {
      // No profile engine: the component count picks the device space (the stream's /Alternate is not consulted)
      // No profile engine: the component count picks the device space
      const s = doc.resolve(o[1]);
      const n = s instanceof PdfStream ? doc.num(s.dict, "N") : undefined;
      return n === 1 ? DEVICE_GRAY : n === 4 ? DEVICE_CMYK : n === 3 ? DEVICE_RGB : undefined;
    }
    case "Indexed": case "I": return indexedSpace(doc, o, depth, resources);
    case "Separation": return tintSpace(doc, "Separation", o, depth, resources);
    case "DeviceN": return tintSpace(doc, "DeviceN", o, depth, resources);
    case "Pattern": return patternSpace(o[1] === undefined ? undefined : parseColorSpace(doc, o[1], resources, depth + 1));
    default: return undefined;
  }
}
