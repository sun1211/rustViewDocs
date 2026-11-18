// Windows metafile (EMF/WMF) pictures in worksheets as drawing primitives. Browsers and Skia cannot decode metafiles, so
// the engine parses them (bounds-checked, capped) and hands the viewers vector items like it does for charts.

import type { DrawItem } from "@viewdocs/core";
import { zlibSync } from "fflate";
import { isMetafile, metafileItems, parseMetafile } from "../image/metafile.js";

/** Largest embedded bitmap re-encoded as PNG (pixels); bigger ones are left out of the drawing. */
const MAX_BITMAP_PIXELS = 4_000_000;

/** Whether a MIME type names a metafile picture. */
export function isMetafileMime(mime: string): boolean {
  return mime === "image/x-emf" || mime === "image/x-wmf";
}

/** CRC-32 table (polynomial 0xEDB88320), built once. */
const CRC = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; }
  return t;
})();

/** One PNG chunk: length, type, data, CRC over type and data. */
function chunk(type: string, data: Uint8Array): Uint8Array {
  // 4 length bytes, 4 type bytes, the data, 4 CRC bytes
  const out = new Uint8Array(12 + data.length);
  const dv = new DataView(out.buffer);
  // Big-endian data length, then the four type letters
  dv.setUint32(0, data.length);
  for (let i = 0; i < 4; i++) out[4 + i] = type.charCodeAt(i);
  out.set(data, 8);
  // CRC covers the type and the data
  let c = 0xffffffff;
  for (let i = 4; i < 8 + data.length; i++) c = CRC[(c ^ out[i]!) & 255]! ^ (c >>> 8);
  dv.setUint32(8 + data.length, (c ^ 0xffffffff) >>> 0);
  return out;
}

/** Encodes RGBA pixels (rows top-down) as an 8-bit PNG. */
function encodePng(width: number, height: number, rgba: Uint8Array): Uint8Array {
  // Each scanline is prefixed with filter type 0 (none)
  const raw = new Uint8Array((width * 4 + 1) * height);
  for (let y = 0; y < height; y++) raw.set(rgba.subarray(y * width * 4, (y + 1) * width * 4), y * (width * 4 + 1) + 1);
  const ihdr = new Uint8Array(13);
  const dv = new DataView(ihdr.buffer);
  dv.setUint32(0, width); dv.setUint32(4, height);
  // 8 bits per channel, colour type 6 (RGBA), default compression/filter, no interlace
  ihdr[8] = 8; ihdr[9] = 6;
  const parts = [Uint8Array.of(137, 80, 78, 71, 13, 10, 26, 10), chunk("IHDR", ihdr), chunk("IDAT", zlibSync(raw)), chunk("IEND", new Uint8Array(0))];
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) { out.set(p, at); at += p.length; }
  return out;
}

/** Primitives drawing a metafile stretched into a box (undefined when the bytes are not a readable metafile). */
export function metafilePrimitives(bytes: Uint8Array, box: { x: number; y: number; w: number; h: number }): DrawItem[] | undefined {
  if (!isMetafile(bytes)) return undefined;
  const pic = parseMetafile(bytes);
  if (!pic) return undefined;
  const out: DrawItem[] = [];
  for (const it of metafileItems(pic, box)) {
    // Paths and text map one to one (gradient paints do not occur in metafiles; they are dropped if they did)
    if (it.type === "path") {
      out.push({ type: "path", d: it.d, ...(typeof it.fill === "string" ? { fill: it.fill } : {}), ...(it.stroke ? { stroke: it.stroke, strokeWidth: it.strokeWidth ?? 1 } : {}) });
    } else if (it.type === "text") {
      // Rotated text keeps its position but is drawn upright (text primitives have no rotation)
      out.push({ type: "text", x: it.x, y: it.y, text: it.text, font: { family: it.font.family, size: it.font.size, bold: it.font.bold, italic: it.font.italic }, color: it.color, width: it.width, ...(it.anchor ? { anchor: it.anchor } : {}) });
    } else if (it.type === "image" && it.pixels && it.pixels.width * it.pixels.height <= MAX_BITMAP_PIXELS) {
      // Decoded bitmaps become PNG data the viewers can load
      out.push({ type: "image", x: it.x, y: it.y, w: it.w, h: it.h, mime: "image/png", bytes: encodePng(it.pixels.width, it.pixels.height, it.pixels.rgba) });
    }
  }
  return out;
}
