// ECMA-376 (MS-OFFCRYPTO) Agile and Standard encryption: decrypts the EncryptedPackage of a password-protected
// .docx/.xlsx/.pptx. Engine: $GRIDCRAFT xlsx::decrypt / check_encryption, $WORDCRAFT docx crypto.

import { CorruptDocumentError, LimitError, NeedsPasswordError, UnsupportedFormatError, WrongPasswordError } from "@viewdocs/core";
import type { CompoundFile } from "../package/cfb.js";
import { attr, kid, kids, parseXml } from "../package/xml.js";
import { aesCbcDecrypt, aesEcbDecrypt } from "./aes.js";
import { concat, hashByName, sha1, type HashFn } from "./hash.js";

/** Largest spin count accepted (Office uses 100 000; a hostile file could ask for billions). */
const MAX_SPIN = 10_000_000;

/** Little-endian bytes of a 32-bit integer. */
function le32(n: number): Uint8Array {
  return new Uint8Array([n & 255, (n >>> 8) & 255, (n >>> 16) & 255, (n >>> 24) & 255]);
}
/** UTF-16LE bytes of a password. */
function utf16(s: string): Uint8Array {
  const out = new Uint8Array(s.length * 2);
  for (let i = 0; i < s.length; i++) { out[i * 2] = s.charCodeAt(i) & 255; out[i * 2 + 1] = s.charCodeAt(i) >> 8; }
  return out;
}
/** Base64 → bytes (no atob dependency). */
function b64(s: string): Uint8Array {
  const T = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  // Whitespace and anything outside the alphabet is ignored
  const clean = s.replace(/[^A-Za-z0-9+/]/g, "");
  const out: number[] = [];
  // Four characters give three bytes; a short final group gives fewer
  for (let i = 0; i + 1 < clean.length; i += 4) {
    const v = [0, 1, 2, 3].map((k) => T.indexOf(clean[i + k] ?? "A"));
    out.push((v[0]! << 2) | (v[1]! >> 4));
    if (i + 2 < clean.length) out.push(((v[1]! & 15) << 4) | (v[2]! >> 2));
    if (i + 3 < clean.length) out.push(((v[2]! & 3) << 6) | v[3]!);
  }
  return Uint8Array.from(out);
}
/** Truncates or pads (with `fill`) to `n` bytes. */
function fit(b: Uint8Array, n: number, fill: number): Uint8Array {
  const out = new Uint8Array(n).fill(fill);
  out.set(b.subarray(0, n));
  return out;
}
/** Constant-length comparison. */
function equal(a: Uint8Array, b: Uint8Array): boolean {
  // Constant-time comparison (no early exit on the first difference)
  if (a.length !== b.length) return false;
  let d = 0;
  for (let i = 0; i < a.length; i++) d |= a[i]! ^ b[i]!;
  return d === 0;
}

/** Iterated password hash: H0 = H(salt + pwd), Hn = H(LE32(n) + Hn−1). */
function iterate(h: HashFn, salt: Uint8Array, password: string, spin: number): Uint8Array {
  // Spin count is bounded so a hostile file cannot stall the open
  if (spin > MAX_SPIN) throw new LimitError("spinCount", spin, MAX_SPIN);
  let x = h(concat(salt, utf16(password)));
  for (let i = 0; i < spin; i++) x = h(concat(le32(i), x));
  return x;
}

/** Decrypts an encrypted OOXML compound file; `password` undefined → NeedsPasswordError. */
export function decryptOoxml(cf: CompoundFile, password: string | undefined, maxBytes: number): Uint8Array {
  // Both streams must exist; no password yet means ask the user
  const info = cf.stream("EncryptionInfo"), pkg = cf.stream("EncryptedPackage");
  if (!info || !pkg) throw new CorruptDocumentError("encryption streams");
  if (password === undefined) throw new NeedsPasswordError();
  const major = info[0]! | (info[1]! << 8), minor = info[2]! | (info[3]! << 8);
  // The decrypted size is the first 8 bytes of the package stream; checked before allocating
  // The package starts with its 64-bit plain size; then dispatch on the EncryptionInfo version
  const size = (pkg[0]! | (pkg[1]! << 8) | (pkg[2]! << 16)) + pkg[3]! * 0x1000000 + (pkg[4]! + pkg[5]! * 256) * 0x100000000;
  if (size > maxBytes || size > pkg.length) throw new LimitError("maxPartBytes", size, maxBytes);
  if (major === 4 && minor === 4) return agile(info, pkg, password, size);
  if ((major === 3 || major === 4) && minor === 2) return standard(info, pkg, password, size);
  throw new UnsupportedFormatError("encryption");
}

/** Agile encryption (XML descriptor, SHA-512 by default, AES-CBC per 4096-byte segment). */
function agile(info: Uint8Array, pkg: Uint8Array, password: string, size: number): Uint8Array {
  const x = parseXml(new TextDecoder("utf-8").decode(info.subarray(8)), { maxDepth: 16, maxNodes: 1000 });
  const kd = kid(x, "keyData"), ek = kids(kid(x, "keyEncryptors"), "keyEncryptor").map((k) => kid(k, "encryptedKey")).find((k) => k !== undefined);
  if (!kd || !ek) throw new CorruptDocumentError("encryption descriptor");
  const hash = hashByName(attr(ek, "hashAlgorithm") ?? "SHA512"), kdHash = hashByName(attr(kd, "hashAlgorithm") ?? "SHA512");
  if (!hash || !kdHash || (attr(ek, "cipherAlgorithm") ?? "AES") !== "AES") throw new UnsupportedFormatError("encryption algorithm");
  const keyBytes = Number(attr(ek, "keyBits") ?? 256) / 8, hashSize = Number(attr(ek, "hashSize") ?? 64), blockSize = Number(attr(kd, "blockSize") ?? 16);
  const salt = b64(attr(ek, "saltValue") ?? "");
  // 1. Iterated hash of the password, then one derived key per purpose (block keys from MS-OFFCRYPTO 2.3.4.13)
  const base = iterate(hash, salt, password, Number(attr(ek, "spinCount") ?? 100000));
  const derive = (block: number[]): Uint8Array => fit(hash(concat(base, Uint8Array.from(block))), keyBytes, 0x36);
  const k1 = derive([0xfe, 0xa7, 0xd2, 0x76, 0x3b, 0x4b, 0x9e, 0x79]);
  const k2 = derive([0xd7, 0xaa, 0x0f, 0x6d, 0x30, 0x61, 0x34, 0x4e]);
  const k3 = derive([0x14, 0x6e, 0x0b, 0xe7, 0xab, 0xac, 0xd0, 0xd6]);
  // 2. Verifier: H(decrypted input) must equal the decrypted verifier hash
  const input = aesCbcDecrypt(k1, salt, b64(attr(ek, "encryptedVerifierHashInput") ?? ""));
  const vhash = aesCbcDecrypt(k2, salt, b64(attr(ek, "encryptedVerifierHashValue") ?? ""));
  if (!equal(hash(input.subarray(0, salt.length)).subarray(0, hashSize), vhash.subarray(0, hashSize))) throw new WrongPasswordError();
  // 3. The real package key, then each 4096-byte segment with IV = H(keyDataSalt + LE32(segment))
  const secret = aesCbcDecrypt(k3, salt, b64(attr(ek, "encryptedKeyValue") ?? "")).subarray(0, keyBytes);
  const kdSalt = b64(attr(kd, "saltValue") ?? "");
  const out = new Uint8Array(size);
  for (let seg = 0, o = 8; o < pkg.length && seg * 4096 < size; seg++, o += 4096) {
    const iv = fit(kdHash(concat(kdSalt, le32(seg))), blockSize, 0x36);
    const plain = aesCbcDecrypt(secret, iv, pkg.subarray(o, Math.min(pkg.length, o + 4096)));
    out.set(plain.subarray(0, Math.min(plain.length, size - seg * 4096)), seg * 4096);
  }
  return out;
}

/** Standard encryption (binary header, SHA-1, AES-ECB). */
function standard(info: Uint8Array, pkg: Uint8Array, password: string, size: number): Uint8Array {
  const u32 = (o: number): number => ((info[o] ?? 0) | ((info[o + 1] ?? 0) << 8) | ((info[o + 2] ?? 0) << 16) | ((info[o + 3] ?? 0) << 24)) >>> 0;
  // Header follows flags (4) and header size (4); key size in bits at header offset 16
  const headerSize = u32(8), h = 12;
  const keyBits = u32(h + 16) || 128;
  const v = h + headerSize;
  const salt = info.subarray(v + 4, v + 20), encVerifier = info.subarray(v + 20, v + 36), encHash = info.subarray(v + 40, v + 72);
  // 1. Key derivation (MS-OFFCRYPTO 2.3.4.7): 50 000 SHA-1 iterations, then the X1/X2 construction
  const hfinal = sha1(concat(iterate(sha1, salt, password, 50000), le32(0)));
  const x1 = sha1(Uint8Array.from({ length: 64 }, (_, i) => 0x36 ^ (hfinal[i] ?? 0)));
  const x2 = sha1(Uint8Array.from({ length: 64 }, (_, i) => 0x5c ^ (hfinal[i] ?? 0)));
  const key = concat(x1, x2).subarray(0, keyBits / 8);
  // 2. Verifier: SHA-1 of the decrypted verifier equals the decrypted verifier hash
  const verifier = aesEcbDecrypt(key, encVerifier), vhash = aesEcbDecrypt(key, encHash);
  if (!equal(sha1(verifier), vhash.subarray(0, 20))) throw new WrongPasswordError();
  // 3. The whole package in ECB mode
  return aesEcbDecrypt(key, pkg.subarray(8, 8 + Math.ceil(size / 16) * 16)).subarray(0, size);
}
