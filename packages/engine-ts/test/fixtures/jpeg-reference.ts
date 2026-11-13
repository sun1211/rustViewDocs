// The JPEG decoder exactly as it was before performance round 3 (N-6a), kept as the REFERENCE of the differential test
// `jpeg-differential.test.ts` (plan id F-PERF-10): the faster decoder must give these bytes, or both must give `undefined`.
// Do not "fix" or tidy this file: its whole value is that it does not change. Test-only; nothing here ships.

type DecodedImage = { readonly width: number; readonly height: number; readonly rgba: Uint8Array };

/** Zig-zag order of the 64 DCT coefficients. */
const ZIGZAG = new Int32Array([0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63]);

interface Huff { readonly lookup: Map<number, number> }
interface Component {
  readonly id: number; readonly h: number; readonly v: number; readonly tq: number;
  bw: number; bh: number; blocks: Int16Array; pred: number; dc?: Huff; ac?: Huff; eobrun: number;
}

/** Builds a (length << 16 | code) → symbol map from DHT counts and symbols. */
function buildHuff(counts: Uint8Array, symbols: Uint8Array): Huff {
  // Canonical Huffman: codes of one length are consecutive; the key packs (length, code)
  const lookup = new Map<number, number>();
  let code = 0, k = 0;
  for (let len = 1; len <= 16; len++) {
    for (let i = 0; i < (counts[len - 1] ?? 0); i++) lookup.set((len << 16) | code++, symbols[k++] ?? 0);
    // Moving to the next length doubles the code space
    code <<= 1;
  }
  return { lookup };
}

/** Decodes a JPEG to RGBA, or undefined when invalid, unsupported (arithmetic coding) or too large. */
export function decodeJpegReference(data: Uint8Array, maxPixels: number): DecodedImage | undefined {
  try { return decode(data, maxPixels); } catch { return undefined; }
}

function decode(d: Uint8Array, maxPixels: number): DecodedImage | undefined {
  // SOI marker required
  if (d[0] !== 0xff || d[1] !== 0xd8) return undefined;
  const qt: Int32Array[] = [];
  const dcT: Huff[] = [], acT: Huff[] = [];
  let comps: Component[] = [];
  let width = 0, height = 0, progressive = false, restart = 0, adobe = -1, mcusX = 0, mcusY = 0, hmax = 1, vmax = 1;
  let p = 2;
  const u16 = (o: number): number => ((d[o] ?? 0) << 8) | (d[o + 1] ?? 0);
  // 1. Marker loop: tables, frame header, scans
  while (p + 4 <= d.length) {
    if (d[p] !== 0xff) { p++; continue; }
    const m = d[p + 1]!;
    p += 2;
    if (m === 0xd8 || (m >= 0xd0 && m <= 0xd7) || m === 0x01 || m === 0xff) continue;
    if (m === 0xd9) break;
    const len = u16(p), end = p + len;
    if (m === 0xdb) {
      // DQT: 8- or 16-bit quantisation tables
      for (let q = p + 2; q < end;) {
        const pq = d[q]! >> 4, tq = d[q]! & 15;
        const t = new Int32Array(64);
        q++;
        for (let i = 0; i < 64; i++) { t[ZIGZAG[i]!] = pq ? u16(q) : d[q]!; q += pq ? 2 : 1; }
        qt[tq] = t;
      }
    } else if (m === 0xc4) {
      // DHT: Huffman tables (class 0 = DC, 1 = AC)
      for (let q = p + 2; q < end;) {
        const tc = d[q]! >> 4, th = d[q]! & 15;
        const counts = d.subarray(q + 1, q + 17);
        const n = counts.reduce((a, c) => a + c, 0);
        const t = buildHuff(counts, d.subarray(q + 17, q + 17 + n));
        if (tc === 0) dcT[th] = t; else acT[th] = t;
        q += 17 + n;
      }
    } else if (m === 0xc0 || m === 0xc1 || m === 0xc2) {
      // SOF0/1 baseline/extended, SOF2 progressive
      progressive = m === 0xc2;
      height = u16(p + 3); width = u16(p + 5);
      const nc = d[p + 7]!;
      if (!width || !height || width * height > maxPixels || nc < 1 || nc > 4) return undefined;
      comps = [];
      for (let i = 0; i < nc; i++) { const q = p + 8 + i * 3; comps.push({ id: d[q]!, h: d[q + 1]! >> 4 || 1, v: d[q + 1]! & 15 || 1, tq: d[q + 2]!, bw: 0, bh: 0, blocks: new Int16Array(0), pred: 0, eobrun: 0 }); }
      hmax = Math.max(...comps.map((c) => c.h)); vmax = Math.max(...comps.map((c) => c.v));
      mcusX = Math.ceil(width / (8 * hmax)); mcusY = Math.ceil(height / (8 * vmax));
      // Blocks per component, padded to whole MCUs
      for (const c of comps) { c.bw = mcusX * c.h; c.bh = mcusY * c.v; c.blocks = new Int16Array(c.bw * c.bh * 64); }
    } else if (m >= 0xc3 && m <= 0xcf && m !== 0xc4 && m !== 0xc8 && m !== 0xcc) {
      // Lossless, hierarchical and arithmetic-coded JPEGs are not supported
      return undefined;
    } else if (m === 0xdd) restart = u16(p + 2);
    else if (m === 0xee && String.fromCharCode(d[p + 2]!, d[p + 3]!, d[p + 4]!, d[p + 5]!, d[p + 6]!) === "Adobe") adobe = d[p + 13] ?? 0;
    else if (m === 0xda) {
      // SOS: decode one scan, then continue after its entropy-coded data
      const ns = d[p + 2]!;
      const sc: Component[] = [];
      for (let i = 0; i < ns; i++) {
        const q = p + 3 + i * 2;
        const c = comps.find((x) => x.id === d[q]);
        if (!c) return undefined;
        const dcIdx = d[q + 1]! >> 4, acIdx = d[q + 1]! & 15;
        const dcTable = dcT[dcIdx], acTable = acT[acIdx];
        if (dcTable) c.dc = dcTable;
        if (acTable) c.ac = acTable;
        sc.push(c);
      }
      const q = p + 3 + ns * 2;
      const ss = d[q]!, se = d[q + 1]!, ah = d[q + 2]! >> 4, al = d[q + 2]! & 15;
      p = decodeScan(d, end, sc, mcusX, mcusY, restart, progressive, ss, se, ah, al, { width, height, hmax, vmax });
      continue;
    }
    p = end;
  }
  if (!width || comps.length === 0) return undefined;
  return toRgba(comps, qt, width, height, hmax, vmax, adobe);
}

/** Decodes the entropy-coded data of one scan; returns the offset after it. */
function decodeScan(d: Uint8Array, start: number, sc: Component[], mcusX: number, mcusY: number, restart: number, progressive: boolean, ss: number, se: number, ah: number, al: number, frame: { width: number; height: number; hmax: number; vmax: number }): number {
  let p = start, bitBuf = 0, bitCnt = 0;
  // Bit reader with 0xFF00 unstuffing; a marker ends the data (reads return zeros)
  const bit = (): number => {
    if (bitCnt === 0) {
      if (p >= d.length) return 0;
      const b = d[p]!;
      // 0xFF00 is a stuffed 0xFF; any other marker ends the entropy data (reads return zeros)
      if (b === 0xff) { if (d[p + 1] === 0) p++; else return 0; }
      p++; bitBuf = b; bitCnt = 8;
    }
    // Take the next most significant bit
    bitCnt--;
    return (bitBuf >> bitCnt) & 1;
  };
  const receive = (n: number): number => { let v = 0; for (let i = 0; i < n; i++) v = (v << 1) | bit(); return v; };
  const extend = (v: number, n: number): number => (n === 0 ? 0 : v < 1 << (n - 1) ? v - (1 << n) + 1 : v);
  const huff = (t: Huff | undefined): number => {
    // Read bit by bit until a (length, code) pair is in the table; a bad code decodes as 0
    if (!t) return 0;
    let code = 0;
    for (let len = 1; len <= 16; len++) { code = (code << 1) | bit(); const s = t.lookup.get((len << 16) | code); if (s !== undefined) return s; }
    return 0;
  };
  const decodeBlock = (c: Component, off: number): void => {
    // Coefficients land in this block's slot of the component plane
    const b = c.blocks;
    if (!progressive) {
      // Baseline: DC difference then run-length AC coefficients
      const t = huff(c.dc);
      c.pred += extend(receive(t), t);
      b[off] = c.pred;
      // Baseline AC: run/size pairs until end of block (s=0, r<15), or ZRL which skips 16
      for (let k = 1; k < 64;) {
        const rs = huff(c.ac), s = rs & 15, r = rs >> 4;
        if (s === 0) { if (r < 15) break; k += 16; continue; }
        k += r;
        if (k > 63) break;
        b[off + ZIGZAG[k]!] = extend(receive(s), s);
        k++;
      }
      return;
    }
    if (ss === 0) {
      // Progressive DC: first pass stores the shifted value, refinements add one bit
      if (ah === 0) { const t = huff(c.dc); c.pred += extend(receive(t), t); b[off] = c.pred << al; } else if (bit()) b[off] = b[off]! | (1 << al);
      return;
    }
    if (ah === 0) {
      // Progressive AC first pass with end-of-band runs
      if (c.eobrun > 0) { c.eobrun--; return; }
      for (let k = ss; k <= se;) {
        const rs = huff(c.ac), s = rs & 15, r = rs >> 4;
        if (s === 0) { if (r < 15) { c.eobrun = (1 << r) - 1 + (r ? receive(r) : 0); break; } k += 16; continue; }
        k += r;
        if (k > 63) break;
        b[off + ZIGZAG[k]!] = extend(receive(s), s) * (1 << al);
        k++;
      }
      return;
    }
    // Progressive AC refinement
    let k = ss;
    const p1 = 1 << al, m1 = -1 << al;
    if (c.eobrun <= 0) {
      for (; k <= se;) {
        const rs = huff(c.ac), s = rs & 15;
        let r = rs >> 4, val = 0;
        if (s === 0) { if (r < 15) { c.eobrun = (1 << r) + (r ? receive(r) : 0); break; } } else val = bit() ? p1 : m1;
        while (k <= se) {
          const z = off + ZIGZAG[k]!;
          if (b[z] !== 0) { if (bit() && (b[z]! & p1) === 0) b[z] = b[z]! >= 0 ? b[z]! + p1 : b[z]! + m1; }
          else { if (r === 0) { if (val !== 0) b[z] = val; k++; break; } r--; }
          k++;
        }
      }
    }
    if (c.eobrun > 0) {
      for (; k <= se; k++) { const z = off + ZIGZAG[k]!; if (b[z] !== 0 && bit() && (b[z]! & p1) === 0) b[z] = b[z]! >= 0 ? b[z]! + p1 : b[z]! + m1; }
      c.eobrun--;
    }
  };
  for (const c of sc) { c.pred = 0; c.eobrun = 0; }
  const single = sc.length === 1;
  // Non-interleaved scans walk only the component's real blocks (not the MCU padding); interleaved scans walk MCUs
  const c0 = sc[0]!;
  const perLine = Math.ceil(Math.ceil((frame.width * c0.h) / frame.hmax) / 8), perCol = Math.ceil(Math.ceil((frame.height * c0.v) / frame.vmax) / 8);
  const total = single ? perLine * perCol : mcusX * mcusY;
  for (let n = 0; n < total; n++) {
    // Restart interval: realign to the next marker and reset predictors
    if (restart && n > 0 && n % restart === 0) {
      bitCnt = 0;
      while (p + 1 < d.length && !(d[p] === 0xff && d[p + 1]! >= 0xd0 && d[p + 1]! <= 0xd7)) p++;
      p += 2;
      for (const c of sc) { c.pred = 0; c.eobrun = 0; }
    }
    if (single) {
      // Block (row, col) in the component grid, stored with the padded stride
      decodeBlock(c0, (Math.floor(n / perLine) * c0.bw + (n % perLine)) * 64);
    } else {
      const mx = n % mcusX, my = Math.floor(n / mcusX);
      for (const c of sc) for (let v = 0; v < c.v; v++) for (let h = 0; h < c.h; h++) decodeBlock(c, ((my * c.v + v) * c.bw + mx * c.h + h) * 64);
    }
  }
  // Skip to the next marker (end of this scan)
  while (p + 1 < d.length && !(d[p] === 0xff && d[p + 1] !== 0 && !(d[p + 1]! >= 0xd0 && d[p + 1]! <= 0xd7))) p++;
  return p;
}

/** Dequantises, inverse-DCTs, upsamples and converts colour. */
function toRgba(comps: Component[], qt: Int32Array[], w: number, h: number, hmax: number, vmax: number, adobe: number): DecodedImage {
  const planes = comps.map((c) => {
    // Missing quantisation table: identity
    const q = qt[c.tq] ?? new Int32Array(64).fill(1);
    const pw = c.bw * 8, plane = new Uint8Array(pw * c.bh * 8);
    const tmp = new Float32Array(64);
    // Dequantise and inverse-DCT each 8x8 block into the plane, level-shifted by 128
    for (let by = 0; by < c.bh; by++) for (let bx = 0; bx < c.bw; bx++) {
      const off = (by * c.bw + bx) * 64;
      for (let i = 0; i < 64; i++) tmp[i] = c.blocks[off + i]! * q[i]!;
      idct8x8(tmp);
      for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) plane[(by * 8 + y) * pw + bx * 8 + x] = Math.min(255, Math.max(0, Math.round(tmp[y * 8 + x]! + 128)));
    }
    return { plane, pw, sx: c.h / hmax, sy: c.v / vmax };
  });
  const out = new Uint8Array(w * h * 4);
  // Colour transform: 3 components are YCbCr unless Adobe says RGB; 4 are CMYK or YCCK (Adobe transform 2)
  const ycc = comps.length === 3 ? adobe !== 0 : comps.length === 4 && adobe === 2;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    // Sample each plane at its subsampling ratio (nearest neighbour)
    const s = planes.map((pl) => pl.plane[Math.floor(y * pl.sy) * pl.pw + Math.floor(x * pl.sx)] ?? 0);
    const o = (y * w + x) * 4;
    let r = s[0]!, g = s[0]!, b = s[0]!;
    if (comps.length >= 3) {
      if (ycc) { const Y = s[0]!, cb = s[1]! - 128, cr = s[2]! - 128; r = Y + 1.402 * cr; g = Y - 0.344136 * cb - 0.714136 * cr; b = Y + 1.772 * cb; }
      else { r = s[0]!; g = s[1]!; b = s[2]!; }
      if (comps.length === 4) {
        // Adobe stores CMYK inverted; K darkens every channel
        const k = s[3]! / 255;
        r = (adobe >= 0 ? r : 255 - r) * k; g = (adobe >= 0 ? g : 255 - g) * k; b = (adobe >= 0 ? b : 255 - b) * k;
      }
    }
    out[o] = Math.min(255, Math.max(0, Math.round(r))); out[o + 1] = Math.min(255, Math.max(0, Math.round(g))); out[o + 2] = Math.min(255, Math.max(0, Math.round(b))); out[o + 3] = 255;
  }
  return { width: w, height: h, rgba: out };
}

/** Separable floating-point 8×8 inverse DCT in place. */
function idct8x8(b: Float32Array): void {
  const c = (u: number): number => (u === 0 ? Math.SQRT1_2 : 1);
  const cos = new Float32Array(64);
  for (let x = 0; x < 8; x++) for (let u = 0; u < 8; u++) cos[x * 8 + u] = c(u) * Math.cos(((2 * x + 1) * u * Math.PI) / 16);
  const t = new Float32Array(64);
  // Rows, then columns
  for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) { let s = 0; for (let u = 0; u < 8; u++) s += cos[x * 8 + u]! * b[y * 8 + u]!; t[y * 8 + x] = s / 2; }
  for (let x = 0; x < 8; x++) for (let y = 0; y < 8; y++) { let s = 0; for (let v = 0; v < 8; v++) s += cos[y * 8 + v]! * t[v * 8 + x]!; b[y * 8 + x] = s / 2; }
}
