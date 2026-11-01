// Test-only writers for binary containers: CFB (OLE2), Word 97 .doc, BIFF8 .xls, BIFF12 .xlsb, Agile encryption.
import { createCipheriv, createHash, randomBytes } from "node:crypto";
import { zip } from "./ooxml.js";

/** Concatenates byte arrays. */
const cat = (...p: Uint8Array[]): Uint8Array => { const o = new Uint8Array(p.reduce((a, x) => a + x.length, 0)); let i = 0; for (const x of p) { o.set(x, i); i += x.length; } return o; };
const le16 = (n: number): Uint8Array => Uint8Array.of(n & 255, (n >> 8) & 255);
const le32 = (n: number): Uint8Array => Uint8Array.of(n & 255, (n >>> 8) & 255, (n >>> 16) & 255, (n >>> 24) & 255);

/** Minimal compound file: one FAT sector, one directory sector, regular sectors only (mini cutoff 0). */
export function cfb(streams: Record<string, Uint8Array>): Uint8Array {
  // Sector 0 is the FAT, sector 1 the directory, streams follow in 512-byte sectors
  const S = 512, names = Object.keys(streams);
  // Sector plan: 0 = FAT, 1 = directory, then each stream's sectors
  const starts: number[] = [];
  let next = 2;
  for (const n of names) { starts.push(next); next += Math.max(1, Math.ceil(streams[n]!.length / S)); }
  const fat = new Uint32Array(128).fill(0xffffffff);
  fat[0] = 0xfffffffd; fat[1] = 0xfffffffe;
  names.forEach((n, i) => { const cnt = Math.max(1, Math.ceil(streams[n]!.length / S)); for (let k = 0; k < cnt; k++) fat[starts[i]! + k] = k === cnt - 1 ? 0xfffffffe : starts[i]! + k + 1; });
  // Header: signature, version 3, 512-byte sectors, one FAT sector, no mini stream
  const header = new Uint8Array(512);
  header.set([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
  header.set(le16(0x3e), 24); header.set(le16(3), 26); header.set(le16(0xfffe), 28); header.set(le16(9), 30); header.set(le16(6), 32);
  header.set(le32(1), 44); header.set(le32(1), 48); header.set(le32(0), 56); header.set(le32(0xfffffffe), 60); header.set(le32(0xfffffffe), 68); header.set(le32(0), 72);
  header.set(le32(0), 76);
  for (let i = 1; i < 109; i++) header.set(le32(0xffffffff), 76 + i * 4);
  // Directory: root then one entry per stream (128 bytes each, 4 per sector)
  const dir = new Uint8Array(512);
  const entry = (k: number, name: string, type: number, start: number, size: number): void => {
    // Directory entry: UTF-16 name, type, empty siblings, root child, start sector and size
    const o = k * 128;
    for (let i = 0; i < name.length; i++) dir.set(le16(name.charCodeAt(i)), o + i * 2);
    dir.set(le16((name.length + 1) * 2), o + 64); dir[o + 66] = type;
    dir.set(le32(0xffffffff), o + 68); dir.set(le32(0xffffffff), o + 72); dir.set(le32(k === 0 && names.length ? 1 : 0xffffffff), o + 76);
    dir.set(le32(start), o + 116); dir.set(le32(size), o + 120);
  };
  entry(0, "Root Entry", 5, 0xfffffffe, 0);
  names.forEach((n, i) => entry(i + 1, n, 2, starts[i]!, streams[n]!.length));
  // FAT and padded stream data follow the header
  const fatBytes = new Uint8Array(fat.buffer);
  const data = names.map((n) => { const b = streams[n]!; const pad = new Uint8Array(Math.max(1, Math.ceil(b.length / S)) * S); pad.set(b); return pad; });
  return cat(header, fatBytes, dir, ...data);
}

/** Word 97 .doc with compressed (cp1252) text in one piece; paragraphs separated by \r. */
export function doc(text: string): Uint8Array {
  // FIB: Word magic, version, and the text length (one piece)
  const body = new TextEncoder().encode(text);
  const fib = new Uint8Array(0x400);
  fib.set(le16(0xa5ec), 0); fib.set(le16(0x00c1), 2); fib.set(le16(0x0200), 0x0a);
  fib.set(le32(body.length), 0x4c);
  // Text at file offset 0x400, flagged compressed (fc × 2 with bit 30)
  const pcd = cat(le16(0), le32((0x400 * 2) | 0x40000000), le16(0));
  const plc = cat(le32(0), le32(body.length), pcd);
  const clx = cat(Uint8Array.of(0x02), le32(plc.length), plc);
  fib.set(le32(0), 0x1a2); fib.set(le32(clx.length), 0x1a6);
  return cfb({ WordDocument: cat(fib, body), "1Table": clx });
}

/** BIFF8 record. */
const rec = (type: number, data: Uint8Array): Uint8Array => cat(le16(type), le16(data.length), data);
/** Short Unicode string (compressed). */
const short = (s: string): Uint8Array => cat(Uint8Array.of(s.length, 0), new TextEncoder().encode(s));

/** BIFF8 .xls: one sheet with a shared string, a number, an RK and a boolean; `extra` records go before the sheet's EOF. */
export function xls(extra: Uint8Array = new Uint8Array()): Uint8Array {
  // BIFF8 records: BOF, shared strings, one XF, one font, then the BOUNDSHEET pointing at the sheet
  const bof = (dt: number): Uint8Array => rec(0x809, cat(le16(0x600), le16(dt), new Uint8Array(12)));
  const sst = rec(0xfc, cat(le32(2), le32(2), le16(5), Uint8Array.of(0), new TextEncoder().encode("Hello"), le16(5), Uint8Array.of(0), new TextEncoder().encode("World")));
  const xf = rec(0xe0, new Uint8Array(20));
  const font = rec(0x31, cat(le16(220), le16(0), le16(0x7fff), le16(400), new Uint8Array(6), short("Arial")));
  const globalsNoSheet = (pos: number): Uint8Array => cat(bof(5), font, xf, rec(0x85, cat(le32(pos), Uint8Array.of(0, 0), short("Data"))), sst, rec(0x0a, new Uint8Array()));
  const pos = globalsNoSheet(0).length;
  const f64 = (v: number): Uint8Array => { const b = new Uint8Array(8); new DataView(b.buffer).setFloat64(0, v, true); return b; };
  // Sheet substream: labels, a number, an RK, a boolean, a merge and EOF
  const sheet = cat(bof(0x10),
    rec(0xfd, cat(le16(0), le16(0), le16(0), le32(0))), rec(0xfd, cat(le16(0), le16(1), le16(0), le32(1))),
    rec(0x203, cat(le16(1), le16(0), le16(0), f64(3.25))), rec(0x27e, cat(le16(1), le16(1), le16(0), le32((42 << 2) | 2))),
    rec(0x205, cat(le16(2), le16(0), le16(0), Uint8Array.of(1, 0))), rec(0xe5, cat(le16(1), le16(3), le16(4), le16(0), le16(1))),
    extra, rec(0x0a, new Uint8Array()));
  return cfb({ Workbook: cat(globalsNoSheet(pos), sheet) });
}

/** BIFF12 record with varint type and size. */
function brec(type: number, data: Uint8Array): Uint8Array {
  const t = type < 128 ? Uint8Array.of(type) : Uint8Array.of((type & 0x7f) | 0x80, type >> 7);
  const sz: number[] = []; let n = data.length; do { sz.push((n & 0x7f) | (n > 0x7f ? 0x80 : 0)); n >>= 7; } while (n);
  return cat(t, Uint8Array.from(sz), data);
}
/** XLWideString. */
const wide = (s: string): Uint8Array => cat(le32(s.length), ...[...s].map((c) => le16(c.charCodeAt(0))));

/** The records of a cell comment in a BIFF8 sheet: OBJ (comment, id), TXO with its text in CONTINUE, then NOTE. */
export function xlsNote(row: number, col: number, id: number, text: string, author: string): Uint8Array {
  // OBJ: ftCmo sub-record (ft, cb, object type 0x19 = comment, id, flags), then ftEnd
  const obj = rec(0x5d, cat(le16(0x15), le16(18), le16(0x19), le16(id), le16(0), new Uint8Array(12), le32(0)));
  // TXO: options, rotation, reserved, then the text length; the text follows in CONTINUE (flags byte + chars)
  const txo = rec(0x1b6, cat(le16(0), le16(0), new Uint8Array(6), le16(text.length), le16(16), le32(0)));
  const cont = rec(0x3c, cat(Uint8Array.of(0), new TextEncoder().encode(text)));
  // NOTE: row, column, flags, object id, then the author as an XLUnicodeString
  const note = rec(0x1c, cat(le16(row), le16(col), le16(0), le16(id), le16(author.length), Uint8Array.of(0), new TextEncoder().encode(author), Uint8Array.of(0)));
  return cat(obj, txo, cont, note);
}

/** .xlsb: one sheet with a shared string and a number; with `comments`, a comments part with one comment on B1. */
export function xlsb(comments = false): Uint8Array {
  // BIFF12 records for workbook, shared strings and one sheet
  const f64 = (v: number): Uint8Array => { const b = new Uint8Array(8); new DataView(b.buffer).setFloat64(0, v, true); return b; };
  const wb = brec(0x9c, cat(le32(0), le32(1), wide("rId1"), wide("Binary")));
  const sst = brec(0x13, cat(Uint8Array.of(0), wide("Bin text")));
  const sheet = cat(brec(0x00, cat(le32(0), new Uint8Array(13))), brec(0x07, cat(le32(0), le32(0), le32(0))), brec(0x05, cat(le32(1), le32(0), f64(7.5))));
  const rels = (items: string): string => `<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${items}</Relationships>`;
  // Package with the binary workbook, its relationships, the sheet and strings
  return zip({
    "[Content_Types].xml": "<Types/>",
    "xl/workbook.bin": wb,
    "xl/_rels/workbook.bin.rels": rels('<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.bin"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.bin"/>'),
    "xl/worksheets/sheet1.bin": sheet,
    "xl/sharedStrings.bin": sst,
    ...(comments ? {
      "xl/worksheets/_rels/sheet1.bin.rels": rels('<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments1.bin"/>'),
      // BrtBeginComments, authors, then one comment (author 1, B1) with its text, and the closing records
      "xl/comments1.bin": cat(brec(0x274, new Uint8Array()), brec(0x276, new Uint8Array()), brec(0x278, wide("Ann")), brec(0x278, wide("Bob")), brec(0x277, new Uint8Array()),
        brec(0x279, new Uint8Array()), brec(0x27b, cat(le32(1), le32(0), le32(0), le32(1), le32(1), new Uint8Array(16))),
        brec(0x27d, cat(Uint8Array.of(0), wide("Binary note"))), brec(0x27c, new Uint8Array()), brec(0x27a, new Uint8Array()), brec(0x275, new Uint8Array())),
    } : {}),
  });
}

/** Agile-encrypts an OOXML package (MS-OFFCRYPTO 2.3.4.10) with SHA-512/AES-256, as Office does. */
export function encryptAgile(pkg: Uint8Array, password: string, spin = 1000): Uint8Array {
  // Helpers: SHA-512 over concatenated parts, UTF-16LE, AES-256-CBC without padding
  const H = (...p: Uint8Array[]): Uint8Array => new Uint8Array(createHash("sha512").update(cat(...p)).digest());
  const utf16 = (s: string): Uint8Array => cat(...[...s].map((c) => le16(c.charCodeAt(0))));
  const enc = (key: Uint8Array, iv: Uint8Array, data: Uint8Array): Uint8Array => { const c = createCipheriv("aes-256-cbc", key, iv.subarray(0, 16)).setAutoPadding(false); return new Uint8Array(Buffer.concat([c.update(data), c.final()])); };
  const pad16 = (b: Uint8Array): Uint8Array => { const o = new Uint8Array(Math.ceil(b.length / 16) * 16); o.set(b); return o; };
  const salt = randomBytes(16), kdSalt = randomBytes(16), secret = randomBytes(32), verifier = randomBytes(16);
  // Password hash iterated `spin` times, then one key per block key
  let h = H(salt, utf16(password));
  for (let i = 0; i < spin; i++) h = H(le32(i), h);
  const key = (block: number[]): Uint8Array => H(h, Uint8Array.from(block)).subarray(0, 32);
  const k1 = key([0xfe, 0xa7, 0xd2, 0x76, 0x3b, 0x4b, 0x9e, 0x79]), k2 = key([0xd7, 0xaa, 0x0f, 0x6d, 0x30, 0x61, 0x34, 0x4e]), k3 = key([0x14, 0x6e, 0x0b, 0xe7, 0xab, 0xac, 0xd0, 0xd6]);
  const b64 = (b: Uint8Array): string => Buffer.from(b).toString("base64");
  // Package segments of 4096 bytes, IV = H(kdSalt + segment index)
  // Encrypt the package in 4096-byte segments, each with its own derived IV
  const segs: Uint8Array[] = [];
  for (let s = 0; s * 4096 < pkg.length; s++) segs.push(enc(secret, H(kdSalt, le32(s)), pad16(pkg.subarray(s * 4096, (s + 1) * 4096))));
  const xml = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><encryption xmlns="http://schemas.microsoft.com/office/2006/encryption" xmlns:p="http://schemas.microsoft.com/office/2006/keyEncryptor/password"><keyData saltSize="16" blockSize="16" keyBits="256" hashSize="64" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" saltValue="${b64(kdSalt)}"/><keyEncryptors><keyEncryptor uri="http://schemas.microsoft.com/office/2006/keyEncryptor/password"><p:encryptedKey spinCount="${spin}" saltSize="16" blockSize="16" keyBits="256" hashSize="64" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" saltValue="${b64(salt)}" encryptedVerifierHashInput="${b64(enc(k1, salt, verifier))}" encryptedVerifierHashValue="${b64(enc(k2, salt, pad16(H(verifier))))}" encryptedKeyValue="${b64(enc(k3, salt, secret))}"/></keyEncryptor></keyEncryptors></encryption>`;
  // EncryptionInfo version 4.4 (Agile) followed by the XML descriptor
  const info = cat(le16(4), le16(4), le32(0x40), new TextEncoder().encode(xml));
  const size = cat(le32(pkg.length), le32(0));
  return cfb({ EncryptionInfo: info, EncryptedPackage: cat(size, ...segs) });
}

// ---- Legacy RC4 encryption (written independently of the engine: node:crypto hashes, a local RC4) ----

/** RC4 keystream XORed over data (test-only implementation). */
function rc4(key: Uint8Array, data: Uint8Array): Uint8Array {
  // Key scheduling, then the output loop
  const s = Array.from({ length: 256 }, (_, i) => i);
  let j = 0;
  for (let i = 0; i < 256; i++) { j = (j + s[i]! + key[i % key.length]!) & 255; [s[i], s[j]] = [s[j]!, s[i]!]; }
  // Output loop: advance, swap, XOR one keystream byte per data byte
  const out = Uint8Array.from(data);
  let a = 0, b = 0;
  for (let k = 0; k < out.length; k++) { a = (a + 1) & 255; b = (b + s[a]!) & 255; [s[a], s[b]] = [s[b]!, s[a]!]; out[k] = out[k]! ^ s[(s[a]! + s[b]!) & 255]!; }
  return out;
}
const md5 = (...p: Uint8Array[]): Uint8Array => new Uint8Array(createHash("md5").update(cat(...p)).digest());
const sha1 = (...p: Uint8Array[]): Uint8Array => new Uint8Array(createHash("sha1").update(cat(...p)).digest());
const utf16 = (s: string): Uint8Array => cat(...[...s].map((c) => le16(c.charCodeAt(0))));

/** A legacy encryption header (RC4 1.1 or RC4 CryptoAPI 4.2 with a 40- or 128-bit key) and its per-block keys. */
export function legacyHeader(scheme: "rc4" | "cryptoapi" | "cryptoapi40", password: string): { header: Uint8Array; key: (block: number) => Uint8Array } {
  const salt = randomBytes(16), verifier = randomBytes(16);
  if (scheme === "rc4") {
    // Key base: MD5 of 16 × (first 5 bytes of MD5(password) + salt), cut to 5 bytes; block key: MD5(base + block)
    const h0 = md5(utf16(password)).subarray(0, 5);
    const base = md5(...Array.from({ length: 16 }, () => cat(h0, salt))).subarray(0, 5);
    const key = (b: number): Uint8Array => md5(base, le32(b));
    const enc = rc4(key(0), cat(verifier, md5(verifier)));
    return { header: cat(le16(1), le16(1), salt, enc), key };
  }
  // CryptoAPI: SHA-1 key derivation; the header names RC4 + SHA-1 and the key size
  const bits = scheme === "cryptoapi40" ? 40 : 128;
  const base = sha1(salt, utf16(password));
  const key = (b: number): Uint8Array => { const k = sha1(base, le32(b)).subarray(0, bits / 8); return bits === 40 ? cat(k, new Uint8Array(11)) : k; };
  const encHeader = cat(le32(0x04), le32(0), le32(0x6801), le32(0x8004), le32(bits), le32(1), le32(0), le32(0), le16(0));
  const enc = rc4(key(0), cat(verifier, sha1(verifier)));
  return { header: cat(le16(4), le16(2), le32(0x04), le32(encHeader.length), encHeader, le32(16), salt, enc.subarray(0, 16), le32(20), enc.subarray(16)), key };
}

/** XORs the keystream into the given ranges of a stream, re-keying every `block` bytes by absolute position. */
function encryptRanges(data: Uint8Array, key: (b: number) => Uint8Array, block: number, ranges: [number, number][]): Uint8Array {
  const out = Uint8Array.from(data);
  // Each byte's keystream comes from its block's key at its offset inside the block (slow but obviously right)
  for (const [s, e] of ranges) for (let i = s; i < e; i++) {
    const b = Math.floor(i / block);
    out[i] = out[i]! ^ rc4(key(b), new Uint8Array(block))[i - b * block]!;
  }
  return out;
}

/** A password-protected .doc (RC4 or CryptoAPI): header at the start of 1Table, streams encrypted in 512-byte blocks. */
export function docEncrypted(text: string, password: string, scheme: "rc4" | "cryptoapi" | "cryptoapi40"): Uint8Array {
  const { header, key } = legacyHeader(scheme, password);
  const body = new TextEncoder().encode(text);
  const fib = new Uint8Array(0x400);
  // fWhichTblStm (1Table) and fEncrypted; the CLX follows the encryption header in the table stream
  fib.set(le16(0xa5ec), 0); fib.set(le16(0x00c1), 2); fib.set(le16(0x0300), 0x0a);
  fib.set(le32(body.length), 0x4c);
  // One compressed piece of text at 0x400
  const pcd = cat(le16(0), le32((0x400 * 2) | 0x40000000), le16(0));
  const plc = cat(le32(0), le32(body.length), pcd);
  const clx = cat(Uint8Array.of(0x02), le32(plc.length), plc);
  fib.set(le32(header.length), 0x1a2); fib.set(le32(clx.length), 0x1a6);
  const word = cat(fib, body), table = cat(header, clx);
  // Encrypt WordDocument past the plain FIB start and the table past the encryption header
  return cfb({
    WordDocument: encryptRanges(word, key, 512, [[68, word.length]]),
    "1Table": encryptRanges(table, key, 512, [[header.length, table.length]]),
  });
}

/** A password-protected .doc with Word's XOR obfuscation, given the verifier and array (computed by the caller). */
export function docObfuscated(text: string, lKey: number, array: Uint8Array): Uint8Array {
  const body = new TextEncoder().encode(text);
  const fib = new Uint8Array(0x400);
  // fEncrypted + fObfuscated + 1Table; lKey holds the verifier
  fib.set(le16(0xa5ec), 0); fib.set(le16(0x00c1), 2); fib.set(le16(0x8300), 0x0a); fib.set(le32(lKey), 0x0e);
  fib.set(le32(body.length), 0x4c);
  const pcd = cat(le16(0), le32((0x400 * 2) | 0x40000000), le16(0));
  const plc = cat(le32(0), le32(body.length), pcd);
  const clx = cat(Uint8Array.of(0x02), le32(plc.length), plc);
  fib.set(le32(0), 0x1a2); fib.set(le32(clx.length), 0x1a6);
  // Obfuscation: XOR with the array except zero bytes and bytes equal to the array element
  const xor = (d: Uint8Array, from: number): Uint8Array => d.map((b, i) => (i < from || b === 0 || b === array[i % 16] ? b : b ^ array[i % 16]!));
  return cfb({ WordDocument: xor(cat(fib, body), 68), "1Table": xor(clx, 0) });
}

/** A password-protected .xls: FILEPASS after the globals BOF, record data encrypted in 1024-byte blocks. */
export function xlsEncrypted(password: string, scheme: "rc4" | "cryptoapi"): Uint8Array {
  const { header, key } = legacyHeader(scheme, password);
  const filepass = rec(0x2f, cat(le16(1), header));
  // Same workbook as xls(), with FILEPASS second; BOUNDSHEET's position accounts for it
  const bof = (dt: number): Uint8Array => rec(0x809, cat(le16(0x600), le16(dt), new Uint8Array(12)));
  const sst = rec(0xfc, cat(le32(2), le32(2), le16(5), Uint8Array.of(0), new TextEncoder().encode("Hello"), le16(5), Uint8Array.of(0), new TextEncoder().encode("World")));
  // Shared strings, one XF, one font, then the BOUNDSHEET pointing at the sheet substream
  const xf = rec(0xe0, new Uint8Array(20));
  const font = rec(0x31, cat(le16(220), le16(0), le16(0x7fff), le16(400), new Uint8Array(6), short("Arial")));
  const globals = (pos: number): Uint8Array => cat(bof(5), filepass, font, xf, rec(0x85, cat(le32(pos), Uint8Array.of(0, 0), short("Data"))), sst, rec(0x0a, new Uint8Array()));
  const pos = globals(0).length;
  const sheet = cat(bof(0x10), rec(0xfd, cat(le16(0), le16(0), le16(0), le32(0))), rec(0xfd, cat(le16(0), le16(1), le16(0), le32(1))), rec(0x0a, new Uint8Array()));
  const stream = cat(globals(pos), sheet);
  // Encrypted ranges: data of every record after FILEPASS except BOF; BOUNDSHEET keeps its position plain
  const ranges: [number, number][] = [];
  let p = 0, seenPass = false;
  while (p + 4 <= stream.length) {
    const type = stream[p]! | (stream[p + 1]! << 8), len = stream[p + 2]! | (stream[p + 3]! << 8);
    if (seenPass && type !== 0x809) ranges.push([p + 4 + (type === 0x85 ? 4 : 0), p + 4 + len]);
    if (type === 0x2f) seenPass = true;
    p += 4 + len;
  }
  return cfb({ Workbook: encryptRanges(stream, key, 1024, ranges) });
}

/**
 * A .doc with a style sheet ("Normal", "heading 1" = bold 16 pt), a font table (Times New Roman, Arial) and two
 * paragraphs: "Big heading" in heading 1, then "Body text" whose run uses font 1 (Arial).
 */
export function docStyled(): Uint8Array {
  const text = "Big heading\rBody text\r", body = new TextEncoder().encode(text);
  const utf16z = (s: string): Uint8Array => cat(...[...s].map((c) => le16(c.charCodeAt(0))), le16(0));
  // STD: fixed part (sti, stk|base<<4, cupx, bchUpe, grfstd), name, then the UPXs padded to even lengths
  const upx = (b: Uint8Array): Uint8Array => cat(le16(b.length), b, new Uint8Array(b.length & 1));
  const std = (base: number, name: string, papx: Uint8Array, chpx: Uint8Array): Uint8Array => {
    const s = cat(le16(0), le16(1 | (base << 4)), le16(2), le16(0), le16(0), le16(name.length), utf16z(name), upx(papx), upx(chpx));
    return cat(le16(s.length), s);
  };
  const stsh = cat(le16(4), le16(2), le16(10), std(0xfff, "Normal", le16(0), new Uint8Array(0)), std(0, "heading 1", le16(1), cat(le16(0x0835), Uint8Array.of(1), le16(0x4a43), le16(32))));
  // Font table (extended): two FFNs, each a 39-byte header then the UTF-16 name
  const ffn = (name: string): Uint8Array => { const b = cat(new Uint8Array(39), utf16z(name)); const padded = cat(b, new Uint8Array(b.length & 1)); return cat(le16(padded.length / 2), padded); };
  const fonts = cat(le16(0xffff), le16(2), le16(0), ffn("Times New Roman"), ffn("Arial"));
  // FKP pages: CHPX at page 3 (font 1 on the second paragraph), PAPX at page 4 (istd 1, then istd 0)
  const p1 = 0x400 + 12, end = 0x400 + body.length;
  const chpxPage = new Uint8Array(512);
  chpxPage.set(cat(le32(0x400), le32(p1), le32(end)), 0);
  chpxPage[12] = 0; chpxPage[13] = 0x80; // run 0: no properties; run 1: grpprl at 0x100
  chpxPage.set(cat(Uint8Array.of(4), le16(0x4a4f), le16(1)), 0x100);
  chpxPage[511] = 2;
  const papxPage = new Uint8Array(512);
  papxPage.set(cat(le32(0x400), le32(p1), le32(end)), 0);
  // BX entries (13 bytes): offsets/2 to PapxInFkp (cb byte, then istd + sprms)
  papxPage[12] = 0x90; papxPage[25] = 0xa0;
  papxPage.set(cat(Uint8Array.of(1), le16(1)), 0x120);
  papxPage.set(cat(Uint8Array.of(1), le16(0)), 0x140);
  papxPage[511] = 2;
  // Piece table: one compressed piece at 0x400
  const pcd = cat(le16(0), le32((0x400 * 2) | 0x40000000), le16(0));
  const clx = cat(Uint8Array.of(0x02), le32(12 + pcd.length), le32(0), le32(body.length), pcd);
  const plcChpx = cat(le32(0x400), le32(end), le32(3)), plcPapx = cat(le32(0x400), le32(end), le32(4));
  const table = cat(clx, stsh, fonts, plcChpx, plcPapx);
  const at = (part: Uint8Array): number => { let o = 0; for (const x of [clx, stsh, fonts, plcChpx, plcPapx]) { if (x === part) return o; o += x.length; } return 0; };
  // FIB: pairs for the style sheet (0xA2), CHPX/PAPX bin tables (0xFA/0x102), fonts (0x112) and the CLX (0x1A2)
  const fib = new Uint8Array(0x400);
  fib.set(le16(0xa5ec), 0); fib.set(le16(0x00c1), 2); fib.set(le16(0x0200), 0x0a); fib.set(le32(body.length), 0x4c);
  fib.set(cat(le32(at(stsh)), le32(stsh.length)), 0xa2);
  fib.set(cat(le32(at(plcChpx)), le32(plcChpx.length)), 0xfa);
  fib.set(cat(le32(at(plcPapx)), le32(plcPapx.length)), 0x102);
  fib.set(cat(le32(at(fonts)), le32(fonts.length)), 0x112);
  fib.set(cat(le32(0), le32(clx.length)), 0x1a2);
  const word = cat(fib, body, new Uint8Array(0x600 - 0x400 - body.length), chpxPage, papxPage);
  return cfb({ WordDocument: word, "1Table": table });
}

/**
 * A .doc whose only paragraph holds one inline picture (a 0x01 character with sprmCPicLocation): a PICF in shape mode
 * (72 × 72 pt goal) with an OfficeArt shape (pib = 1) and a BLIP store entry holding `blip` (an OfficeArt BLIP record).
 */
export function docWithPicture(blip: Uint8Array): Uint8Array {
  const body = Uint8Array.of(0x01, 0x0d);
  // OfficeArt records: header (ver/inst, type, length) then body
  const oa = (verInst: number, type: number, b: Uint8Array): Uint8Array => cat(le16(verInst), le16(type), le32(b.length), b);
  const fopt = oa(0x0013, 0xf00b, cat(le16(0x4104), le32(1))); // one property: pib = 1 (blip flag set)
  const sp = oa(0x000f, 0xf004, fopt);
  const fbse = oa(0x0002, 0xf007, cat(Uint8Array.of(6, 6), new Uint8Array(16), le16(0), le32(blip.length), le32(1), le32(0), Uint8Array.of(0, 0, 0, 0), blip));
  const picf = new Uint8Array(0x44);
  const shape = cat(sp, fbse);
  picf.set(cat(le32(0x44 + shape.length), le16(0x44), le16(0x64)), 0);
  picf.set(cat(le16(1440), le16(1440), le16(1000), le16(1000)), 28);
  const data = cat(picf, shape);
  // CHPX page: the picture character carries sprmCFSpec and sprmCPicLocation (fc 0 in the Data stream)
  const chpxPage = new Uint8Array(512);
  chpxPage.set(cat(le32(0x400), le32(0x401), le32(0x402)), 0);
  chpxPage[12] = 0x80;
  chpxPage.set(cat(Uint8Array.of(9), le16(0x0855), Uint8Array.of(1), le16(0x6a03), le32(0)), 0x100);
  chpxPage[511] = 2;
  const pcd = cat(le16(0), le32((0x400 * 2) | 0x40000000), le16(0));
  const clx = cat(Uint8Array.of(0x02), le32(16), le32(0), le32(body.length), pcd);
  const plcChpx = cat(le32(0x400), le32(0x402), le32(3));
  const fib = new Uint8Array(0x400);
  fib.set(le16(0xa5ec), 0); fib.set(le16(0x00c1), 2); fib.set(le16(0x0200), 0x0a); fib.set(le32(body.length), 0x4c);
  fib.set(cat(le32(clx.length), le32(plcChpx.length)), 0xfa);
  fib.set(cat(le32(0), le32(clx.length)), 0x1a2);
  const word = cat(fib, body, new Uint8Array(0x600 - 0x400 - body.length), chpxPage);
  return cfb({ WordDocument: word, "1Table": cat(clx, plcChpx), Data: data });
}
