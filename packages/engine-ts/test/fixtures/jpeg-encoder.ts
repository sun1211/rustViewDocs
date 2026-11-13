// Test-only baseline JPEG encoder (performance round 3, phase 0): gives deterministic JPEGs of any size without committing
// binary assets. Supports grey, 4:4:4 and 4:2:0 YCbCr, Adobe CMYK and YCCK, an optional restart interval, and Huffman tables
// built from the picture's own statistics (ITU T.81 Annex K.2), so the codes have many different lengths, like a real file.
// It is not a good encoder (a float DCT, no tuning); it only has to produce valid files the decoder under test can read.

/** What the encoder is asked to make. */
export interface JpegOptions {
  /** Colour layout: grey (1 component), 4:4:4 or 4:2:0 YCbCr (3), Adobe CMYK (4, transform 0) or YCCK (4, transform 2). */
  readonly layout?: "gray" | "444" | "420" | "cmyk" | "ycck";
  /** 1..100, scaling the Annex K tables like libjpeg does (default 80). */
  readonly quality?: number;
  /** MCUs between restart markers (default none). */
  readonly restart?: number;
}

/** Annex K.1 luminance quantisation table (natural order). */
const Q_LUMA = [16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99];
/** Annex K.1 chrominance quantisation table (natural order). */
const Q_CHROMA = [17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99, ...new Array<number>(32).fill(99)];
/** Zig-zag order: position in the scan → index in the natural 8x8 block. */
const ZZ = [0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63];

/** The 1-D DCT basis c(u)·cos((2x+1)·u·π/16)/2, used for both passes of the forward transform. */
const BASIS = (() => {
  const t = new Float64Array(64);
  for (let u = 0; u < 8; u++) for (let x = 0; x < 8; x++) t[u * 8 + x] = ((u === 0 ? Math.SQRT1_2 : 1) * Math.cos(((2 * x + 1) * u * Math.PI) / 16)) / 2;
  return t;
})();

/** One image component: sampling factors, quantisation and Huffman table ids, the plane it encodes and its quantised blocks. */
interface Comp { readonly id: number; readonly h: number; readonly v: number; readonly q: number; plane: Uint8Array; pw: number; ph: number; blocks: Int16Array; bw: number; bh: number }

/** A Huffman table in canonical form: counts per length, symbols in code order, and the (code, length) of every symbol. */
interface Table { readonly counts: number[]; readonly symbols: number[]; readonly codes: Int32Array; readonly lens: Uint8Array }

/** Scales a base table by quality (libjpeg's formula) and clamps to 1..255. */
function scaleTable(base: readonly number[], quality: number): number[] {
  const q = Math.min(100, Math.max(1, quality)), s = q < 50 ? 5000 / q : 200 - q * 2;
  return base.map((v) => Math.min(255, Math.max(1, Math.floor((v * s + 50) / 100))));
}

/** The category (bit length) of a coefficient magnitude. */
const category = (v: number): number => { let a = Math.abs(v), n = 0; while (a) { n++; a >>= 1; } return n; };

/** Builds optimal length-limited Huffman counts for symbol frequencies (T.81 K.2 and K.3). */
function buildTable(freq: readonly number[]): Table {
  // 1. Frequencies plus a reserved symbol (256) with count 1, so that no real symbol gets the all-ones code
  const f = [...freq]; f[256] = 1;
  if (!freq.some((v) => v > 0)) f[0] = 1;
  const real = (i: number): boolean => i < 256 && (freq[i]! > 0 || (i === 0 && !freq.some((v) => v > 0)));
  const size = new Array<number>(257).fill(0), others = new Array<number>(257).fill(-1);
  // 2. Repeatedly merge the two least frequent trees, lengthening the code of every symbol inside them
  for (;;) {
    const ids: number[] = [];
    for (let i = 0; i <= 256; i++) if (f[i]! > 0) ids.push(i);
    if (ids.length < 2) break;
    // The least frequent tree (the largest symbol on ties) and the next one
    let c1 = ids[0]!;
    for (const i of ids) if (f[i]! <= f[c1]!) c1 = i;
    let c2 = -1;
    for (const i of ids) if (i !== c1 && (c2 < 0 || f[i]! <= f[c2]!)) c2 = i;
    f[c1] = f[c1]! + f[c2]!; f[c2] = 0;
    // Every symbol chained under c1 and under c2 moves one level down; c2's chain is appended to c1's
    for (let i = c1; ; i = others[i]!) { size[i] = size[i]! + 1; if (others[i] === -1) { others[i] = c2; break; } }
    for (let i = c2; i !== -1; i = others[i]!) size[i] = size[i]! + 1;
  }
  // 3. Count symbols per code length, then limit lengths to 16 bits by moving the longest codes up
  const bits = new Array<number>(48).fill(0);
  for (let i = 0; i <= 256; i++) if (size[i]! > 0) bits[size[i]!] = bits[size[i]!]! + 1;
  for (let i = 47; i > 16; i--) {
    while (bits[i]! > 0) {
      let j = i - 2;
      while (bits[j] === 0) j--;
      bits[i] = bits[i]! - 2; bits[i - 1] = bits[i - 1]! + 1; bits[j + 1] = bits[j + 1]! + 2; bits[j] = bits[j]! - 1;
    }
  }
  // The reserved symbol held the longest code; remove it again
  let r = 16;
  while (bits[r] === 0) r--;
  bits[r] = bits[r]! - 1;
  // 4. Symbols ordered by their original code length (then value), and the canonical codes
  const symbols: number[] = [];
  for (let len = 1; len <= 47; len++) for (let s = 0; s < 256; s++) if (size[s] === len && real(s)) symbols.push(s);
  const counts = bits.slice(1, 17);
  const codes = new Int32Array(256), lens = new Uint8Array(256);
  let c = 0, k = 0;
  for (let len = 1; len <= 16; len++) {
    for (let i = 0; i < counts[len - 1]!; i++) { codes[symbols[k]!] = c++; lens[symbols[k]!] = len; k++; }
    c <<= 1;
  }
  return { counts, symbols, codes, lens };
}

/** Growable byte buffer with a bit writer on top (0xFF stuffing, marker alignment). */
class Writer {
  buf = new Uint8Array(1 << 16);
  len = 0;
  private acc = 0;
  private n = 0;
  byte(b: number): void {
    if (this.len === this.buf.length) { const bigger = new Uint8Array(this.buf.length * 2); bigger.set(this.buf); this.buf = bigger; }
    this.buf[this.len++] = b;
  }
  /** Appends `len` bits MSB first, flushing whole bytes (a 0xFF data byte is followed by 0x00). */
  put(value: number, len: number): void {
    // One bit at a time keeps the stuffing rule simple: a whole byte is flushed as soon as eight bits are in
    for (let i = len - 1; i >= 0; i--) {
      this.acc = (this.acc << 1) | ((value >> i) & 1); this.n++;
      if (this.n === 8) { this.byte(this.acc); if (this.acc === 0xff) this.byte(0); this.acc = 0; this.n = 0; }
    }
  }
  /** Pads the last byte with ones, as the standard asks before a marker. */
  align(): void { if (this.n > 0) this.put(0x7f, 8 - this.n); }
}

/** Encodes straight-alpha RGBA (alpha ignored) as a JPEG. */
export function encodeJpeg(width: number, height: number, rgba: Uint8Array, o: JpegOptions = {}): Uint8Array {
  // The steps below: planes, components, DCT, statistics, headers, entropy-coded data
  const layout = o.layout ?? "444", quality = o.quality ?? 80;
  const lq = scaleTable(Q_LUMA, quality), cq = scaleTable(Q_CHROMA, quality);
  const n = width * height;
  const clamp = (v: number): number => Math.min(255, Math.max(0, Math.round(v)));
  // 1. Planes: grey; YCbCr (JFIF matrix); or four channels (Adobe CMYK is stored inverted: the decoder multiplies by K)
  const count = layout === "gray" ? 1 : layout === "cmyk" || layout === "ycck" ? 4 : 3;
  const planes: Uint8Array[] = [];
  for (let c = 0; c < count; c++) planes.push(new Uint8Array(n));
  for (let i = 0; i < n; i++) {
    const r = rgba[i * 4]!, g = rgba[i * 4 + 1]!, b = rgba[i * 4 + 2]!;
    if (layout === "cmyk") { planes[0]![i] = r; planes[1]![i] = g; planes[2]![i] = b; planes[3]![i] = 255 - ((i * 7) & 63); continue; }
    const y = 0.299 * r + 0.587 * g + 0.114 * b;
    planes[0]![i] = clamp(y);
    if (layout === "gray") continue;
    planes[1]![i] = clamp(128 - 0.168736 * r - 0.331264 * g + 0.5 * b); planes[2]![i] = clamp(128 + 0.5 * r - 0.418688 * g - 0.081312 * b);
    if (layout === "ycck") planes[3]![i] = 255 - ((i * 7) & 63);
  }
  // 2. Components and sampling: 4:2:0 doubles the luma grid in both directions, chroma planes are averaged 2x2
  const sub = layout === "420";
  const hmax = sub ? 2 : 1;
  const comps: Comp[] = planes.map((plane, i) => {
    const chroma = (layout === "444" || layout === "420" || layout === "ycck") && (i === 1 || i === 2);
    return { id: i + 1, h: sub && i === 0 ? 2 : 1, v: sub && i === 0 ? 2 : 1, q: chroma ? 1 : 0, plane, pw: width, ph: height, blocks: new Int16Array(0), bw: 0, bh: 0 };
  });
  const mcusX = Math.ceil(width / (8 * hmax)), mcusY = Math.ceil(height / (8 * hmax));
  for (const c of comps) {
    // Chroma of a subsampled picture: average each 2x2 block of the full plane
    if (sub && c.h === 1) {
      const w2 = Math.ceil(width / 2), h2 = Math.ceil(height / 2), q = new Uint8Array(w2 * h2);
      for (let y = 0; y < h2; y++) for (let x = 0; x < w2; x++) {
        let s = 0;
        for (let dy = 0; dy < 2; dy++) for (let dx = 0; dx < 2; dx++) s += c.plane[Math.min(height - 1, y * 2 + dy) * width + Math.min(width - 1, x * 2 + dx)]!;
        q[y * w2 + x] = Math.round(s / 4);
      }
      c.plane = q; c.pw = w2; c.ph = h2;
    }
    c.bw = mcusX * c.h; c.bh = mcusY * c.v;
    // 3. Forward DCT and quantisation of every block (edges replicate the last pixel)
    c.blocks = new Int16Array(c.bw * c.bh * 64);
    const qt = c.q === 0 ? lq : cq;
    const tmp = new Float64Array(64), res = new Float64Array(64);
    for (let by = 0; by < c.bh; by++) for (let bx = 0; bx < c.bw; bx++) {
      for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) tmp[y * 8 + x] = c.plane[Math.min(c.ph - 1, by * 8 + y) * c.pw + Math.min(c.pw - 1, bx * 8 + x)]! - 128;
      // Rows then columns of the separable transform
      for (let y = 0; y < 8; y++) for (let u = 0; u < 8; u++) { let s = 0; for (let x = 0; x < 8; x++) s += BASIS[u * 8 + x]! * tmp[y * 8 + x]!; res[y * 8 + u] = s; }
      for (let u = 0; u < 8; u++) for (let v = 0; v < 8; v++) { let s = 0; for (let y = 0; y < 8; y++) s += BASIS[v * 8 + y]! * res[y * 8 + u]!; tmp[v * 8 + u] = s; }
      const off = (by * c.bw + bx) * 64;
      for (let i = 0; i < 64; i++) c.blocks[off + i] = Math.round(tmp[i]! / qt[i]!);
    }
  }
  // 4. One walk over the blocks in scan order, used twice: first to count symbols, then to write the codes
  interface Sink { dc(c: Comp, sym: number, bits: number): void; ac(c: Comp, sym: number, bits: number): void; mcu(index: number): void }
  const walk = (sink: Sink): void => {
    // The DC predictor of each component, reset at the start of every restart interval
    const pred = new Map<Comp, number>();
    for (let m = 0; m < mcusX * mcusY; m++) {
      // A restart interval starts with zero predictors
      if (o.restart && m % o.restart === 0) pred.clear();
      sink.mcu(m);
      const mx = m % mcusX, my = Math.floor(m / mcusX);
      for (const c of comps) for (let v = 0; v < c.v; v++) for (let h = 0; h < c.h; h++) {
        const off = ((my * c.v + v) * c.bw + mx * c.h + h) * 64;
        const diff = c.blocks[off]! - (pred.get(c) ?? 0);
        pred.set(c, c.blocks[off]!);
        const ds = category(diff);
        sink.dc(c, ds, diff < 0 ? diff - 1 + (1 << ds) : diff);
        // Zero runs in zig-zag order: ZRL (0xF0) for every 16 zeros, and an end-of-block (0x00) when only zeros remain
        let run = 0;
        for (let k = 1; k < 64; k++) {
          const val = c.blocks[off + ZZ[k]!]!;
          if (val === 0) { run++; continue; }
          while (run > 15) { sink.ac(c, 0xf0, 0); run -= 16; }
          const s = category(val);
          sink.ac(c, (run << 4) | s, val < 0 ? val - 1 + (1 << s) : val);
          run = 0;
        }
        if (run > 0) sink.ac(c, 0x00, 0);
      }
    }
  };
  const tableOf = (c: Comp): number => c.q;
  const dcFreq = [new Array<number>(256).fill(0), new Array<number>(256).fill(0)];
  const acFreq = [new Array<number>(256).fill(0), new Array<number>(256).fill(0)];
  walk({
    dc: (c, sym) => { dcFreq[tableOf(c)]![sym] = dcFreq[tableOf(c)]![sym]! + 1; },
    ac: (c, sym) => { acFreq[tableOf(c)]![sym] = acFreq[tableOf(c)]![sym]! + 1; },
    mcu: () => undefined,
  });
  const dcT = dcFreq.map(buildTable), acT = acFreq.map(buildTable);
  // 5. Headers
  const w = new Writer();
  const seg = (marker: number, data: readonly number[]): void => { w.byte(0xff); w.byte(marker); w.byte((data.length + 2) >> 8); w.byte((data.length + 2) & 255); for (const b of data) w.byte(b); };
  w.byte(0xff); w.byte(0xd8);
  if (layout === "cmyk" || layout === "ycck") seg(0xee, [0x41, 0x64, 0x6f, 0x62, 0x65, 0, 100, 0, 0, 0, 0, layout === "ycck" ? 2 : 0]);
  const zz = (t: readonly number[]): number[] => ZZ.map((i) => t[i]!);
  seg(0xdb, [0, ...zz(lq)]);
  if (comps.some((c) => c.q === 1)) seg(0xdb, [1, ...zz(cq)]);
  seg(0xc0, [8, height >> 8, height & 255, width >> 8, width & 255, comps.length, ...comps.flatMap((c) => [c.id, (c.h << 4) | c.v, c.q])]);
  for (const t of new Set(comps.map(tableOf))) { seg(0xc4, [t, ...dcT[t]!.counts, ...dcT[t]!.symbols]); seg(0xc4, [0x10 | t, ...acT[t]!.counts, ...acT[t]!.symbols]); }
  if (o.restart) seg(0xdd, [o.restart >> 8, o.restart & 255]);
  seg(0xda, [comps.length, ...comps.flatMap((c) => [c.id, (tableOf(c) << 4) | tableOf(c)]), 0, 63, 0]);
  // 6. Entropy-coded data, with a restart marker between intervals
  let restartNo = 0;
  walk({
    mcu: (index) => { if (o.restart && index > 0 && index % o.restart === 0) { w.align(); w.byte(0xff); w.byte(0xd0 + (restartNo++ & 7)); } },
    dc: (c, sym, bits) => { const t = dcT[tableOf(c)]!; w.put(t.codes[sym]!, t.lens[sym]!); if (sym > 0) w.put(bits, sym); },
    ac: (c, sym, bits) => { const t = acT[tableOf(c)]!; w.put(t.codes[sym]!, t.lens[sym]!); if ((sym & 15) > 0) w.put(bits, sym & 15); },
  });
  w.align();
  w.byte(0xff); w.byte(0xd9);
  return w.buf.slice(0, w.len);
}
