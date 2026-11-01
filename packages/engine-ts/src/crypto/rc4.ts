// Legacy Office encryption of Word 97-2003 and Excel 97-2003 files: RC4 (MD5 key derivation), RC4 CryptoAPI
// (SHA-1 key derivation, 40-128-bit keys) and Word's XOR obfuscation. The password is checked against the stored
// verifier before anything is decrypted, so a wrong password is reported and never yields a garbled document.
// Engine: $WORDCRAFT docbin::crypt (Cipher::open, open_rc4, open_crypto_api, block_key, decrypt, md5, Rc4,
// xor_key, xor_verifier, xor_array). Specifications: [MS-OFFCRYPTO] 2.3.5-2.3.7, [MS-DOC] 2.2.6, [MS-XLS] 2.2.10.

import { CorruptDocumentError, UnsupportedFormatError, WrongPasswordError } from "@viewdocs/core";
import { concat, sha1 } from "./hash.js";

/** Longest password the RC4 schemes consider (UTF-16 code units). */
const MAX_PASSWORD_CHARS = 255;
/** XOR obfuscation uses at most this many single-byte password characters. */
const MAX_XOR_PASSWORD = 15;

/** MD5 (RFC 1321), required by the RC4 scheme's key derivation (part of the file format). */
export function md5(data: Uint8Array): Uint8Array {
  // Per-round shift amounts and the sine-derived constants of the RFC
  const S = [7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21];
  const K = Array.from({ length: 64 }, (_, i) => Math.floor(Math.abs(Math.sin(i + 1)) * 4294967296) >>> 0);
  let a0 = 0x67452301, b0 = 0xefcdab89, c0 = 0x98badcfe, d0 = 0x10325476;
  // Padding: 0x80, zeros to 56 mod 64, then the bit length little-endian
  const n = data.length, total = Math.ceil((n + 9) / 64) * 64;
  const m = new Uint8Array(total);
  m.set(data); m[n] = 0x80;
  const bits = n * 8;
  for (let i = 0; i < 8; i++) m[total - 8 + i] = Math.floor(bits / 2 ** (8 * i)) & 0xff;
  const w = new Uint32Array(16);
  for (let o = 0; o < total; o += 64) {
    // Sixteen little-endian words per block, then 64 rounds in four groups
    for (let i = 0; i < 16; i++) w[i] = (m[o + i * 4]! | (m[o + i * 4 + 1]! << 8) | (m[o + i * 4 + 2]! << 16) | (m[o + i * 4 + 3]! << 24)) >>> 0;
    let a = a0, b = b0, c = c0, d = d0;
    for (let i = 0; i < 64; i++) {
      let f: number, g: number;
      if (i < 16) { f = (b & c) | (~b & d); g = i; }
      else if (i < 32) { f = (d & b) | (~d & c); g = (5 * i + 1) % 16; }
      else if (i < 48) { f = b ^ c ^ d; g = (3 * i + 5) % 16; }
      else { f = c ^ (b | ~d); g = (7 * i) % 16; }
      const s = S[(i >> 4) * 4 + (i % 4)]!;
      const x = (f + a + K[i]! + w[g]!) >>> 0;
      a = d; d = c; c = b;
      b = (b + ((x << s) | (x >>> (32 - s)))) >>> 0;
    }
    a0 = (a0 + a) >>> 0; b0 = (b0 + b) >>> 0; c0 = (c0 + c) >>> 0; d0 = (d0 + d) >>> 0;
  }
  // Digest: the four state words little-endian
  const out = new Uint8Array(16);
  [a0, b0, c0, d0].forEach((v, i) => { for (let k = 0; k < 4; k++) out[i * 4 + k] = (v >>> (8 * k)) & 0xff; });
  return out;
}

/** The RC4 stream cipher. */
export class Rc4 {
  private readonly s = new Uint8Array(256);
  private i = 0;
  private j = 0;
  constructor(key: Uint8Array) {
    // Key scheduling: identity permutation shuffled by the (repeated) key
    for (let n = 0; n < 256; n++) this.s[n] = n;
    // j accumulates the permutation and the key byte; each position swaps with j
    const kl = Math.max(1, key.length);
    let j = 0;
    for (let n = 0; n < 256; n++) {
      j = (j + this.s[n]! + (key[n % kl] ?? 0)) & 0xff;
      const t = this.s[n]!; this.s[n] = this.s[j]!; this.s[j] = t;
    }
  }
  /** Next keystream byte. */
  next(): number {
    // Standard RC4 output step: advance i, mix j, swap, emit S[S[i] + S[j]]
    this.i = (this.i + 1) & 0xff;
    this.j = (this.j + this.s[this.i]!) & 0xff;
    const t = this.s[this.i]!; this.s[this.i] = this.s[this.j]!; this.s[this.j] = t;
    return this.s[(this.s[this.i]! + this.s[this.j]!) & 0xff]!;
  }
  /** XORs the keystream into data in place. */
  apply(data: Uint8Array): Uint8Array {
    for (let k = 0; k < data.length; k++) data[k] = data[k]! ^ this.next();
    return data;
  }
}

/** A verified legacy cipher: the RC4 key of each block, or Word's XOR array. */
export type LegacyCipher =
  | { readonly kind: "rc4"; readonly blockKey: (block: number) => Uint8Array; readonly headerEnd: number }
  | { readonly kind: "xor"; readonly array: Uint8Array };

/** Little-endian readers that return undefined past the end (headers are untrusted). */
const u16 = (d: Uint8Array, at: number): number | undefined => (at + 2 <= d.length ? d[at]! | (d[at + 1]! << 8) : undefined);
const u32 = (d: Uint8Array, at: number): number | undefined => (at + 4 <= d.length ? (d[at]! | (d[at + 1]! << 8) | (d[at + 2]! << 16) | (d[at + 3]! << 24)) >>> 0 : undefined);

/** UTF-16LE bytes of a password, cut to the schemes' limit. */
function utf16le(password: string): Uint8Array {
  // Code units low byte first; longer passwords are cut like Office cuts them
  const n = Math.min(password.length, MAX_PASSWORD_CHARS);
  const out = new Uint8Array(n * 2);
  for (let i = 0; i < n; i++) { const c = password.charCodeAt(i); out[i * 2] = c & 0xff; out[i * 2 + 1] = c >> 8; }
  return out;
}

/** Little-endian 32-bit block number. */
const le32 = (n: number): Uint8Array => Uint8Array.of(n & 0xff, (n >>> 8) & 0xff, (n >>> 16) & 0xff, (n >>> 24) & 0xff);

/** Constant-time comparison of two byte arrays. */
function same(a: Uint8Array, b: Uint8Array): boolean {
  // Different lengths never match; otherwise OR every byte difference together
  if (a.length !== b.length) return false;
  let d = 0;
  for (let i = 0; i < a.length; i++) d |= a[i]! ^ b[i]!;
  return d === 0;
}

/**
 * Reads an RC4 or RC4 CryptoAPI encryption header that starts (with its version) at `at` in `buf`, and checks
 * `password` against its verifier. Word stores it at the start of the Table stream, Excel inside FILEPASS.
 */
export function openRc4(buf: Uint8Array, at: number, password: string): Extract<LegacyCipher, { kind: "rc4" }> {
  const short = (): never => { throw new CorruptDocumentError("encryption header"); };
  const major = u16(buf, at) ?? short(), minor = u16(buf, at + 2) ?? short();
  // RC4 (1.1): salt, encrypted verifier and its encrypted MD5 hash; the key base is MD5 of 16 × (5 hash bytes + salt)
  if (major === 1 && minor === 1) {
    if (at + 52 > buf.length) short();
    const salt = buf.subarray(at + 4, at + 20), encVerifier = buf.subarray(at + 20, at + 36), encHash = buf.subarray(at + 36, at + 52);
    const h0 = md5(utf16le(password)).subarray(0, 5);
    const parts: Uint8Array[] = [];
    for (let k = 0; k < 16; k++) parts.push(h0, salt);
    const base = md5(concat(...parts)).subarray(0, 5);
    const blockKey = (block: number): Uint8Array => md5(concat(base, le32(block)));
    // Verifier and hash are decrypted with one keystream (block 0)
    const rc4 = new Rc4(blockKey(0));
    const verifier = rc4.apply(Uint8Array.from(encVerifier)), hash = rc4.apply(Uint8Array.from(encHash));
    if (!same(md5(verifier), hash)) throw new WrongPasswordError();
    return { kind: "rc4", blockKey, headerEnd: at + 52 };
  }
  // RC4 CryptoAPI (2/3/4 . 2): flags, header size, header (algorithm, hash, key size), then the verifier
  if (major >= 2 && major <= 4 && minor === 2) {
    const flags = u32(buf, at + 4) ?? short();
    if (flags & 0x10) throw new UnsupportedFormatError("encryption-external");
    if (flags & 0x20) throw new UnsupportedFormatError("encryption-aes-legacy");
    const hsize = u32(buf, at + 8) ?? short();
    if (hsize < 32 || at + 12 + hsize > buf.length) throw new CorruptDocumentError("encryption header size");
    const algId = u32(buf, at + 20) ?? 0, algHash = u32(buf, at + 24) ?? 0;
    if (algId !== 0 && algId !== 0x6801) throw new UnsupportedFormatError("encryption-algorithm");
    if (algHash !== 0 && algHash !== 0x8004) throw new UnsupportedFormatError("encryption-hash");
    // Key size in bits (0 means 40); 40..128 in whole bytes
    let bits = u32(buf, at + 28) ?? 40;
    if (bits === 0) bits = 40;
    if (bits < 40 || bits > 128 || bits % 8) throw new UnsupportedFormatError("encryption-key-size");
    const keyLen = bits / 8;
    // EncryptionVerifier: saltSize (16), salt, encrypted verifier, verifierHashSize (20), encrypted SHA-1 hash
    const v = at + 12 + hsize;
    if (u32(buf, v) !== 16) throw new CorruptDocumentError("encryption salt size");
    if (u32(buf, v + 36) !== 20) throw new UnsupportedFormatError("encryption-verifier-hash");
    if (v + 60 > buf.length) short();
    const salt = buf.subarray(v + 4, v + 20), encVerifier = buf.subarray(v + 20, v + 36), encHash = buf.subarray(v + 40, v + 60);
    const base = sha1(concat(salt, utf16le(password)));
    const blockKey = (block: number): Uint8Array => {
      // SHA-1 of base + block, cut to the key size; a 40-bit key is zero-padded to 128 bits
      const k = sha1(concat(base, le32(block))).subarray(0, keyLen);
      if (keyLen !== 5) return Uint8Array.from(k);
      const padded = new Uint8Array(16); padded.set(k); return padded;
    };
    const rc4 = new Rc4(blockKey(0));
    const verifier = rc4.apply(Uint8Array.from(encVerifier)), hash = rc4.apply(Uint8Array.from(encHash));
    if (!same(sha1(verifier), hash)) throw new WrongPasswordError();
    return { kind: "rc4", blockKey, headerEnd: v + 60 };
  }
  throw new UnsupportedFormatError("encryption-version");
}

/**
 * Decrypts the encrypted byte ranges of a stream in place. The RC4 keystream restarts every `blockSize` bytes with
 * that block's key and runs over the whole stream (untransformed bytes consume keystream too); XOR obfuscation
 * leaves zero bytes and bytes equal to the array element as they were.
 */
export function decryptRanges(data: Uint8Array, c: LegacyCipher, blockSize: number, ranges: readonly (readonly [number, number])[]): void {
  if (c.kind === "xor") {
    // XOR obfuscation is positional: array element by stream offset modulo 16
    for (const [s, e] of ranges) for (let i = Math.max(0, s); i < Math.min(e, data.length); i++) {
      const a = c.array[i % 16]!, b = data[i]!;
      if (b !== 0 && b !== a) data[i] = b ^ a;
    }
    return;
  }
  // RC4: walk the ranges in order, regenerating the keystream of each block they touch
  const sorted = [...ranges].filter(([s, e]) => e > s).sort((x, y) => x[0] - y[0]);
  let block = -1, ks: Uint8Array = new Uint8Array(0);
  for (const [s, e] of sorted) {
    for (let i = Math.max(0, s); i < Math.min(e, data.length); i++) {
      const b = Math.floor(i / blockSize);
      if (b !== block) {
        // A new block: its keystream from that block's key
        block = b;
        ks = new Rc4(c.blockKey(b)).apply(new Uint8Array(blockSize));
      }
      data[i] = data[i]! ^ ks[i - b * blockSize]!;
    }
  }
}

// ---- Word XOR obfuscation ([MS-OFFCRYPTO] 2.3.7.1-2.3.7.4) ----------------------------------------------------

const PAD_ARRAY = [0xbb, 0xff, 0xff, 0xba, 0xff, 0xff, 0xb9, 0x80, 0x00, 0xbe, 0x0f, 0x00, 0xbf, 0x0f, 0x00];
const INITIAL_CODE = [0xe1f0, 0x1d0f, 0xcc9c, 0x84c0, 0x110c, 0x0e10, 0xf1ce, 0x313e, 0x1872, 0xe139, 0xd40f, 0x84f9, 0x280c, 0xa96a, 0x4ec3];
const XOR_MATRIX = [
  0xaefc, 0x4dd9, 0x9bb2, 0x2745, 0x4e8a, 0x9d14, 0x2a09, 0x7b61, 0xf6c2, 0xfda5, 0xeb6b, 0xc6f7, 0x9dcf, 0x2bbf, 0x4563, 0x8ac6, 0x05ad, 0x0b5a,
  0x16b4, 0x2d68, 0x5ad0, 0x0375, 0x06ea, 0x0dd4, 0x1ba8, 0x3750, 0x6ea0, 0xdd40, 0xd849, 0xa0b3, 0x5147, 0xa28e, 0x553d, 0xaa7a, 0x44d5, 0x6f45,
  0xde8a, 0xad35, 0x4a4b, 0x9496, 0x390d, 0x721a, 0xeb23, 0xc667, 0x9cef, 0x29ff, 0x53fe, 0xa7fc, 0x5fd9, 0x47d3, 0x8fa6, 0x0f6d, 0x1eda, 0x3db4,
  0x7b68, 0xf6d0, 0xb861, 0x60e3, 0xc1c6, 0x93ad, 0x377b, 0x6ef6, 0xddec, 0x45a0, 0x8b40, 0x06a1, 0x0d42, 0x1a84, 0x3508, 0x6a10, 0xaa51, 0x4483,
  0x8906, 0x022d, 0x045a, 0x08b4, 0x1168, 0x76b4, 0xed68, 0xcaf1, 0x85c3, 0x1ba7, 0x374e, 0x6e9c, 0x3730, 0x6e60, 0xdcc0, 0xa9a1, 0x4363, 0x86c6,
  0x1dad, 0x3331, 0x6662, 0xccc4, 0x89a9, 0x0373, 0x06e6, 0x0dcc, 0x1021, 0x2042, 0x4084, 0x8108, 0x1231, 0x2462, 0x48c4,
];

/** CreateXorKey_Method1 for a 1-15 byte password. */
function xorKey(pw: Uint8Array): number {
  // Start from the length's initial code, then fold in each bit of each character from the matrix
  let key = INITIAL_CODE[pw.length - 1] ?? 0;
  let current = 0x68;
  for (let k = pw.length - 1; k >= 0; k--) {
    let ch = pw[k]!;
    for (let b = 0; b < 7; b++) {
      // Bit 6 of the shifted character selects the matrix entry
      if (ch & 0x40) key ^= XOR_MATRIX[current] ?? 0;
      ch = (ch << 1) & 0xff;
      current--;
    }
  }
  return key & 0xffff;
}

/** CreatePasswordVerifier_Method1. */
function verifierMethod1(pw: Uint8Array): number {
  // Characters from last to first, then the length, rotated into a 15-bit value
  let v = 0;
  for (const b of [...Array.from(pw).reverse(), pw.length]) {
    const i1 = v & 0x4000 ? 1 : 0, i2 = (v * 2) & 0x7fff;
    v = (i1 | i2) ^ b;
  }
  return (v ^ 0xce4b) & 0xffff;
}

/** CreatePasswordVerifier_Method2: the 32-bit value Word stores in FibBase.lKey. */
export function xorVerifier(pw: Uint8Array): number {
  return ((xorKey(pw) << 16) | verifierMethod1(pw)) >>> 0;
}

/** CreateXorArray_Method2: the 16-byte array XORed over the streams. */
export function xorArray(pw: Uint8Array): Uint8Array {
  const key = xorVerifier(pw) >>> 16, high = key >> 8, low = key & 0xff;
  const arr = new Uint8Array(16);
  // The password, padded from the pad array, each byte XORed with the key half and rotated right by one
  for (let i = 0; i < 16; i++) arr[i] = i < pw.length ? pw[i]! : PAD_ARRAY[i - pw.length] ?? 0;
  for (let i = 0; i < 16; i++) { const v = arr[i]! ^ (i % 2 ? high : low); arr[i] = ((v >> 1) | (v << 7)) & 0xff; }
  return arr;
}

/** The single-byte forms of a password the XOR scheme tries (Latin-1, then "low byte or high byte"). */
function xorCandidates(password: string): Uint8Array[] {
  const out: Uint8Array[] = [];
  const chars = [...password].slice(0, MAX_XOR_PASSWORD);
  // Latin-1 form when every character fits a byte
  if (chars.every((c) => (c.codePointAt(0) ?? 256) < 256)) out.push(Uint8Array.from(chars.map((c) => c.codePointAt(0)!)));
  // Folded form: each code unit's low byte, or its high byte when the low one is zero
  const units = Array.from({ length: Math.min(password.length, MAX_XOR_PASSWORD) }, (_, i) => password.charCodeAt(i));
  const folded = Uint8Array.from(units.map((u) => (u & 0xff) === 0 ? u >> 8 : u & 0xff));
  if (!out.some((o) => same(o, folded))) out.push(folded);
  return out.filter((p) => p.length > 0);
}

/** Checks a password against Word's XOR verifier (FibBase.lKey) and returns the obfuscation array. */
export function openXor(lKey: number, password: string): Extract<LegacyCipher, { kind: "xor" }> {
  for (const pw of xorCandidates(password)) if (xorVerifier(pw) === lKey) return { kind: "xor", array: xorArray(pw) };
  throw new WrongPasswordError();
}
