// Minimal PNG encoder/decoder for the developer harness and golden images (RGBA, 8 bit, no filtering on write).
import { zlibSync, unzlibSync } from "fflate";

// CRC-32 table for chunk checksums
const CRC = new Uint32Array(256).map((_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
const crc32 = (b) => { let c = 0xffffffff; for (const x of b) c = CRC[(c ^ x) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };

/** Bitmap {width,height,rgba} → PNG bytes. */
export function encodePng(bmp) {
  // Filter type 0 (none) on every scanline: a zero byte, then the RGBA row
  const { width: w, height: h, rgba } = bmp;
  // Each row gets a filter byte 0 (none) before its pixels
  const raw = new Uint8Array(h * (w * 4 + 1));
  for (let y = 0; y < h; y++) raw.set(rgba.subarray(y * w * 4, (y + 1) * w * 4), y * (w * 4 + 1) + 1);
  const chunk = (type, data) => {
    // Chunk layout: length, type, data, CRC over type and data
    const out = new Uint8Array(12 + data.length), dv = new DataView(out.buffer);
    dv.setUint32(0, data.length);
    out.set(new TextEncoder().encode(type), 4);
    out.set(data, 8);
    dv.setUint32(8 + data.length, crc32(out.subarray(4, 8 + data.length)));
    return out;
  };
  // 8-bit RGBA, no interlace; then signature, IHDR, IDAT and IEND joined
  const ihdr = new Uint8Array(13), dv = new DataView(ihdr.buffer);
  dv.setUint32(0, w); dv.setUint32(4, h); ihdr[8] = 8; ihdr[9] = 6;
  const parts = [Uint8Array.of(137, 80, 78, 71, 13, 10, 26, 10), chunk("IHDR", ihdr), chunk("IDAT", zlibSync(raw)), chunk("IEND", new Uint8Array())];
  const out = new Uint8Array(parts.reduce((a, p) => a + p.length, 0));
  let o = 0;
  for (const p of parts) { out.set(p, o); o += p.length; }
  return out;
}

/** PNG bytes written by `encodePng` → bitmap (only the unfiltered RGBA form is supported). */
export function decodeOwnPng(b) {
  // Reads only PNGs this module wrote: IHDR size, IDAT chunks, unfiltered rows
  const dv = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const w = dv.getUint32(16), h = dv.getUint32(20);
  let p = 33, idat = [];
  // Collect IDAT chunks until IEND
  // Collect IDAT data until IEND
  while (p < b.length) { const len = dv.getUint32(p), type = String.fromCharCode(...b.subarray(p + 4, p + 8)); if (type === "IDAT") idat.push(b.subarray(p + 8, p + 8 + len)); p += 12 + len; }
  const all = new Uint8Array(idat.reduce((a, c) => a + c.length, 0));
  let o = 0;
  for (const c of idat) { all.set(c, o); o += c.length; }
  const raw = unzlibSync(all), rgba = new Uint8Array(w * h * 4);
  for (let y = 0; y < h; y++) rgba.set(raw.subarray(y * (w * 4 + 1) + 1, (y + 1) * (w * 4 + 1)), y * w * 4);
  return { width: w, height: h, rgba };
}
