// CCITT fax decoding (ITU-T T.4 Group 3 one- and two-dimensional, T.6 Group 4) for /CCITTFaxDecode images.
// Output is packed 1-bit rows as the PDF filter gives them: 0 = black unless /BlackIs1. Damaged data keeps the rows
// decoded so far (the rest is white). Columns and rows are bounded before anything is allocated.
// Engine: $PDFCRAFT filters ccitt.rs (CcittParams, decode_ccitt_within: k, columns, rows, end_of_line, encoded_byte_align,
// black_is_1; MAX_CCITT_COLUMNS), hayro-syntax filter/ccitt.rs. The code tables are the public T.4 tables: the terminating
// codes (runs 0–63) were checked against the reference's own test tables; the make-up codes follow the standard.

/** Parameters of the filter (ISO 32000-2 Table 11). */
export interface CcittParams {
  /** K < 0: Group 4; K = 0: Group 3 1-D; K > 0: Group 3 mixed 1-D/2-D. */
  readonly k: number;
  readonly columns: number;
  readonly rows: number;
  readonly blackIs1: boolean;
  /** Every row starts on a byte boundary. */
  readonly byteAlign: boolean;
}

/** Widest row accepted. */
const MAX_COLUMNS = 1 << 16;

/** Terminating codes for runs 0..63. */
const WHITE_TERM = ("00110101 000111 0111 1000 1011 1100 1110 1111 10011 10100 00111 01000 001000 000011 110100 110101 101010 101011 " +
  "0100111 0001100 0001000 0010111 0000011 0000100 0101000 0101011 0010011 0100100 0011000 00000010 00000011 00011010 " +
  "00011011 00010010 00010011 00010100 00010101 00010110 00010111 00101000 00101001 00101010 00101011 00101100 00101101 " +
  "00000100 00000101 00001010 00001011 01010010 01010011 01010100 01010101 00100100 00100101 01011000 01011001 01011010 " +
  "01011011 01001010 01001011 00110010 00110011 00110100").split(" ");
const BLACK_TERM = ("0000110111 010 11 10 011 0011 0010 00011 000101 000100 0000100 0000101 0000111 00000100 00000111 000011000 0000010111 " +
  "0000011000 0000001000 00001100111 00001101000 00001101100 00000110111 00000101000 00000010111 00000011000 " +
  "000011001010 000011001011 000011001100 000011001101 000001101000 000001101001 000001101010 000001101011 000011010010 " +
  "000011010011 000011010100 000011010101 000011010110 000011010111 000001101100 000001101101 000011011010 000011011011 " +
  "000001010100 000001010101 000001010110 000001010111 000001100100 000001100101 000001010010 000001010011 000000100100 " +
  "000000110111 000000111000 000000100111 000000101000 000001011000 000001011001 000000101011 000000101100 000001011010 " +
  "000001100110 000001100111").split(" ");
/** Make-up codes for runs 64, 128, … 1728. */
const WHITE_MAKEUP = ("11011 10010 010111 0110111 00110110 00110111 01100100 01100101 01101000 01100111 011001100 011001101 011010010 011010011 " +
  "011010100 011010101 011010110 011010111 011011000 011011001 011011010 011011011 010011000 010011001 010011010 011000 010011011").split(" ");
const BLACK_MAKEUP = ("0000001111 000011001000 000011001001 000001011011 000000110011 000000110100 000000110101 0000001101100 0000001101101 " +
  "0000001001010 0000001001011 0000001001100 0000001001101 0000001110010 0000001110011 0000001110100 0000001110101 0000001110110 " +
  "0000001110111 0000001010010 0000001010011 0000001010100 0000001010101 0000001011010 0000001011011 0000001100100 0000001100101").split(" ");
/** Extended make-up codes (both colours) for runs 1792, 1856, … 2560. */
const EXT_MAKEUP = "00000001000 00000001100 00000001101 000000010010 000000010011 000000010100 000000010101 000000010110 000000010111 000000011100 000000011101 000000011110 000000011111".split(" ");

/** Code → run length, keyed by (length << 16 | code). */
function table(term: readonly string[], makeup: readonly string[]): Map<number, number> {
  // Codes are keyed by (bit length, value) so a bit-by-bit reader can look each prefix up
  const m = new Map<number, number>();
  const add = (bits: string, run: number): void => { m.set((bits.length << 16) | parseInt(bits, 2), run); };
  term.forEach((b, i) => add(b, i));
  // Make-up codes stand for multiples of 64, the extended ones for 1792 and up
  makeup.forEach((b, i) => add(b, 64 * (i + 1)));
  EXT_MAKEUP.forEach((b, i) => add(b, 1792 + 64 * i));
  return m;
}

const WHITE = table(WHITE_TERM, WHITE_MAKEUP);
const BLACK = table(BLACK_TERM, BLACK_MAKEUP);

/** All run-length code words of both colours (exported so tests can check the tables are prefix-free). */
export const RUN_CODES: { readonly white: readonly string[]; readonly black: readonly string[] } = {
  white: [...WHITE_TERM, ...WHITE_MAKEUP, ...EXT_MAKEUP], black: [...BLACK_TERM, ...BLACK_MAKEUP, ...EXT_MAKEUP],
};

/** Bit reader, most significant bit first. */
class Bits {
  pos = 0;
  constructor(readonly d: Uint8Array) {}
  get end(): boolean { return this.pos >= this.d.length * 8; }
  /** Next bit, or -1 past the end. */
  bit(): number {
    // Reading past the end gives -1 so decoders stop instead of looping
    if (this.end) return -1;
    // Most significant bit first within each byte
    const b = (this.d[this.pos >> 3]! >> (7 - (this.pos & 7))) & 1;
    this.pos++;
    return b;
  }
  /** Peeks `n` bits (missing bits read as 0) without consuming them. */
  peek(n: number): number {
    let v = 0;
    for (let i = 0; i < n; i++) {
      // Bits beyond the data read as 0 so a truncated stream cannot throw
      const p = this.pos + i;
      v = (v << 1) | (p < this.d.length * 8 ? (this.d[p >> 3]! >> (7 - (p & 7))) & 1 : 0);
    }
    return v;
  }
  align(): void { this.pos = (this.pos + 7) & ~7; }
}

/** Reads a full run (make-up codes then a terminating code) of the given colour; -1 on an invalid code. */
function readRun(b: Bits, black: boolean): number {
  // Black and white runs use different code tables
  const t = black ? BLACK : WHITE;
  let total = 0;
  // Make-up codes may repeat before the terminating code (< 64) ends the run
  for (let guard = 0; guard < 64; guard++) {
    let code = 0, found = -1;
    // Try code lengths 2..13 bit by bit
    for (let len = 1; len <= 13; len++) {
      const bit = b.bit();
      if (bit < 0) return -1;
      code = (code << 1) | bit;
      const r = t.get((len << 16) | code);
      if (r !== undefined) { found = r; break; }
    }
    // No code of any length matched: the data is damaged
    if (found < 0) return -1;
    total += found;
    if (found < 64) return total;
  }
  return -1;
}

/** Decodes into packed 1-bit rows (1 = white unless `blackIs1`), or undefined when nothing could be decoded. */
export function decodeCcitt(data: Uint8Array, p: CcittParams, expectedRows: number): Uint8Array | undefined {
  const columns = p.columns;
  if (!Number.isInteger(columns) || columns < 1 || columns > MAX_COLUMNS) return undefined;
  const rowsWanted = p.rows > 0 ? p.rows : expectedRows;
  if (!(rowsWanted > 0) || rowsWanted > 1 << 20 || rowsWanted * columns > 1 << 28) return undefined;
  const rowBytes = (columns + 7) >> 3;
  const out = new Uint8Array(rowBytes * rowsWanted);
  // Background: white (bit 1 unless BlackIs1)
  if (!p.blackIs1) out.fill(0xff);
  const b = new Bits(data);
  let ref: number[] = [columns, columns];
  let rows = 0;
  // One iteration per row; a bad code ends the picture (remaining rows stay white)
  for (; rows < rowsWanted; rows++) {
    // End-of-line codes (and fill bits before them) precede rows in Group 3; Group 4 has none
    if (p.byteAlign) b.align();
    let oneD = p.k === 0;
    if (p.k >= 0) {
      // Skip fill zeros then an EOL (000000000001); with K > 0 a tag bit then says 1-D (1) or 2-D (0)
      let sawEol = false;
      for (let guard = 0; guard < 4096 && b.peek(12) === 0 && !b.end; guard++) b.pos++;
      if (b.peek(12) === 1) { b.pos += 12; sawEol = true; }
      // Mixed mode: a tag bit says whether this row is coded one-dimensionally (1) or against the previous row (0)
      if (p.k > 0) oneD = b.bit() === 1;
      // A run of EOLs (RTC) ends the data
      if (sawEol && b.peek(12) === 1) break;
    } else if (b.peek(12) === 1 && b.peek(24) === 0x001001) break;
    if (b.end) break;
    const changes: number[] = [];
    const ok = oneD ? decode1D(b, columns, changes) : decode2D(b, columns, ref, changes);
    if (!ok && changes.length === 0) break;
    // Paint the row: runs alternate white/black starting with white
    paintRow(out, rows * rowBytes, columns, changes, p.blackIs1);
    ref = changes.length === 0 || changes[changes.length - 1]! < columns ? [...changes, columns, columns] : [...changes, columns];
    if (!ok) { rows++; break; }
  }
  return rows > 0 ? out : undefined;
}

/** Sets the black runs of a row given its changing elements (white→black at even indexes). */
function paintRow(out: Uint8Array, base: number, columns: number, changes: readonly number[], blackIs1: boolean): void {
  for (let i = 0; i < changes.length; i += 2) {
    // Changing elements come in pairs: where black starts and where it ends
    const from = Math.min(columns, changes[i]!), to = Math.min(columns, changes[i + 1] ?? columns);
    // Black pixels are 0 bits normally, 1 bits with BlackIs1
    for (let x = from; x < to; x++) {
      const byte = base + (x >> 3), bit = 0x80 >> (x & 7);
      if (blackIs1) out[byte] = out[byte]! | bit; else out[byte] = out[byte]! & ~bit;
    }
  }
}

/** One-dimensional row: alternating white and black runs until the row is full. */
function decode1D(b: Bits, columns: number, changes: number[]): boolean {
  let x = 0;
  let black = false;
  // Runs add up to the row width; a run past it is clipped
  while (x < columns) {
    const run = readRun(b, black);
    if (run < 0) return false;
    x = Math.min(columns, x + run);
    // A colour change is recorded at the end of each run except the last (the picture edge)
    if (x < columns || black === false) changes.push(x);
    black = !black;
    if (changes.length > columns + 2) return false;
  }
  // Drop a trailing change at the edge so painting sees closed pairs
  while (changes.length > 0 && changes[changes.length - 1]! >= columns) changes.pop();
  return true;
}

/** Two-dimensional row coded against the reference row's changing elements. */
function decode2D(b: Bits, columns: number, ref: readonly number[], changes: number[]): boolean {
  let a0 = -1;
  let black = false;
  let bi = 0;
  // Reads mode codes until the row is complete
  for (let guard = 0; a0 < columns && guard < columns * 4 + 16; guard++) {
    // b1: first reference change right of a0 whose colour is opposite to the current one (even index = white→black)
    while (bi > 0 && (ref[bi - 1] ?? columns) > a0) bi--;
    while (bi < ref.length && ((ref[bi] ?? columns) <= a0 || (bi & 1) !== (black ? 1 : 0))) bi++;
    const b1 = ref[bi] ?? columns, b2 = ref[bi + 1] ?? columns;
    const push = (x: number): void => { changes.push(Math.max(0, Math.min(columns, x))); };
    if (b.bit() === 1) { push(b1); a0 = b1; black = !black; continue; }   // V0
    const c2 = b.bit();
    if (c2 < 0) return false;
    const c3 = b.bit();
    // 01x: VR1 (011) / VL1 (010)
    if (c2 === 1) { const d = c3 === 1 ? 1 : -1; push(b1 + d); a0 = b1 + d; black = !black; continue; }
    if (c3 === 1) {
      // 001: horizontal mode: two runs, current colour then the opposite
      const r1 = readRun(b, black), r2 = readRun(b, !black);
      if (r1 < 0 || r2 < 0) return false;
      const start = a0 < 0 ? 0 : a0;
      push(start + r1); push(start + r1 + r2);
      a0 = start + r1 + r2;
      continue;
    }
    // 000…: pass (0001), VR2/VL2 (000011/000010), VR3/VL3 (0000011/0000010)
    const c4 = b.bit();
    if (c4 === 1) { a0 = b2; continue; }
    const c5 = b.bit(), c6 = b.bit();
    if (c5 === 1) { const d = c6 === 1 ? 2 : -2; push(b1 + d); a0 = b1 + d; black = !black; continue; }
    const c7 = b.bit();
    if (c6 === 1 && c7 >= 0) { const d = c7 === 1 ? 3 : -3; push(b1 + d); a0 = b1 + d; black = !black; continue; }
    return false;
  }
  // Normalise: drop edge changes so painting sees closed pairs
  while (changes.length > 0 && changes[changes.length - 1]! >= columns) changes.pop();
  return true;
}
