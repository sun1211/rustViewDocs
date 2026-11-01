// Hand-built EMF and WMF pictures for metafile tests ([MS-EMF] and [MS-WMF] record layouts).
const cat = (...p: Uint8Array[]): Uint8Array => { const o = new Uint8Array(p.reduce((a, x) => a + x.length, 0)); let i = 0; for (const x of p) { o.set(x, i); i += x.length; } return o; };
const u16 = (...v: number[]): Uint8Array => { const b = new Uint8Array(v.length * 2), d = new DataView(b.buffer); v.forEach((x, i) => d.setUint16(i * 2, x & 0xffff, true)); return b; };
const u32 = (...v: number[]): Uint8Array => { const b = new Uint8Array(v.length * 4), d = new DataView(b.buffer); v.forEach((x, i) => d.setUint32(i * 4, x >>> 0, true)); return b; };
const i32 = (...v: number[]): Uint8Array => { const b = new Uint8Array(v.length * 4), d = new DataView(b.buffer); v.forEach((x, i) => d.setInt32(i * 4, x, true)); return b; };
/** One EMF record: type, size, payload padded to 4 bytes. */
const emr = (type: number, ...payload: Uint8Array[]): Uint8Array => { const body = cat(...payload), pad = (4 - (body.length % 4)) % 4; return cat(u32(type, 8 + body.length + pad), body, new Uint8Array(pad)); };

/**
 * An EMF on a 1000 × 1000 px device that is 100 × 100 mm (frame 0..10000 hundredths of a mm): a red rectangle over the
 * top-left quarter, a blue hairline along the top, a 2 × 1 blue/green DIB in the bottom-right quarter and a text run.
 */
export function sampleEmf(): Uint8Array {
  // Header: bounds, frame (0.01 mm), " EMF", version, sizes, handles, device 1000 px / 100 mm
  const header = cat(u32(1, 88), i32(0, 0, 1000, 1000), i32(0, 0, 10000, 10000), u32(0x464d4520, 0x10000, 0, 0), u16(4, 0), u32(0, 0, 0), i32(1000, 1000, 100, 100));
  // A 2 × 1 24-bit bottom-up DIB: blue, green (BGR) with 2 bytes of row padding
  const bmi = cat(u32(40), i32(2, 1), u16(1, 24), u32(0, 0, 0, 0, 0, 0));
  const bits = Uint8Array.of(255, 0, 0, 0, 255, 0, 0, 0);
  // STRETCHDIBITS: bounds, dest x/y, src x/y/w/h, bmi off/size, bits off/size, usage, rop, dest w/h, then bmi and bits
  const sdOff = 80;
  const stretch = emr(81, i32(0, 0, 0, 0), i32(500, 500), i32(0, 0, 2, 1), u32(sdOff, bmi.length, sdOff + bmi.length, bits.length, 0, 0x00cc0020), i32(500, 500), bmi, bits);
  // EXTTEXTOUTW "Hi" at (100, 800): graphics mode, scales, then EmrText (reference, count, offset, options, rect, offDx)
  const text = emr(84, i32(0, 0, 0, 0), u32(1), u32(0, 0), i32(100, 800), u32(2, 76, 0), i32(0, 0, 0, 0), u32(0), u16(72, 105));
  const records = cat(
    emr(39, u32(1, 0), u32(0x000000ff, 0)), emr(37, u32(1)), emr(43, i32(0, 0, 500, 500)),
    emr(38, u32(2, 0), i32(0, 0), u32(0x00ff0000)), emr(37, u32(2)), emr(27, i32(0, 10)), emr(54, i32(1000, 10)),
    stretch, text, emr(14, u32(0, 0, 20)),
  );
  return cat(header, records);
}

/** A placeable WMF (bounds 0..1000 at 1000 units per inch = 72 × 72 pt) with a green rectangle over the top-left quarter. */
export function sampleWmf(): Uint8Array {
  // Placeable header: key, handle, bounds, inch, reserved, checksum
  const placeable = cat(u32(0x9ac6cdd7), u16(0), u16(0, 0, 1000, 1000), u16(1000), u32(0), u16(0));
  const header = cat(u16(1, 9, 0x300), u32(0), u16(1), u32(0), u16(0));
  // Records: CREATEBRUSHINDIRECT (green), SELECTOBJECT 0, RECTANGLE (bottom, right, top, left), EOF
  const rec = (func: number, ...params: Uint8Array[]): Uint8Array => { const b = cat(...params); return cat(u32(3 + b.length / 2), u16(func), b); };
  return cat(placeable, header, rec(0x02fc, u16(0), u32(0x0000ff00), u16(0)), rec(0x012d, u16(0)), rec(0x041b, u16(500, 500, 0, 0)), rec(0));
}
