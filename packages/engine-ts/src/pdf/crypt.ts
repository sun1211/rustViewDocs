// The standard security handler, revisions 2–6 (ISO 32000-2 §7.6): RC4 40–128 bit, AES-128 (AESV2) and AES-256
// (AESV3). Read side only: the viewer decrypts, it never encrypts. The password stays in this call (never stored).
// Engine: $PDFCRAFT crypt::SecurityHandler::open / decrypt_string / decrypt_stream, hayro-syntax crypto/*,
// cos security.rs (what the spec exempts from decryption).

import { CorruptDocumentError, NeedsPasswordError, UnsupportedFormatError, WrongPasswordError } from "@viewdocs/core";
import { aesCbcDecrypt, aesCbcEncrypt } from "../crypto/aes.js";
import { concat, sha256, sha384, sha512 } from "../crypto/hash.js";
import { Rc4, md5 } from "../crypto/rc4.js";
import { PdfString, isDict, nameOf, numberOf, type PdfDict, type PdfObj } from "./objects.js";

/** The 32-byte password padding string (ISO 32000-2 Algorithm 2, step a). */
const PAD = Uint8Array.from([
  0x28, 0xbf, 0x4e, 0x5e, 0x4e, 0x75, 0x8a, 0x41, 0x64, 0x00, 0x4e, 0x56, 0xff, 0xfa, 0x01, 0x08,
  0x2e, 0x2e, 0x00, 0xb6, 0xd0, 0x68, 0x3e, 0x80, 0x2f, 0x0c, 0xa9, 0xfe, 0x64, 0x53, 0x69, 0x7a,
]);

/** How strings or streams are encrypted. */
type Method = "none" | "rc4" | "aesv2" | "aesv3";

/** A handler that has authenticated a password and can decrypt objects. */
export class SecurityHandler {
  private constructor(private readonly fileKey: Uint8Array, private readonly stm: Method, private readonly str: Method, readonly encryptMetadata: boolean) {}

  /**
   * Authenticates `password` (empty when undefined) against the `/Encrypt` dictionary and returns a handler.
   * Throws NeedsPasswordError (no password given and the empty one fails), WrongPasswordError, or
   * UnsupportedFormatError for handlers other than the standard one (public-key security).
   */
  static open(dict: PdfDict, id0: Uint8Array, password: string | undefined): SecurityHandler {
    // 1. Only the standard handler is supported
    const filter = nameOf(dict.get("Filter"));
    if (filter !== "Standard") throw new UnsupportedFormatError("pdf-encryption-" + (filter ?? "unknown"));
    const v = numberOf(dict.get("V")) ?? 0;
    const r = numberOf(dict.get("R")) ?? 0;
    if (v < 1 || v > 5 || r < 2 || r > 6) throw new UnsupportedFormatError(`pdf-encryption-v${v}-r${r}`);
    const o = bytesOf(dict.get("O")), u = bytesOf(dict.get("U"));
    const p = Math.trunc(numberOf(dict.get("P")) ?? 0) | 0;
    const encryptMetadata = dict.get("EncryptMetadata") !== false;
    // 2. Ciphers for streams and strings: from the crypt filters for V4/V5, RC4 for older versions
    const lengthBits = numberOf(dict.get("Length")) ?? 40;
    const { stm, str } = v >= 4 ? cryptFilters(dict) : { stm: "rc4" as Method, str: "rc4" as Method };
    // 3. Authenticate: revisions 5 and 6 use SHA-based hashes; 2–4 use MD5 and RC4
    const given = password ?? "";
    let key: Uint8Array | undefined;
    if (r >= 5) {
      key = authR56(dict, r, o, u, given);
    } else {
      // Key length in bytes: 5 for R2, otherwise /Length (V4 is always 128 bits)
      const n = r === 2 ? 5 : v >= 4 ? 16 : Math.max(5, Math.min(16, Math.floor(lengthBits / 8)));
      key = authR234(r, n, o, u, p, id0, encryptMetadata, given);
    }
    // 4. Failure: with no password the user must be asked; with a password it was wrong
    if (!key) throw password === undefined || password === "" ? new NeedsPasswordError() : new WrongPasswordError();
    return new SecurityHandler(key, stm, str, encryptMetadata);
  }

  /** Decrypts a string of object `num gen`. */
  decryptString(num: number, gen: number, data: Uint8Array): Uint8Array {
    return this.run(this.str, num, gen, data);
  }

  /** Decrypts the raw bytes of a stream of object `num gen`. */
  decryptStream(num: number, gen: number, data: Uint8Array): Uint8Array {
    return this.run(this.stm, num, gen, data);
  }

  /** Applies one cipher with the per-object key. */
  private run(method: Method, num: number, gen: number, data: Uint8Array): Uint8Array {
    if (method === "none") return data;
    // AESV3 uses the file key itself; the others derive a key from the object and generation numbers
    let key = this.fileKey;
    if (method !== "aesv3") {
      const extra = Uint8Array.from([num & 0xff, (num >> 8) & 0xff, (num >> 16) & 0xff, gen & 0xff, (gen >> 8) & 0xff]);
      const salt = method === "aesv2" ? Uint8Array.from([0x73, 0x41, 0x6c, 0x54]) : new Uint8Array(0);
      key = md5(concat(this.fileKey, extra, salt)).subarray(0, Math.min(this.fileKey.length + 5, 16));
    }
    if (method === "rc4") return new Rc4(key).apply(Uint8Array.from(data));
    // AES-CBC: the first 16 bytes are the IV; PKCS#5 padding is removed (a malformed pad keeps the whole plaintext)
    if (data.length < 32) return new Uint8Array(0);
    const plain = aesCbcDecrypt(key, data.subarray(0, 16), data.subarray(16));
    const pad = plain[plain.length - 1] ?? 0;
    return pad >= 1 && pad <= 16 && pad <= plain.length ? plain.subarray(0, plain.length - pad) : plain;
  }
}

/** The stream and string methods named by /StmF, /StrF and /CF (V4 and V5). */
function cryptFilters(dict: PdfDict): { stm: Method; str: Method } {
  const cf = dict.get("CF");
  // A crypt-filter name maps to a method through /CF; Identity (or no name) leaves data as it is
  const methodOf = (name: string | undefined): Method => {
    // "Identity" means not encrypted; anything else is looked up in /CF
    if (name === undefined || name === "Identity") return "none";
    const entry = isDict(cf) ? cf.get(name) : undefined;
    const cfm = isDict(entry) ? nameOf(entry.get("CFM")) : undefined;
    // V2 is RC4; AESV2 is AES-128 and AESV3 is AES-256 (all in CBC mode)
    if (cfm === "V2") return "rc4";
    if (cfm === "AESV2") return "aesv2";
    if (cfm === "AESV3") return "aesv3";
    return "none";
  };
  return { stm: methodOf(nameOf(dict.get("StmF"))), str: methodOf(nameOf(dict.get("StrF"))) };
}

/** Bytes of a string object (empty when it is not one). */
function bytesOf(o: PdfObj): Uint8Array {
  return o instanceof PdfString ? o.bytes : new Uint8Array(0);
}

/** Password bytes for revisions 2–4: Latin-1 where possible (PDFDocEncoding), UTF-8 otherwise; at most 32. */
function legacyPassword(pw: string): Uint8Array {
  const out: number[] = [];
  // Characters above 0xFF cannot be Latin-1: fall back to the UTF-8 form of the whole password
  for (const ch of pw) if ((ch.codePointAt(0) ?? 0) > 0xff) return padPassword(new TextEncoder().encode(pw));
  for (let i = 0; i < pw.length; i++) out.push(pw.charCodeAt(i));
  return padPassword(Uint8Array.from(out));
}

/** Truncates to 32 bytes and pads with the standard padding string. */
function padPassword(pw: Uint8Array): Uint8Array {
  // Passwords are cut to 32 bytes and filled with the standard padding string
  const out = new Uint8Array(32);
  const n = Math.min(32, pw.length);
  out.set(pw.subarray(0, n));
  out.set(PAD.subarray(0, 32 - n), n);
  return out;
}

/** Algorithm 2: the file key from the (padded) user password. */
function fileKeyR234(r: number, n: number, o: Uint8Array, p: number, id0: Uint8Array, encryptMetadata: boolean, paddedUser: Uint8Array): Uint8Array {
  // Hash: padded password, /O, /P as four little-endian bytes, the first file ID, and 0xFFFFFFFF when metadata is clear (R4)
  const pBytes = Uint8Array.from([p & 0xff, (p >> 8) & 0xff, (p >> 16) & 0xff, (p >> 24) & 0xff]);
  const tail = r >= 4 && !encryptMetadata ? Uint8Array.from([0xff, 0xff, 0xff, 0xff]) : new Uint8Array(0);
  let h = md5(concat(paddedUser, o.subarray(0, 32), pBytes, id0, tail));
  // R3 and later strengthen the key with 50 more hashes of its first n bytes
  if (r >= 3) for (let i = 0; i < 50; i++) h = md5(h.subarray(0, n));
  return h.subarray(0, n);
}

/** Checks a user password with Algorithms 4 and 5 (U value comparison). */
function userMatches(r: number, key: Uint8Array, u: Uint8Array, id0: Uint8Array): boolean {
  if (r === 2) {
    // R2: U is the padding string encrypted with the file key
    const enc = new Rc4(key).apply(Uint8Array.from(PAD));
    return same(enc, u.subarray(0, 32), 32);
  }
  // R3/R4: MD5 of padding + ID, then 20 RC4 passes with the key XORed with 0..19; only the first 16 bytes are compared
  let x: Uint8Array = new Rc4(key).apply(Uint8Array.from(md5(concat(PAD, id0))));
  for (let i = 1; i <= 19; i++) x = new Rc4(key.map((b) => b ^ i)).apply(x);
  return same(x, u.subarray(0, 16), 16);
}

/** Compares the first `n` bytes of two arrays. */
function same(a: Uint8Array, b: Uint8Array, n: number): boolean {
  if (a.length < n || b.length < n) return false;
  // Constant-shape comparison of exactly n bytes
  let d = 0;
  for (let i = 0; i < n; i++) d |= a[i]! ^ b[i]!;
  return d === 0;
}

/** Authenticates for revisions 2–4: the password as user password, then as owner password. Returns the file key. */
function authR234(r: number, n: number, o: Uint8Array, u: Uint8Array, p: number, id0: Uint8Array, encryptMetadata: boolean, password: string): Uint8Array | undefined {
  // 1. As the user password
  const user = legacyPassword(password);
  const k1 = fileKeyR234(r, n, o, p, id0, encryptMetadata, user);
  if (userMatches(r, k1, u, id0)) return k1;
  // 2. As the owner password (Algorithm 7): it decrypts /O into the padded user password
  let h = md5(user);
  if (r >= 3) for (let i = 0; i < 50; i++) h = md5(h);
  const ownerKey = h.subarray(0, n);
  let recovered: Uint8Array = Uint8Array.from(o.subarray(0, 32));
  if (r === 2) recovered = new Rc4(ownerKey).apply(recovered);
  else for (let i = 19; i >= 0; i--) recovered = new Rc4(ownerKey.map((b) => b ^ i)).apply(recovered);
  const k2 = fileKeyR234(r, n, o, p, id0, encryptMetadata, recovered);
  return userMatches(r, k2, u, id0) ? k2 : undefined;
}

/** Algorithm 2.B (R6): the hardened hash; R5 uses a single SHA-256. Exported for the test fixtures that write encrypted files. */
export function hashR56(r: number, password: Uint8Array, salt: Uint8Array, udata: Uint8Array): Uint8Array {
  let k = sha256(concat(password, salt, udata));
  if (r === 5) return k;
  // R6: at least 64 rounds of AES-128-CBC over 64 copies of (password, K, udata), the hash chosen by the first 16 bytes mod 3
  for (let i = 0; ; ) {
    const k1 = concat(password, k, udata);
    const rep = new Uint8Array(k1.length * 64);
    for (let j = 0; j < 64; j++) rep.set(k1, j * k1.length);
    const e = aesCbcEncrypt(k.subarray(0, 16), k.subarray(16, 32), rep);
    // 256 ≡ 1 (mod 3), so the 128-bit number mod 3 is the byte sum mod 3
    let sum = 0;
    for (let j = 0; j < 16; j++) sum += e[j]!;
    k = sum % 3 === 0 ? sha256(e) : sum % 3 === 1 ? sha384(e) : sha512(e);
    i++;
    // Stop after round 64 once the last byte of E is no more than (rounds − 32)
    if (i >= 64 && (e[e.length - 1] ?? 0) <= i - 32) break;
    if (i > 2048) throw new CorruptDocumentError("password hash did not converge");
  }
  return k.subarray(0, 32);
}

/** Authenticates for revisions 5 and 6 (Algorithm 2.A): user then owner. Returns the file key. */
function authR56(dict: PdfDict, r: number, o: Uint8Array, u: Uint8Array, password: string): Uint8Array | undefined {
  // The password is UTF-8, at most 127 bytes; /U and /O are 48 bytes: hash, validation salt, key salt
  const pw = new TextEncoder().encode(password).subarray(0, 127);
  if (u.length < 48 || o.length < 48) throw new CorruptDocumentError("encryption entries too short");
  const ue = bytesOf(dict.get("UE")), oe = bytesOf(dict.get("OE"));
  const zeroIv = new Uint8Array(16);
  const u48 = u.subarray(0, 48);
  // 1. User password: hash of (pw + validation salt) equals the first 32 bytes of /U
  if (same(hashR56(r, pw, u.subarray(32, 40), new Uint8Array(0)), u, 32)) {
    return aesCbcDecrypt(hashR56(r, pw, u.subarray(40, 48), new Uint8Array(0)), zeroIv, ue.subarray(0, 32));
  }
  // 2. Owner password: the same with /U appended to the hashed data, against /O and /OE
  if (same(hashR56(r, pw, o.subarray(32, 40), u48), o, 32)) {
    return aesCbcDecrypt(hashR56(r, pw, o.subarray(40, 48), u48), zeroIv, oe.subarray(0, 32));
  }
  return undefined;
}
