// Stream filters (ISO 32000-2 §7.4): Flate, LZW, ASCII85, ASCIIHex, RunLength and the PNG/TIFF predictors.
// Image codecs (DCT, CCITT, JBIG2, JPX) stop the chain and are returned to the caller, which knows the image's size.
// Decoding is tolerant (a damaged stream keeps what was decoded) and bounded (output cap, checked as bytes appear).
// Engine: $PDFCRAFT filters::decode_tolerant / decode (Filter, Params), hayro-syntax filter/{lzw_flate,ascii_85,ascii_hex,run_length}.

import { LimitError } from "@viewdocs/core";
import { Inflate } from "fflate";
import { PdfStream, dictOf, isArray, isName, numberOf, type PdfDict, type PdfObj } from "./objects.js";

/** Filters that produce pixels and need the image dictionary; the chain ends at one of them. */
export type ImageFilter = "DCTDecode" | "JPXDecode" | "JBIG2Decode" | "CCITTFaxDecode";

/** An image codec left for the image decoder, with its decode parameters. */
export interface ImageCodec { readonly filter: ImageFilter; readonly parms: PdfDict | undefined }

/** The result of running a stream's filter chain. */
export interface DecodedStream {
  /** Bytes after every non-image filter. */
  readonly data: Uint8Array;
  /** Set when the chain ends in an image codec. */
  readonly image?: ImageCodec;
  /** True when a filter hit damaged data and returned what it had. */
  readonly partial: boolean;
}

/** Full filter name for an inline-image abbreviation (`Fl` → `FlateDecode`); other names pass through. */
export function filterName(n: string): string {
  switch (n) {
    // Inline images abbreviate filter names; the full names are used everywhere else
    case "Fl": return "FlateDecode";
    // The short names are those allowed in inline images (ISO 32000-2 Table 93)
    case "LZW": return "LZWDecode";
    case "A85": return "ASCII85Decode";
    case "AHx": return "ASCIIHexDecode";
    case "RL": return "RunLengthDecode";
    case "CCF": return "CCITTFaxDecode";
    case "DCT": return "DCTDecode";
    default: return n;
  }
}

/** The filter names and their parameter dictionaries of a stream dictionary, in application order. */
export function filterChain(dict: PdfDict, resolve: (o: PdfObj) => PdfObj): { readonly name: string; readonly parms: PdfDict | undefined }[] {
  // /Filter is a name or an array of names; /DecodeParms a dictionary or an array aligned with it (inline images use /F and /DP)
  const f = resolve(dict.get("Filter") ?? dict.get("F"));
  const p = resolve(dict.get("DecodeParms") ?? dict.get("DP"));
  const names: PdfObj[] = isArray(f) ? f.map(resolve) : f === undefined ? [] : [f];
  const parms: PdfObj[] = isArray(p) ? p.map(resolve) : p === undefined ? [] : [p];
  const out: { name: string; parms: PdfDict | undefined }[] = [];
  // A single parameter dictionary belongs to a single filter; arrays are matched by position
  names.forEach((n, i) => {
    if (isName(n)) out.push({ name: filterName(n.name), parms: dictOf(isArray(f) ? parms[i] : i === 0 ? parms[0] : undefined) });
  });
  return out.slice(0, 16);
}

/** Runs the whole chain of a stream. `maxOutput` bounds every filter's output (a decompression bomb throws `LimitError`). */
export function decodeStream(stream: PdfStream, resolve: (o: PdfObj) => PdfObj, maxOutput: number): DecodedStream {
  const chain = filterChain(stream.dict, resolve);
  let data = stream.raw;
  let partial = false;
  // Apply each filter in order; an image codec ends the chain and is handed back
  for (const { name, parms } of chain) {
    // An image codec ends the chain: the image decoder finishes the job with the dictionary's size information
    if (name === "DCTDecode" || name === "JPXDecode" || name === "JBIG2Decode" || name === "CCITTFaxDecode") return { data, image: { filter: name, parms }, partial };
    const r = applyFilter(name, data, parms, resolve, maxOutput);
    data = r.data;
    partial ||= r.partial;
  }
  return { data, partial };
}

/** One non-image filter. Unknown filters leave the data as they found it (the page shows what it can). */
function applyFilter(name: string, data: Uint8Array, parms: PdfDict | undefined, resolve: (o: PdfObj) => PdfObj, max: number): { data: Uint8Array; partial: boolean } {
  switch (name) {
    case "FlateDecode": {
      const r = inflate(data, max);
      return { data: predict(r.data, parms, resolve, max), partial: r.partial };
    }
    case "LZWDecode": {
      // EarlyChange defaults to 1 (the code width grows one code early)
      const early = numberOf(resolve(parms?.get("EarlyChange"))) ?? 1;
      const r = lzwDecode(data, early !== 0, max);
      return { data: predict(r.data, parms, resolve, max), partial: r.partial };
    }
    case "ASCII85Decode": return ascii85(data, max);
    case "ASCIIHexDecode": return asciiHex(data, max);
    case "RunLengthDecode": return runLength(data, max);
    // Crypt filters were handled when the object was read; anything else is passed through
    default: return { data, partial: false };
  }
}

/** Slice size fed to the inflater: bounds the output of one step to ~1000x this, so a bomb cannot allocate before the check. */
const INFLATE_SLICE = 4096;

/** zlib/deflate decoding that keeps the bytes decoded before an error. */
export function inflate(data: Uint8Array, max: number): { data: Uint8Array; partial: boolean } {
  // 1. Skip a valid two-byte zlib header; otherwise treat the bytes as raw deflate (damaged writers omit the header)
  let start = 0;
  if (data.length >= 2 && (data[0]! & 0x0f) === 8 && ((data[0]! << 8) | data[1]!) % 31 === 0) start = (data[1]! & 0x20) !== 0 ? 6 : 2;
  const chunks: Uint8Array[] = [];
  let total = 0;
  let partial = false;
  const run = (from: number): void => {
    // 2. Feed small slices; the handler enforces the output cap as each chunk appears
    const inf = new Inflate((chunk) => {
      total += chunk.length;
      if (total > max) throw new LimitError("maxStreamBytes", total, max);
      chunks.push(chunk);
    });
    // Slices are pushed as non-final so the output of everything before a damaged spot is emitted; the closing empty
    // final push throws when the stream ended early, which marks the result as partial
    for (let o = from; o < data.length; o += INFLATE_SLICE) inf.push(data.subarray(o, Math.min(data.length, o + INFLATE_SLICE)), false);
    inf.push(new Uint8Array(0), true);
  };
  try {
    run(start);
  } catch (e) {
    // The cap is a hard error; any other failure is damaged data and keeps the partial output
    if (e instanceof LimitError) throw e;
    partial = true;
    // Nothing decoded and a header was skipped: the header was a coincidence, try raw deflate from the first byte
    if (total === 0 && start > 0) {
      partial = false;
      try { run(0); } catch (e2) { if (e2 instanceof LimitError) throw e2; partial = true; }
    }
  }
  return { data: concat(chunks, total), partial };
}

/** Joins chunks into one buffer. */
function concat(chunks: readonly Uint8Array[], total: number): Uint8Array {
  if (chunks.length === 1) return chunks[0]!;
  const out = new Uint8Array(total);
  let o = 0;
  // Copy each chunk at its offset
  for (const c of chunks) { out.set(c, o); o += c.length; }
  return out;
}

/** A growable byte buffer with a hard cap. */
class ByteSink {
  buf: Uint8Array;
  len = 0;

  constructor(readonly max: number, initial = 4096) {
    this.buf = new Uint8Array(Math.max(16, Math.min(initial, max)));
  }

  /** Makes room for `n` more bytes, doubling; throws LimitError past the cap. */
  private grow(n: number): void {
    // Grow geometrically, never past the cap
    const need = this.len + n;
    if (need > this.max) throw new LimitError("maxStreamBytes", need, this.max);
    if (need <= this.buf.length) return;
    // Double until it fits, never past the cap
    let size = this.buf.length;
    while (size < need) size = Math.min(this.max, size * 2);
    const next = new Uint8Array(size);
    next.set(this.buf.subarray(0, this.len));
    this.buf = next;
  }

  /** Appends one byte. */
  push(b: number): void {
    if (this.len >= this.buf.length) this.grow(1);
    this.buf[this.len++] = b;
  }

  /** Appends a range of bytes. */
  append(src: Uint8Array, from: number, to: number): void {
    this.grow(to - from);
    this.buf.set(src.subarray(from, to), this.len);
    this.len += to - from;
  }

  /** The bytes written so far. */
  result(): Uint8Array {
    return this.buf.subarray(0, this.len);
  }
}

/** LZW decoding (ISO 32000-2 §7.4.4): 9–12 bit codes, clear = 256, end = 257, optional early change. */
export function lzwDecode(data: Uint8Array, early: boolean, max: number): { data: Uint8Array; partial: boolean } {
  const prefix = new Int32Array(4096);
  const suffix = new Uint8Array(4096);
  const length = new Uint16Array(4096);
  // Entries 0..255 are the single bytes
  for (let i = 0; i < 256; i++) { suffix[i] = i; length[i] = 1; prefix[i] = -1; }
  const out = new ByteSink(max, data.length * 4);
  let nextCode = 258;
  let codeLen = 9;
  let prev = -1;
  let bitBuf = 0;
  let bitCnt = 0;
  let pos = 0;
  let partial = false;
  const tmp = new Uint8Array(4096);
  // Writes the string of `code` into the sink, returning its first byte
  const emit = (code: number): number => {
    const n = length[code]!;
    // Walk the prefix chain backwards into a scratch buffer, then append forwards
    let c = code;
    for (let i = n - 1; i >= 0; i--) { tmp[i] = suffix[c]!; c = prefix[c]!; }
    out.append(tmp, 0, n);
    return tmp[0]!;
  };
  // Read codes until the end code or the end of the data
  for (;;) {
    while (bitCnt < codeLen && pos < data.length) { bitBuf = ((bitBuf << 8) | data[pos++]!) >>> 0; bitCnt += 8; }
    if (bitCnt < codeLen) break;
    const code = (bitBuf >>> (bitCnt - codeLen)) & ((1 << codeLen) - 1);
    bitCnt -= codeLen;
    bitBuf &= (1 << bitCnt) - 1;
    if (code === 256) { nextCode = 258; codeLen = 9; prev = -1; continue; }
    if (code === 257) break;
    if (prev < 0) {
      // First code after a clear must be a literal
      if (code > 255) { partial = true; break; }
      out.push(code);
      prev = code;
      continue;
    }
    let first: number;
    if (code < nextCode) first = emit(code);
    else if (code === nextCode && nextCode < 4096) {
      // The "KwKwK" case: the string is the previous string plus its own first byte
      first = emit(prev);
      out.push(first);
    } else { partial = true; break; }
    // Add prev + first(cur) to the table while there is room
    if (nextCode < 4096) {
      prefix[nextCode] = prev;
      suffix[nextCode] = first;
      length[nextCode] = (length[prev]! + 1) & 0xffff;
      nextCode++;
    }
    // The code width grows when the table reaches the next power of two (one code early by default)
    const limit = nextCode + (early ? 1 : 0);
    if (limit >= 2048) codeLen = 12;
    else if (limit >= 1024) codeLen = 11;
    else if (limit >= 512) codeLen = 10;
    prev = code;
  }
  return { data: out.result(), partial };
}

/** ASCII85 decoding (§7.4.3): groups of five characters make four bytes; `z` is four zero bytes; `~>` ends the data. */
function ascii85(data: Uint8Array, max: number): { data: Uint8Array; partial: boolean } {
  const out = new ByteSink(max, data.length);
  const group: number[] = [];
  const flush = (n: number): void => {
    // A group of n characters (2..5) yields n-1 bytes after padding with 'u' (84)
    let v = 0;
    for (let i = 0; i < 5; i++) v = v * 85 + (i < n ? group[i]! : 84);
    for (let i = 0; i < n - 1; i++) out.push(Math.floor(v / 2 ** (24 - 8 * i)) & 0xff);
  };
  // Characters '!'..'u' accumulate; whitespace is skipped; "~" ends the data; the optional "<~" prefix is skipped
  let i = 0;
  if (data[0] === 0x3c && data[1] === 0x7e) i = 2;
  for (; i < data.length; i++) {
    const c = data[i]!;
    if (c === 0x7e) break;
    if (c === 0x7a && group.length === 0) { out.push(0); out.push(0); out.push(0); out.push(0); continue; }
    if (c < 0x21 || c > 0x75) continue;
    group.push(c - 33);
    if (group.length === 5) { flush(5); group.length = 0; }
  }
  // A final partial group of 2–4 characters still yields bytes
  if (group.length >= 2) flush(group.length);
  return { data: out.result(), partial: false };
}

/** ASCIIHex decoding (§7.4.2): pairs of hex digits; `>` ends the data; an odd last digit is padded with 0. */
function asciiHex(data: Uint8Array, max: number): { data: Uint8Array; partial: boolean } {
  const out = new ByteSink(max, data.length >> 1);
  let hi = -1;
  // Pair up digits, skipping everything that is not hex
  for (let i = 0; i < data.length; i++) {
    const c = data[i]!;
    // > ends the hex data
    if (c === 0x3e) break;
    const v = c >= 48 && c <= 57 ? c - 48 : c >= 65 && c <= 70 ? c - 55 : c >= 97 && c <= 102 ? c - 87 : -1;
    if (v < 0) continue;
    if (hi < 0) hi = v; else { out.push(hi * 16 + v); hi = -1; }
  }
  if (hi >= 0) out.push(hi * 16);
  return { data: out.result(), partial: false };
}

/** RunLength decoding (§7.4.5): a length byte 0..127 copies the next n+1 bytes, 129..255 repeats the next byte 257-n times, 128 ends. */
function runLength(data: Uint8Array, max: number): { data: Uint8Array; partial: boolean } {
  const out = new ByteSink(max, data.length * 2);
  let i = 0;
  // Each run is a length byte followed by literal bytes or one repeated byte
  while (i < data.length) {
    const n = data[i++]!;
    // 128 ends the data
    if (n === 128) break;
    if (n < 128) {
      const end = Math.min(data.length, i + n + 1);
      out.append(data, i, end);
      i = end;
    } else {
      const b = data[i++];
      // A repeat run cut short by the end of the data stops the decoding
      if (b === undefined) break;
      for (let k = 0; k < 257 - n; k++) out.push(b);
    }
  }
  return { data: out.result(), partial: false };
}

/** Undoes a PNG (10–15) or TIFF (2) predictor from /DecodeParms. Parameters outside sane ranges leave the data unchanged. */
function predict(data: Uint8Array, parms: PdfDict | undefined, resolve: (o: PdfObj) => PdfObj, max: number): Uint8Array {
  const predictor = numberOf(resolve(parms?.get("Predictor"))) ?? 1;
  if (predictor < 2) return data;
  const colors = numberOf(resolve(parms?.get("Colors"))) ?? 1;
  const bpc = numberOf(resolve(parms?.get("BitsPerComponent"))) ?? 8;
  const columns = numberOf(resolve(parms?.get("Columns"))) ?? 1;
  // Guard the three numbers: they come from the file and size the row buffers
  if (!Number.isInteger(colors) || colors < 1 || colors > 32 || ![1, 2, 4, 8, 16].includes(bpc) || !Number.isInteger(columns) || columns < 1 || columns > 1 << 24) return data;
  const rowBytes = Math.ceil((colors * bpc * columns) / 8);
  const bpp = Math.max(1, Math.ceil((colors * bpc) / 8));
  // Predictor 2 is TIFF; 10 to 15 are PNG row filters
  if (predictor === 2) return tiffPredict(data, rowBytes, colors, bpc);
  // PNG predictors: every row starts with its own filter type byte
  const rows = Math.ceil(data.length / (rowBytes + 1));
  if (rows * rowBytes > max) throw new LimitError("maxStreamBytes", rows * rowBytes, max);
  const out = new Uint8Array(rows * rowBytes);
  let prev = new Uint8Array(rowBytes);
  for (let r = 0; r < rows; r++) {
    const src = r * (rowBytes + 1);
    const type = data[src] ?? 0;
    const cur = out.subarray(r * rowBytes, (r + 1) * rowBytes);
    // The last row of a truncated stream may be short: missing bytes read as 0
    for (let i = 0; i < rowBytes; i++) {
      const x = data[src + 1 + i] ?? 0;
      const a = i >= bpp ? cur[i - bpp]! : 0;
      const b = prev[i]!;
      const c = i >= bpp ? prev[i - bpp]! : 0;
      switch (type) {
        case 1: cur[i] = (x + a) & 0xff; break;
        case 2: cur[i] = (x + b) & 0xff; break;
        case 3: cur[i] = (x + ((a + b) >> 1)) & 0xff; break;
        case 4: {
          // Paeth: the neighbour closest to a + b - c
          const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c);
          cur[i] = (x + (pa <= pb && pa <= pc ? a : pb <= pc ? b : c)) & 0xff;
          break;
        }
        default: cur[i] = x;
      }
    }
    prev = cur;
  }
  return out;
}

/** TIFF predictor 2: each sample is stored as the difference to the one `colors` samples to its left. */
function tiffPredict(data: Uint8Array, rowBytes: number, colors: number, bpc: number): Uint8Array {
  const out = Uint8Array.from(data);
  const rows = Math.floor(out.length / rowBytes);
  // Only whole-byte samples are handled (8 and 16 bits); packed samples are left as they are
  // 8-bit samples add the sample `colors` places to the left; 16-bit samples add as big-endian pairs
  if (bpc === 8) {
    for (let r = 0; r < rows; r++) for (let i = colors; i < rowBytes; i++) out[r * rowBytes + i] = (out[r * rowBytes + i]! + out[r * rowBytes + i - colors]!) & 0xff;
  } else if (bpc === 16) {
    for (let r = 0; r < rows; r++) {
      for (let i = colors * 2; i + 1 < rowBytes; i += 2) {
        const o = r * rowBytes + i, p = o - colors * 2;
        const v = (((out[o]! << 8) | out[o + 1]!) + ((out[p]! << 8) | out[p + 1]!)) & 0xffff;
        out[o] = v >> 8;
        out[o + 1] = v & 0xff;
      }
    }
  }
  return out;
}
