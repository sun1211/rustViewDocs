// Image XObjects and inline images (ISO 32000-2 §8.9): sample unpacking at 1–16 bits, /Decode, colour spaces,
// stencil masks, colour-key masks, explicit /Mask streams and /SMask soft masks; DCT through the engine's JPEG decoder.
// JPEG 2000 and JBIG2 are not decoded (the image is skipped with a warning). Pixel counts are checked before allocating.
// Engine: hayro-interpret x_object.rs (image decoding, MAX_DECODED_IMAGE_BYTES 64 MiB), hayro-syntax filter/{dct,ccitt}.rs.

import { LimitError } from "@viewdocs/core";
import { decodeJpeg, type JpegScale } from "../image/jpeg.js";
import { decodeCcitt } from "./ccitt.js";
import { parseColorSpace, type ColorSpace } from "./colorspace.js";
import type { PdfImage } from "./display.js";
import type { PdfDocument } from "./document.js";
import { filterChain } from "./filters.js";
import { PdfName, PdfStream, isArray, numberOf, type PdfDict, type PdfObj } from "./objects.js";

/** Inline-image dictionary keys and their full names. */
const INLINE_KEYS: Readonly<Record<string, string>> = {
  BPC: "BitsPerComponent", CS: "ColorSpace", D: "Decode", DP: "DecodeParms", F: "Filter", H: "Height", IM: "ImageMask", I: "Interpolate", W: "Width", L: "Length",
};

/** Expands the abbreviated keys of an inline-image dictionary (and the abbreviated colour-space names are handled by `parseColorSpace`). */
export function expandInlineDict(d: PdfDict): PdfDict {
  const out = new Map<string, PdfObj>();
  for (const [k, v] of d) out.set(INLINE_KEYS[k] ?? k, v);
  return out;
}

/** Reads one sample of `bpc` bits at sample index `i` of a row starting at byte `row`. */
function sampleAt(data: Uint8Array, row: number, i: number, bpc: number): number {
  // x
  switch (bpc) {
    // Samples are read MSB first; short data reads as zeros instead of throwing
    case 8: return data[row + i] ?? 0;
    case 16: return ((data[row + 2 * i] ?? 0) << 8) | (data[row + 2 * i + 1] ?? 0);
    case 1: return ((data[row + (i >> 3)] ?? 0) >> (7 - (i & 7))) & 1;
    case 2: return ((data[row + (i >> 2)] ?? 0) >> (6 - 2 * (i & 3))) & 3;
    default: return ((data[row + (i >> 1)] ?? 0) >> (4 - 4 * (i & 1))) & 15;
  }
}

/** The decoded raw samples of an image stream plus how to read them. */
interface Samples { readonly data: Uint8Array; readonly width: number; readonly height: number; readonly bpc: number; readonly n: number; readonly rowBytes: number }

/**
 * Whether an image stream can be decoded at a reduced size: a JPEG with no mask of its own. A soft or explicit mask is resampled
 * onto the image (or the image onto the mask), so reducing the colour data first would blur the mask's detail.
 */
export function isReducibleJpeg(doc: PdfDocument, dict: PdfDict): boolean {
  // The DCT codec ends a filter chain; masks make the reduction unsafe
  return filterChain(dict, (o) => doc.resolve(o)).some((f) => f.name === "DCTDecode") && dict.get("SMask") === undefined && dict.get("Mask") === undefined;
}

/**
 * Decodes an image XObject (or an inline image given as a stream with expanded keys) to RGBA, or undefined when it cannot be drawn.
 * A reducible JPEG (`isReducibleJpeg`) is decoded at 1/`scaleDenom` of its size when that is above 1; any other image ignores it.
 */
export function decodePdfImage(doc: PdfDocument, stream: PdfStream, resources: PdfDict | undefined, depth = 0, scaleDenom: JpegScale = 1): PdfImage | undefined {
  const d = stream.dict;
  const width = Math.trunc(doc.num(d, "Width") ?? 0), height = Math.trunc(doc.num(d, "Height") ?? 0);
  // Dimensions come from the file: reject nonsense and over-large images before allocating anything
  if (!(width > 0 && height > 0) || width * height > doc.limits.maxImagePixels) {
    if (width * height > doc.limits.maxImagePixels) doc.warn("image-skipped");
    return undefined;
  }
  // An image mask is a 1-bit stencil painted with the fill colour, not a colour image
  const isMask = doc.resolve(d.get("ImageMask")) === true;
  let decoded;
  try { decoded = doc.decode(stream); } catch (e) { if (e instanceof LimitError) { doc.warn("image-skipped"); return undefined; } throw e; }
  let bpc = isMask ? 1 : Math.trunc(doc.num(d, "BitsPerComponent") ?? 8);
  let cs: ColorSpace | undefined;
  if (!isMask) cs = parseColorSpace(doc, d.get("ColorSpace"), resources);
  let data = decoded.data;
  // Image codecs: DCT yields finished pixels; CCITT yields 1-bit rows; JPX and JBIG2 are not decoded
  if (decoded.image) {
    const f = decoded.image.filter;
    // DCT is decoded by the engine's JPEG decoder, which returns finished RGBA pixels
    if (f === "DCTDecode") {
      const img = decodeJpeg(data, doc.limits.maxImagePixels, isReducibleJpeg(doc, d) ? scaleDenom : 1);
      if (!img) { doc.warn("image-skipped"); return undefined; }
      return applyMasks(doc, d, resources, { width: img.width, height: img.height, stencil: false, rgba: img.rgba }, depth);
    }
    // CCITT fax yields packed 1-bit rows, then follows the normal 1-bit path
    if (f === "CCITTFaxDecode") {
      const p = decoded.image.parms;
      const rows = decodeCcitt(data, {
        k: Math.trunc(doc.num(p, "K") ?? 0), columns: Math.trunc(doc.num(p, "Columns") ?? 1728), rows: Math.trunc(doc.num(p, "Rows") ?? height),
        blackIs1: doc.resolve(p?.get("BlackIs1")) === true, byteAlign: doc.resolve(p?.get("EncodedByteAlign")) === true,
      }, height);
      if (!rows) { doc.warn("image-skipped"); return undefined; }
      data = rows;
      bpc = 1;
    } else { doc.warn("image-skipped"); return undefined; }
  }
  if (![1, 2, 4, 8, 16].includes(bpc)) return undefined;
  if (isMask) return stencilImage(doc, d, { data, width, height, bpc: 1, n: 1, rowBytes: (width + 7) >> 3 });
  // A colour image needs a usable (non-pattern) colour space
  if (!cs || cs.n < 1 || cs.name === "Pattern") return undefined;
  const rowBytes = Math.ceil((width * cs.n * bpc) / 8);
  if (rowBytes * height > 1 << 30) return undefined;
  const samples: Samples = { data, width, height, bpc, n: cs.n, rowBytes };
  const base = convertSamples(doc, d, cs, samples);
  return applyMasks(doc, d, resources, base, depth, samples);
}

/** Builds a stencil: alpha is the painted coverage (sample 0 paints unless /Decode is [1 0]). */
function stencilImage(doc: PdfDocument, d: PdfDict, s: Samples): PdfImage {
  const dec = doc.array(d, "Decode");
  // Default Decode [0 1]: a 0 bit paints; [1 0] inverts that
  // Default Decode [0 1] paints 0 bits; [1 0] paints 1 bits
  const invert = dec !== undefined && numberOf(dec[0]) === 1;
  const rgba = new Uint8Array(s.width * s.height * 4);
  for (let y = 0; y < s.height; y++) {
    const row = y * s.rowBytes;
    for (let x = 0; x < s.width; x++) {
      const bit = ((s.data[row + (x >> 3)] ?? 0) >> (7 - (x & 7))) & 1;
      // The stencil's coverage goes in alpha; colour comes from the fill at paint time
      rgba[(y * s.width + x) * 4 + 3] = (bit === 0) !== invert ? 255 : 0;
    }
  }
  return { width: s.width, height: s.height, stencil: true, rgba };
}

/** Converts raw samples to RGBA through the colour space and the /Decode array. */
function convertSamples(doc: PdfDocument, d: PdfDict, cs: ColorSpace, s: Samples): PdfImage {
  const { width, height, bpc, n } = s;
  const rgba = new Uint8Array(width * height * 4);
  const maxV = 2 ** bpc - 1;
  const decArr = doc.array(d, "Decode")?.map((x) => numberOf(x) ?? 0);
  const def = cs.decodeDefault(bpc);
  const dec = def.map(([lo, hi], i) => [decArr?.[i * 2] ?? lo, decArr?.[i * 2 + 1] ?? hi] as const);
  // Whether /Decode differs from the default (then the fast paths cannot be used)
  const custom = decArr !== undefined && decArr.some((v, i) => v !== def[i >> 1]![i & 1]);
  const comps = new Array<number>(n).fill(0);
  // One-component spaces (gray, indexed, separation) are memoised per sample value
  const memo1 = n === 1 ? new Map<number, readonly [number, number, number]>() : undefined;
  // Fast path: 8-bit gray or RGB with the default decode copies bytes directly
  const fast = !custom && bpc === 8 && (cs.name === "DeviceGray" || cs.name === "DeviceRGB");
  for (let y = 0; y < height; y++) {
    const row = y * s.rowBytes;
    for (let x = 0; x < width; x++) {
      const o = (y * width + x) * 4;
      if (fast) {
        if (n === 1) { const v = s.data[row + x] ?? 0; rgba[o] = v; rgba[o + 1] = v; rgba[o + 2] = v; }
        else { const p = row + x * 3; rgba[o] = s.data[p] ?? 0; rgba[o + 1] = s.data[p + 1] ?? 0; rgba[o + 2] = s.data[p + 2] ?? 0; }
        rgba[o + 3] = 255;
        continue;
      }
      let rgb: readonly [number, number, number] | undefined;
      if (memo1) {
        const v = sampleAt(s.data, row, x, bpc);
        rgb = memo1.get(v);
        if (!rgb) { const [lo, hi] = dec[0]!; rgb = cs.toRgb([lo + (v / maxV) * (hi - lo)]); memo1.set(v, rgb); }
      } else {
        // Multi-component: decode each sample into the space's range, then convert
        for (let c = 0; c < n; c++) { const [lo, hi] = dec[c]!; comps[c] = lo + (sampleAt(s.data, row, x * n + c, bpc) / maxV) * (hi - lo); }
        rgb = cs.toRgb(comps);
      }
      rgba[o] = rgb[0]; rgba[o + 1] = rgb[1]; rgba[o + 2] = rgb[2]; rgba[o + 3] = 255;
    }
  }
  return { width, height, stencil: false, rgba };
}

/** Applies /Mask (colour key or stencil stream) and /SMask to a converted image. */
function applyMasks(doc: PdfDocument, d: PdfDict, resources: PdfDict | undefined, img: PdfImage, depth: number, samples?: Samples): PdfImage {
  if (depth > 2) return img;
  // A soft mask (a gray image) gives per-pixel alpha and wins over /Mask
  const smask = doc.resolve(d.get("SMask"));
  const mask = doc.resolve(d.get("Mask"));
  // A soft mask wins over /Mask when both are present
  if (smask instanceof PdfStream) {
    const m = decodePdfImage(doc, new PdfStream(withGray(smask.dict), smask.raw, smask.num, smask.gen), resources, depth + 1);
    return m ? withAlpha(img, m, "gray") : img;
  }
  if (mask instanceof PdfStream) {
    const m = decodePdfImage(doc, new PdfStream(withMask(mask.dict), mask.raw, mask.num, mask.gen), resources, depth + 1);
    return m ? withAlpha(img, m, "stencil") : img;
  }
  // Colour-key masking: samples inside every [min max] pair are transparent (applies to the raw samples)
  // Colour-key masking compares raw samples with [min max] pairs per component
  if (isArray(mask) && samples) {
    const ranges = mask.map((x) => numberOf(doc.resolve(x)) ?? 0);
    if (ranges.length >= samples.n * 2) {
      const out = Uint8Array.from(img.rgba);
      for (let y = 0; y < samples.height; y++) {
        const row = y * samples.rowBytes;
        for (let x = 0; x < samples.width; x++) {
          let keyed = true;
          for (let c = 0; c < samples.n && keyed; c++) { const v = sampleAt(samples.data, row, x * samples.n + c, samples.bpc); keyed = v >= ranges[c * 2]! && v <= ranges[c * 2 + 1]!; }
          if (keyed) out[(y * samples.width + x) * 4 + 3] = 0;
        }
      }
      return { ...img, rgba: out };
    }
  }
  return img;
}

/** A dictionary decoded as DeviceGray (soft masks may omit or misname the colour space). */
function withGray(d: PdfDict): PdfDict {
  const m = new Map(d);
  // Soft masks are DeviceGray by definition, whatever the dictionary says
  m.set("ColorSpace", DEVICE_GRAY_NAME);
  m.delete("ImageMask");
  return m;
}

/** A dictionary forced to be a stencil (an explicit /Mask is always an image mask). */
function withMask(d: PdfDict): PdfDict {
  const m = new Map(d);
  m.set("ImageMask", true);
  return m;
}

/** The name /DeviceGray as an object. */
const DEVICE_GRAY_NAME = new PdfName("DeviceGray");

/** Returns `img` with alpha taken from `m`, resampled to the image size by nearest neighbour (or the image upsampled to the mask). */
function withAlpha(img: PdfImage, m: PdfImage, kind: "gray" | "stencil"): PdfImage {
  // When the mask is finer than the image, the image is upsampled to the mask's size so no mask detail is lost
  const w = Math.max(img.width, m.width), h = Math.max(img.height, m.height);
  if (w * h > 64 * 1024 * 1024) return img;
  const out = new Uint8Array(w * h * 4);
  for (let y = 0; y < h; y++) {
    const iy = Math.min(img.height - 1, Math.floor((y * img.height) / h)), my = Math.min(m.height - 1, Math.floor((y * m.height) / h));
    for (let x = 0; x < w; x++) {
      const ix = Math.min(img.width - 1, Math.floor((x * img.width) / w)), mx = Math.min(m.width - 1, Math.floor((x * m.width) / w));
      const si = (iy * img.width + ix) * 4, mi = (my * m.width + mx) * 4, o = (y * w + x) * 4;
      out[o] = img.rgba[si]!; out[o + 1] = img.rgba[si + 1]!; out[o + 2] = img.rgba[si + 2]!;
      // A gray soft mask's value is the opacity; an explicit stencil mask paints where its own alpha says "painted" (sample 0)
      out[o + 3] = kind === "gray" ? Math.round((m.rgba[mi]! * img.rgba[si + 3]!) / 255) : Math.round((m.rgba[mi + 3]! * img.rgba[si + 3]!) / 255);
    }
  }
  return { width: w, height: h, stencil: false, rgba: out };
}
