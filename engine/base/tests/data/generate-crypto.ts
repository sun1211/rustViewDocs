// Records what `$SRC` (and Node's own crypto) answers for the encryption of Office files. Run from the `$SRC` checkout:
//   pnpm exec vite-node <this file> -- <fixtures/corpus> <crypto.jsonl>
// The v1.0 builders use random salts, so a new run writes new cases.
import { createCipheriv, createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const ENGINE = `${process.cwd()}/packages/engine-ts`;
const { decryptOoxml } = await import(`${ENGINE}/src/crypto/ooxml-decrypt.ts`);
const { openRc4, openXor, xorArray, xorVerifier, decryptRanges } = await import(`${ENGINE}/src/crypto/rc4.ts`);
const { parseCfb } = await import(`${ENGINE}/src/package/cfb.ts`);
const { cfb, encryptAgile, legacyHeader } = await import(`${ENGINE}/test/fixtures/binary.ts`);

const [corpus, out] = process.argv.slice(-2) as [string, string];
const lines: string[] = [];
const add = (row: unknown) => lines.push(JSON.stringify(row));
const b64 = (b: Uint8Array) => Buffer.from(b).toString("base64");
const hex = (b: Uint8Array) => Buffer.from(b).toString("hex");
const sha = (b: Uint8Array) => createHash("sha256").update(b).digest("hex").slice(0, 16);
/** The error class, or what `ok` makes of the value. */
const attempt = <T>(f: () => T, ok: (v: T) => unknown) => { try { return ok(f()); } catch (e: any) { return { error: e.constructor.name }; } };

function random(seed: number): () => number {
  let s = (seed * 2654435761) >>> 0 || 1;
  for (let i = 0; i < 4; i++) { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; }
  return () => { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; return s / 4294967296; };
}
const int = (next: () => number, n: number) => Math.floor(next() * n);
const noise = (next: () => number, n: number) => Uint8Array.from({ length: n }, () => int(next, 256));
const cat = (...p: Uint8Array[]) => Uint8Array.from(Buffer.concat(p));
const u16 = (v: number) => Uint8Array.of(v & 255, (v >> 8) & 255);
const u32 = (v: number) => Uint8Array.of(v & 255, (v >>> 8) & 255, (v >>> 16) & 255, (v >>> 24) & 255);
const utf16 = (s: string) => Uint8Array.from(Buffer.from(s, "utf16le"));

// ---- primitives, against Node ----------------------------------------------------------------------------------------

const seeded = random(7);
for (const n of [0, 1, 55, 56, 63, 64, 111, 112, 127, 128, 1000]) {
  const data = noise(seeded, n);
  add({ kind: "hash", data: b64(data), out: ["md5", "sha1", "sha256", "sha384", "sha512"].map((a) => createHash(a).update(data).digest("hex")) });
}
for (const s of ["", "abc", "message digest", "1234567890".repeat(8)]) add({ kind: "hash", data: b64(new TextEncoder().encode(s)), out: ["md5", "sha1", "sha256", "sha384", "sha512"].map((a) => createHash(a).update(s).digest("hex")) });
for (const bits of [128, 192, 256]) {
  const key = noise(seeded, bits / 8), iv = noise(seeded, 16), plain = noise(seeded, 64);
  const enc = (mode: "cbc" | "ecb") => { const c = createCipheriv(`aes-${bits}-${mode}`, key, mode === "cbc" ? iv : Buffer.alloc(0)).setAutoPadding(false); return Uint8Array.from(Buffer.concat([c.update(plain), c.final()])); };
  add({ kind: "aes", key: b64(key), iv: b64(iv), plain: b64(plain), cbc: b64(enc("cbc")), ecb: b64(enc("ecb")) });
}

// ---- OOXML packages --------------------------------------------------------------------------------------------------

const MAX = 1_000_000_000;
function ooxml(name: string, source: { file?: string; bytes?: Uint8Array; base?: string; patch?: [number, Uint8Array][] }, bytes: Uint8Array, password: string | undefined, max = MAX) {
  const result = attempt(() => decryptOoxml(parseCfb(bytes), password, max), (p: Uint8Array) => ({ size: p.length, sha: sha(p) }));
  add({ kind: "ooxml", name, ...(source.file ? { file: source.file } : {}), ...(source.bytes ? { bytes: b64(source.bytes) } : {}), ...(source.base ? { base: source.base, patch: source.patch!.map(([at, b]) => [at, b64(b)]) } : {}), password: password ?? null, max, out: result });
}
for (const row of readFileSync(join(corpus, "MANIFEST.md"), "utf8").split("\n")) {
  const [file, , password] = row.replace(/^\| /, "").split(" | ");
  if (!file || !/\.(docx|xlsx|pptx)$/.test(file) || !password) continue;
  const bytes = new Uint8Array(readFileSync(join(corpus, file)));
  if (bytes[0] !== 0xd0) continue;
  for (const p of [password, `${password}?`, "", undefined]) ooxml(`corpus ${file} ${p}`, { file }, bytes, p);
}

/** Standard encryption (MS-OFFCRYPTO 2.3.4), which v1.0 has no builder for: made with Node's primitives. */
function standard(plain: Uint8Array, password: string, keyBits: number, next: () => number): Uint8Array {
  const H = (...p: Uint8Array[]) => Uint8Array.from(createHash("sha1").update(cat(...p)).digest());
  const salt = noise(next, 16), verifier = noise(next, 16);
  let h = H(salt, utf16(password));
  for (let i = 0; i < 50000; i++) h = H(u32(i), h);
  const last = H(h, u32(0));
  const pad = (v: number) => H(Uint8Array.from({ length: 64 }, (_, i) => v ^ (last[i] ?? 0)));
  const key = cat(pad(0x36), pad(0x5c)).subarray(0, keyBits / 8);
  const ecb = (data: Uint8Array) => { const full = new Uint8Array(Math.ceil(data.length / 16) * 16); full.set(data); const c = createCipheriv(`aes-${keyBits}-ecb`, key, Buffer.alloc(0)).setAutoPadding(false); return Uint8Array.from(Buffer.concat([c.update(full), c.final()])); };
  const csp = utf16("Microsoft Enhanced RSA and AES Cryptographic Provider\0");
  const header = cat(u32(0x24), u32(0), u32(keyBits === 128 ? 0x660e : keyBits === 192 ? 0x660f : 0x6610), u32(0x8004), u32(keyBits), u32(0x18), u32(0), u32(0), csp);
  const info = cat(u16(3), u16(2), u32(0x24), u32(header.length), header, u32(16), salt, ecb(verifier), u32(20), ecb(H(verifier)));
  return cfb({ EncryptionInfo: info, EncryptedPackage: cat(u32(plain.length), u32(0), ecb(plain)) });
}

const made: [string, Uint8Array, string][] = [];
const plain = noise(random(11), 9000);
for (const [name, password] of [["ascii", "s3cret"], ["unicode", "pässwörd 漢 😀"], ["empty", ""], ["long", "x".repeat(300)]] as const) made.push([`agile ${name}`, encryptAgile(name === "ascii" ? plain : plain.subarray(0, 100), password, 500), password]);
for (const bits of [128, 192, 256]) made.push([`standard ${bits}`, standard(plain.subarray(0, 1000 + bits), "Passw0rd", bits, random(bits)), "Passw0rd"]);
for (const [name, bytes, password] of made) {
  add({ kind: "base", name, bytes: b64(bytes) });
  for (const p of [password, `${password}x`, undefined]) ooxml(`${name} ${p}`, { base: name, patch: [] }, bytes, p);
}
// Size limit, and a spin count over the limit
ooxml("agile ascii over the size limit", { base: "agile ascii", patch: [] }, made[0]![1], "s3cret", 8999);

/** The bytes of `base` with replacements, all of the same length. */
const patched = (base: Uint8Array, patch: [number, Uint8Array][]) => { const c = Uint8Array.from(base); for (const [at, b] of patch) c.set(b, at); return c; };
const find = (bytes: Uint8Array, text: string) => Buffer.from(bytes).indexOf(Buffer.from(text, "latin1"));
// Attribute values replaced in place, the XML padded with spaces so that no length changes
const EDITS: [string, string[]][] = [
  ['spinCount="500"', ['spinCount="1e8"', 'spinCount="abc"', 'spinCount="-1" ', 'spinCount=""   ', 'spinCounx="500"', 'spinCount="499"']],
  ['keyBits="256" hashSize="64" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" saltValue', ['keyBits="128"', 'keyBits="200"', 'keyBits="abc"']],
  ['hashAlgorithm="SHA512"', ['hashAlgorithm="SHA384"', 'hashAlgorithm="sha-1" ', 'hashAlgorithm="MD5"   ', 'hashAlgorithx="SHA512"']],
  ['cipherAlgorithm="AES"', ['cipherAlgorithm="RC2"', 'cipherAlgorithx="AES"']],
  ['hashSize="64"', ['hashSize="20"', 'hashSize="99"', 'hashSize="0" ']],
  ['blockSize="16"', ['blockSize="8" ', 'blockSize="64"', 'blockSize="0" ']],
  ['saltValue="', ['saltValux="']],
  ['encryptedKeyValue="', ['encryptedKeyValux="']],
  ['keyData ', ['keyDatx ']],
  ['<p:encryptedKey', ['<p:encryptedKex']],
];
const agile = made[0]![1];
// Most attributes appear twice: on the package key data and on the password key. Each is edited separately
for (const [old, replacements] of EDITS) {
  for (const to of replacements) {
    const name = old.slice(0, old.indexOf('"') + 1) || old;
    const places = [...new Set([find(agile, old), Buffer.from(agile).lastIndexOf(Buffer.from(old, "latin1"))])];
    if (places[0]! < 0) throw new Error(`no ${old}`);
    places.forEach((at, which) => {
      // A long pattern only locates: its first attribute is what changes
      const length = old.length > 40 ? to.length : Math.max(old.length, to.length);
      const patch: [number, Uint8Array][] = [[at, new TextEncoder().encode(to.padEnd(length, " "))]];
      for (const password of ["s3cret", "wrong"]) ooxml(`agile ${name} #${which} to ${to} (${password})`, { base: "agile ascii", patch }, patched(agile, patch), password);
    });
  }
}
// Damaged descriptors, headers and sizes
for (const [base, bytes, password, count] of [["agile ascii", agile, "s3cret", 150], ["standard 128", made[4]![1], "Passw0rd", 40]] as const) {
  for (let n = 0; n < count; n++) {
    const next = random(n + (base === "agile ascii" ? 100 : 5000));
    // The EncryptionInfo stream starts in the third sector after the header; the package follows it
    const patch: [number, Uint8Array][] = Array.from({ length: 1 + int(next, 3) }, () => [1536 + int(next, next() < 0.3 ? 64 : bytes.length - 1600), Uint8Array.of(int(next, 256))]);
    ooxml(`damaged ${base} ${n}`, { base, patch }, patched(bytes, patch), password);
  }
}

// ---- legacy ciphers ---------------------------------------------------------------------------------------------------

function rc4(name: string, header: Uint8Array, at: number, password: string) {
  const result = attempt(() => openRc4(header, at, password), (c: any) => ({ end: c.headerEnd, keys: [0, 1, 513].map((b) => hex(c.blockKey(b))) }));
  add({ kind: "rc4", name, header: b64(header), at, password, out: result });
}
const seeds = random(23);
for (const scheme of ["rc4", "cryptoapi", "cryptoapi40"] as const) {
  for (const password of ["pa55", "", "pässwörd 漢", "y".repeat(300)]) {
    const { header } = legacyHeader(scheme, password);
    rc4(`${scheme} right ${password.length}`, header, 0, password);
    rc4(`${scheme} wrong ${password.length}`, header, 0, `${password}!`);
    rc4(`${scheme} at 2 ${password.length}`, cat(Uint8Array.of(1, 0), header), 2, password);
  }
  const { header } = legacyHeader(scheme, "pa55");
  for (let cut = 0; cut < header.length; cut += 7) rc4(`${scheme} cut ${cut}`, header.subarray(0, cut), 0, "pa55");
  for (let n = 0; n < 120; n++) {
    const bytes = Uint8Array.from(header);
    for (let m = 0; m <= int(seeds, 2); m++) bytes[int(seeds, seeds() < 0.6 ? Math.min(48, bytes.length) : bytes.length)] = int(seeds, 256);
    rc4(`damaged ${scheme} ${n}`, bytes, 0, "pa55");
  }
}
for (const password of ["a", "abc", "Secret", "123456789012345", "1234567890123456789", "pässwörd", "漢字", "ĀȀ", "😀x", "ÿ", ""]) {
  const bytes = Uint8Array.from([...password].slice(0, 15), (c) => c.codePointAt(0)! & 255);
  const stored = bytes.length ? xorVerifier(bytes) : 0;
  add({ kind: "xor", password, latin: b64(bytes), verifier: stored, array: hex(xorArray(bytes)), out: attempt(() => openXor(stored, password), (c: any) => hex(c.array)), wrong: attempt(() => openXor((stored ^ 1) >>> 0, password), () => "opened") });
}
for (let n = 0; n < 40; n++) {
  const next = random(n + 900);
  const data = noise(next, 100 + int(next, 3000));
  const xor = n % 4 === 0;
  if (xor) for (let i = 0; i < data.length; i += 3) data[i] = 0;
  const header = legacyHeader((["rc4", "cryptoapi", "cryptoapi40"] as const)[n % 3]!, "pw").header;
  const cipher = xor ? openXor(xorVerifier(utf16("pw").filter((_, i) => i % 2 === 0)), "pw") : openRc4(header, 0, "pw");
  const ranges = Array.from({ length: 1 + int(next, 5) }, () => { const a = int(next, data.length + 50); return [a, a + int(next, 900) - 50].map((v) => Math.max(0, v)) as [number, number]; });
  const block = [512, 1024, 16][n % 3]!;
  const after = Uint8Array.from(data);
  decryptRanges(after, cipher, block, ranges);
  add({ kind: "ranges", header: xor ? null : b64(header), data: b64(data), block, ranges, out: sha(after) });
}

// ---- the legacy files of the corpus ------------------------------------------------------------------------------------

for (const row of readFileSync(join(corpus, "MANIFEST.md"), "utf8").split("\n")) {
  const [file, , password] = row.replace(/^\| /, "").split(" | ");
  if (!file || !/\.doc$/.test(file) || !password) continue;
  const cf = parseCfb(new Uint8Array(readFileSync(join(corpus, file))));
  const word = cf.stream("WordDocument")!, flags = word[10]! | (word[11]! << 8);
  if (!(flags & 0x100)) continue;
  const table = cf.stream(flags & 0x200 ? "1Table" : "0Table")!;
  // As `formats/doc.ts` decrypts them
  const result = attempt(() => (flags & 0x8000 ? openXor((word[14]! | (word[15]! << 8) | (word[16]! << 16) | (word[17]! << 24)) >>> 0, password) : openRc4(table, 0, password)), (cipher: any) => {
    const w = Uint8Array.from(word), t = Uint8Array.from(table);
    decryptRanges(w, cipher, 512, [[68, w.length]]);
    decryptRanges(t, cipher, 512, [[cipher.kind === "rc4" ? cipher.headerEnd : 0, t.length]]);
    return [sha(w), sha(t)];
  });
  add({ kind: "doc", file, password, out: result });
}

writeFileSync(out, lines.join("\n") + "\n");
console.log(`${lines.length} cases`);
