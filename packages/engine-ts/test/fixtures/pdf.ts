// Test-only PDF writer: builds well-formed (and deliberately damaged) PDFs in memory so the reader, the interpreter and
// the rasteriser are tested on files whose content is known. Supports xref tables, xref streams with object streams,
// incremental updates, junk before the header, broken offsets, and encryption (RC4 40/128, AESV2, AESV3 R5/R6).
import { deflateSync } from "node:zlib";
import { aesCbcEncrypt } from "../../src/crypto/aes.js";
import { concat } from "../../src/crypto/hash.js";
import { Rc4, md5 } from "../../src/crypto/rc4.js";
import { hashR56 } from "../../src/pdf/crypt.js";

// PDF files are bytes: strings are written as Latin-1 so binary content (inline image data) survives
const bytes = (s: string): Uint8Array => Uint8Array.from(s, (c) => c.charCodeAt(0) & 255);
const hex = (b: Uint8Array): string => "<" + [...b].map((x) => x.toString(16).padStart(2, "0")).join("") + ">";

/** What an object definition may use while it is serialised (strings and streams are encrypted when the file is). */
export interface ObjCtx {
  readonly num: number;
  /** A text string as a (possibly encrypted) hex string token. */
  text(s: string): string;
  /** A complete stream object body; `dict` holds the extra dictionary entries (without << >>). */
  stream(dict: string, data: Uint8Array | string, flate?: boolean): Uint8Array;
}

/** An object body: text, bytes, or a function of the serialisation context. */
export type ObjDef = string | Uint8Array | ((c: ObjCtx) => string | Uint8Array);

/** Encryption schemes the writer can produce. */
export type Scheme = { readonly kind: "rc4"; readonly bits: 40 | 128; readonly user: string; readonly owner: string } | { readonly kind: "aesv2"; readonly user: string; readonly owner: string } | { readonly kind: "aesv3"; readonly rev: 5 | 6; readonly user: string; readonly owner: string };

/** Build options. */
export interface BuildOptions {
  readonly root: number;
  readonly info?: number;
  /** table (default), stream (xref stream), objstm (xref stream + object streams), none (no xref at all), badoffsets, notrailer. */
  readonly xref?: "table" | "stream" | "objstm" | "none" | "badoffsets" | "notrailer";
  /** Bytes of junk before `%PDF-`. */
  readonly junk?: number;
  readonly encrypt?: Scheme;
}

const PAD = Uint8Array.from([0x28, 0xbf, 0x4e, 0x5e, 0x4e, 0x75, 0x8a, 0x41, 0x64, 0x00, 0x4e, 0x56, 0xff, 0xfa, 0x01, 0x08, 0x2e, 0x2e, 0x00, 0xb6, 0xd0, 0x68, 0x3e, 0x80, 0x2f, 0x0c, 0xa9, 0xfe, 0x64, 0x53, 0x69, 0x7a]);
const padPw = (pw: string): Uint8Array => { const o = new Uint8Array(32); const b = bytes(pw).subarray(0, 32); o.set(b); o.set(PAD.subarray(0, 32 - b.length), b.length); return o; };

/** Encryption state for a file being built. */
interface Crypto {
  readonly dict: string;
  readonly id: Uint8Array;
  str(num: number, b: Uint8Array): Uint8Array;
  stm(num: number, b: Uint8Array): Uint8Array;
}

/** Builds the /Encrypt dictionary text and the cipher functions for a scheme. */
function makeCrypto(s: Scheme): Crypto {
  // A fixed file ID and permission value keep the generated files reproducible
  const id = Uint8Array.from({ length: 16 }, (_, i) => (i * 7 + 3) & 255);
  const P = -3904;
  const pBytes = Uint8Array.from([P & 255, (P >> 8) & 255, (P >> 16) & 255, (P >> 24) & 255]);
  if (s.kind === "aesv3") {
    // Revisions 5/6: random file key wrapped under the user and owner passwords
    const fileKey = Uint8Array.from({ length: 32 }, (_, i) => (i * 11 + 5) & 255);
    const vs = Uint8Array.from([1, 2, 3, 4, 5, 6, 7, 8]), ks = Uint8Array.from([9, 10, 11, 12, 13, 14, 15, 16]);
    const upw = bytes(s.user), opw = bytes(s.owner), zero = new Uint8Array(16);
    const u = concat(hashR56(s.rev, upw, vs, new Uint8Array(0)), vs, ks);
    const ue = aesCbcEncrypt(hashR56(s.rev, upw, ks, new Uint8Array(0)), zero, fileKey);
    const ovs = Uint8Array.from([21, 22, 23, 24, 25, 26, 27, 28]), oks = Uint8Array.from([31, 32, 33, 34, 35, 36, 37, 38]);
    const o = concat(hashR56(s.rev, opw, ovs, u), ovs, oks);
    const oe = aesCbcEncrypt(hashR56(s.rev, opw, oks, u), zero, fileKey);
    // The /Perms entry is not verified by the reader, so zeros are enough for the fixture
    const perms = new Uint8Array(16);
    const dict = `<< /Filter /Standard /V 5 /R ${s.rev} /Length 256 /P ${P} /O ${hex(o)} /U ${hex(u)} /OE ${hex(oe)} /UE ${hex(ue)} /Perms ${hex(perms)} /CF << /StdCF << /CFM /AESV3 /AuthEvent /DocOpen /Length 32 >> >> /StmF /StdCF /StrF /StdCF >>`;
    const aes = (b: Uint8Array): Uint8Array => aesEncryptPkcs(fileKey, b);
    return { dict, id, str: (_n, b) => aes(b), stm: (_n, b) => aes(b) };
  }
  // x
  // Revisions 2–4: MD5/RC4-based key derivation
  const rev = s.kind === "aesv2" ? 4 : s.bits === 40 ? 2 : 3;
  const n = s.kind === "aesv2" ? 16 : s.bits / 8;
  // Algorithm 3: the owner entry is the padded user password encrypted under a key derived from the owner password
  let ownerHash = md5(padPw(s.owner));
  if (rev >= 3) for (let i = 0; i < 50; i++) ownerHash = md5(ownerHash);
  const ownerKey = ownerHash.subarray(0, n);
  let o: Uint8Array = new Rc4(ownerKey).apply(Uint8Array.from(padPw(s.user)));
  if (rev >= 3) for (let i = 1; i <= 19; i++) o = new Rc4(ownerKey.map((b) => b ^ i)).apply(o);
  // Algorithm 2: the file key from the user password, /O, /P and the first ID (R3 and later stretch it with 50 more MD5 rounds)
  let k = md5(concat(padPw(s.user), o, pBytes, id));
  if (rev >= 3) for (let i = 0; i < 50; i++) k = md5(k.subarray(0, n));
  const fileKey = k.subarray(0, n);
  // Algorithms 4 and 5: /U proves the user password (R2 encrypts the padding, R3/R4 encrypt a hash of padding and ID)
  let u: Uint8Array;
  if (rev === 2) u = new Rc4(fileKey).apply(Uint8Array.from(PAD));
  else {
    let x: Uint8Array = new Rc4(fileKey).apply(Uint8Array.from(md5(concat(PAD, id))));
    for (let i = 1; i <= 19; i++) x = new Rc4(fileKey.map((b) => b ^ i)).apply(x);
    u = concat(x, new Uint8Array(16));
  }
  // Per-object key: file key plus object and generation numbers (and "sAlT" for AES), hashed and truncated
  const objKey = (num: number, aes: boolean): Uint8Array => md5(concat(fileKey, Uint8Array.from([num & 255, (num >> 8) & 255, (num >> 16) & 255, 0, 0]), aes ? bytes("sAlT") : new Uint8Array(0))).subarray(0, Math.min(n + 5, 16));
  const cf = s.kind === "aesv2" ? "/CF << /StdCF << /CFM /AESV2 /AuthEvent /DocOpen /Length 16 >> >> /StmF /StdCF /StrF /StdCF" : "";
  const dict = `<< /Filter /Standard /V ${s.kind === "aesv2" ? 4 : s.bits === 40 ? 1 : 2} /R ${rev} /Length ${n * 8} /P ${P} /O ${hex(o)} /U ${hex(u)} ${cf} >>`;
  if (s.kind === "aesv2") return { dict, id, str: (num, b) => aesEncryptPkcs(objKey(num, true), b), stm: (num, b) => aesEncryptPkcs(objKey(num, true), b) };
  return { dict, id, str: (num, b) => new Rc4(objKey(num, false)).apply(Uint8Array.from(b)), stm: (num, b) => new Rc4(objKey(num, false)).apply(Uint8Array.from(b)) };
}

/** AES-CBC with PKCS#5 padding and a fixed IV prefix. */
function aesEncryptPkcs(key: Uint8Array, data: Uint8Array): Uint8Array {
  // A fixed IV is fine for a test fixture; PKCS#5 padding fills the last block
  const iv = Uint8Array.from({ length: 16 }, (_, i) => i * 3);
  const pad = 16 - (data.length % 16);
  const padded = new Uint8Array(data.length + pad);
  padded.set(data);
  padded.fill(pad, data.length);
  return concat(iv, aesCbcEncrypt(key, iv, padded));
}

/** Serialises one object definition. */
function body(def: ObjDef, num: number, crypto: Crypto | undefined): Uint8Array {
  // Strings and stream data go through the file's cipher with this object's number when the file is encrypted
  const ctx: ObjCtx = {
    num,
    text: (s) => hex(crypto ? crypto.str(num, bytes(s)) : bytes(s)),
    stream(dict, data, flate = false) {
      // Streams may be Flate-compressed first; the cipher then applies to the compressed bytes, as in real files
      let d = typeof data === "string" ? bytes(data) : data;
      let extra = dict;
      if (flate) { d = Uint8Array.from(deflateSync(d)); extra += " /Filter /FlateDecode"; }
      if (crypto) d = crypto.stm(num, d);
      return concat(bytes(`<< ${extra} /Length ${d.length} >>\nstream\n`), d, bytes("\nendstream"));
    },
  };
  const v = typeof def === "function" ? def(ctx) : def;
  return typeof v === "string" ? bytes(v) : v;
}

/** Builds a PDF from numbered objects. */
export function buildPdf(defs: Readonly<Record<number, ObjDef>>, o: BuildOptions): Uint8Array {
  // Objects are written in number order; the encryption dictionary and any object stream get the next free numbers
  const nums = Object.keys(defs).map(Number).sort((a, b) => a - b);
  const max = Math.max(...nums, o.encrypt ? 0 : 0);
  const encryptNum = o.encrypt ? max + 1 : -1;
  const crypto = o.encrypt ? makeCrypto(o.encrypt) : undefined;
  const parts: Uint8Array[] = [];
  let pos = 0;
  const emit = (b: Uint8Array): void => { parts.push(b); pos += b.length; };
  if (o.junk) emit(bytes("x".repeat(o.junk) + "\n"));
  emit(bytes("%PDF-1.7\n%âãÏÓ\n"));
  const offsets = new Map<number, number>();
  const xrefKind = o.xref ?? "table";
  const useObjStm = xrefKind === "objstm";
  const inStm: number[] = [];
  // Bodies are built first so the object stream can pack the non-stream ones
  const objBodies = new Map<number, Uint8Array>();
  for (const n of nums) {
    let b = body(defs[n]!, n, crypto);
    // Streams cannot live in object streams; the others do, and are not encrypted one by one (the stream is)
    const isStream = b.length > 0 && String.fromCharCode(...b.subarray(Math.max(0, b.length - 9))) === "endstream";
    if (useObjStm && !isStream) { inStm.push(n); b = body(defs[n]!, n, undefined); }
    objBodies.set(n, b);
  }
  // Offsets are recorded relative to the header so files with junk before it still have correct tables
  const writeObj = (n: number, b: Uint8Array): void => { offsets.set(n, pos - (o.junk ? o.junk + 1 : 0)); emit(bytes(`${n} 0 obj\n`)); emit(b); emit(bytes("\nendobj\n")); };
  // Object stream: pairs "num offset" then the bodies
  // An object stream packs the plain objects: pairs of "number offset", then the bodies
  let objStmNum = -1;
  if (useObjStm && inStm.length > 0) {
    objStmNum = max + 2;
    let head = "", bodies = "";
    for (const n of inStm) { head += `${n} ${bodies.length} `; bodies += new TextDecoder("latin1").decode(objBodies.get(n)!) + "\n"; }
    const stmCtx = body((c) => c.stream(`/Type /ObjStm /N ${inStm.length} /First ${head.length}`, head + bodies, true), objStmNum, crypto);
    objBodies.set(objStmNum, stmCtx);
  }
  for (const [n, b] of objBodies) if (!(useObjStm && inStm.includes(n))) writeObj(n, b);
  if (o.encrypt) { offsets.set(encryptNum, pos - (o.junk ? o.junk + 1 : 0)); emit(bytes(`${encryptNum} 0 obj\n${crypto!.dict}\nendobj\n`)); }
  const size = Math.max(max, encryptNum, objStmNum) + 1;
  const idStr = crypto ? `/ID [${hex(crypto.id)} ${hex(crypto.id)}]` : "";
  const encStr = o.encrypt ? `/Encrypt ${encryptNum} 0 R` : "";
  const infoStr = o.info ? `/Info ${o.info} 0 R` : "";
  const startx = pos - (o.junk ? o.junk + 1 : 0);
  // Damaged variants: no cross-reference data at all, or no trailer
  if (xrefKind === "none") { emit(bytes(`trailer\n<< /Size ${size} /Root ${o.root} 0 R ${infoStr} ${encStr} ${idStr} >>\n%%EOF\n`)); return concat(...parts); }
  if (xrefKind === "notrailer") { emit(bytes("%%EOF\n")); return concat(...parts); }
  if (xrefKind === "stream" || xrefKind === "objstm") {
    // Cross-reference stream: type, field 2, field 3 per object (3, 4 and 1 byte fields)
    // A cross-reference stream: one row of (type, 3-byte offset, 1-byte index) per object, Flate-compressed
    const xnum = size;
    const rows: number[] = [];
    const entry = (t: number, a: number, b: number): void => { rows.push(t, (a >> 16) & 255, (a >> 8) & 255, a & 255, b & 255); };
    for (let n = 0; n <= xnum; n++) {
      if (n === 0) entry(0, 0, 255);
      else if (n === xnum) entry(1, pos - (o.junk ? o.junk + 1 : 0), 0);
      else if (useObjStm && inStm.includes(n)) entry(2, objStmNum, inStm.indexOf(n));
      else if (offsets.has(n)) entry(1, offsets.get(n)!, 0);
      else entry(0, 0, 0);
    }
    const data = Uint8Array.from(deflateSync(Uint8Array.from(rows)));
    // The xref stream is never encrypted
    emit(bytes(`${xnum} 0 obj\n<< /Type /XRef /Size ${xnum + 1} /W [1 3 1] /Root ${o.root} 0 R ${infoStr} ${encStr} ${idStr} /Filter /FlateDecode /Length ${data.length} >>\nstream\n`));
    emit(data);
    emit(bytes(`\nendstream\nendobj\nstartxref\n${startx}\n%%EOF\n`));
    return concat(...parts);
  }
  // Classic table (with deliberately wrong offsets for "badoffsets")
  // A classic table; "badoffsets" shifts every offset by 7 bytes so each lookup lands in the wrong place
  let table = `xref\n0 ${size}\n0000000000 65535 f \n`;
  for (let n = 1; n < size; n++) {
    const off = offsets.get(n);
    const shown = off === undefined ? undefined : xrefKind === "badoffsets" ? off + 7 : off;
    table += shown === undefined ? "0000000000 00000 f \n" : `${String(shown).padStart(10, "0")} 00000 n \n`;
  }
  emit(bytes(table + `trailer\n<< /Size ${size} /Root ${o.root} 0 R ${infoStr} ${encStr} ${idStr} >>\nstartxref\n${startx}\n%%EOF\n`));
  return concat(...parts);
}

/** Appends an incremental update that replaces objects (a new classic xref section chained by /Prev). */
export function appendRevision(base: Uint8Array, defs: Readonly<Record<number, ObjDef>>, root: number, size: number): Uint8Array {
  // Find the previous startxref so the update's trailer can chain to it with /Prev
  const text = new TextDecoder("latin1").decode(base);
  const prev = Number(/startxref\s+(\d+)/.exec(text.slice(text.lastIndexOf("startxref")))![1]);
  // The update keeps every original byte and appends new objects, a new xref section and a trailer
  const parts: Uint8Array[] = [base];
  let pos = base.length;
  const offs: [number, number][] = [];
  for (const n of Object.keys(defs).map(Number)) {
    const b = body(defs[n]!, n, undefined);
    offs.push([n, pos]);
    const chunk = concat(bytes(`${n} 0 obj\n`), b, bytes("\nendobj\n"));
    parts.push(chunk);
    pos += chunk.length;
  }
  // One subsection per replaced object, then the trailer chains to the old table with /Prev
  let sec = "xref\n";
  for (const [n, off] of offs) sec += `${n} 1\n${String(off).padStart(10, "0")} 00000 n \n`;
  sec += `trailer\n<< /Size ${size} /Root ${root} 0 R /Prev ${prev} >>\nstartxref\n${pos}\n%%EOF\n`;
  parts.push(bytes(sec));
  return concat(...parts);
}

// ---- document builders -----------------------------------------------------------------------------------

/** A one-page Letter PDF with a Helvetica text line and a red rectangle. */
export function simplePdf(opts: { text?: string; xref?: BuildOptions["xref"]; junk?: number; encrypt?: Scheme } = {}): Uint8Array {
  const text = opts.text ?? "Hello PDF world";
  // A text line and a red rectangle: enough to check both text extraction and painting
  const content = `BT /F1 24 Tf 72 700 Td (${text}) Tj ET\n1 0 0 rg 72 500 100 50 re f\n`;
  // One page tree node, one page, one content stream, one Helvetica font and an /Info dictionary
  return buildPdf({
    1: "<< /Type /Catalog /Pages 2 0 R >>",
    2: "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    3: "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
    4: (c) => c.stream("", content, true),
    5: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    6: (c) => `<< /Title ${c.text("Test Title")} /Author ${c.text("Test Author")} >>`,
  }, { root: 1, info: 6, ...(opts.xref ? { xref: opts.xref } : {}), ...(opts.junk ? { junk: opts.junk } : {}), ...(opts.encrypt ? { encrypt: opts.encrypt } : {}) });
}

/** A page whose content is `content`, with extra page-level entries and extra objects. */
export function pageWith(content: string, resources = "", extra: Readonly<Record<number, ObjDef>> = {}, pageEntries = "", mediaBox = "[0 0 200 200]", flate = false): Uint8Array {
  return buildPdf({
    1: "<< /Type /Catalog /Pages 2 0 R >>",
    2: "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    // Caller-supplied resources and page entries (rotation, crop box, annotations) are spliced into the page dictionary
    3: `<< /Type /Page /Parent 2 0 R /MediaBox ${mediaBox} /Contents 4 0 R /Resources << ${resources} >> ${pageEntries} >>`,
    // The content stream is the test's page content, optionally Flate-compressed
    4: (c) => c.stream("", content, flate),
    ...extra,
  }, { root: 1 });
}

/** A 3-glyph-wide minimal CFF font with one glyph, "A": a 500x700 square starting at x = 100. */
export function cffFont(): Uint8Array {
  // An INDEX is a count, an offset size, count + 1 offsets and the data
  const idx = (items: Uint8Array[]): Uint8Array => {
    // INDEX with 1-byte offsets (all test data is small); an empty INDEX is only its two-byte count
    if (items.length === 0) return Uint8Array.from([0, 0]);
    const out = [items.length >> 8, items.length & 255, 1, 1];
    let o = 1;
    for (const it of items) { o += it.length; out.push(o); }
    return concat(Uint8Array.from(out), ...items);
  };
  const header = Uint8Array.from([1, 0, 4, 1]);
  const names = idx([bytes("T")]);
  const strings = idx([]);
  const gsubrs = idx([]);
  // Glyph "A": rmoveto 100 0, rlineto 500 0 0 700 −500 0, endchar (numbers use the 1- and 2-byte forms of Type 2 charstrings)
  const csA = Uint8Array.from([239, 139, 21, 248, 136, 139, 139, 249, 80, 252, 136, 139, 5, 14]);
  const csNotdef = Uint8Array.from([14]);
  const charstrings = idx([csNotdef, csA]);
  const charset = Uint8Array.from([0, 0, 34]);
  const priv = Uint8Array.from([248, 136, 20, 139, 21]);
  // Top DICT with fixed-size (5-byte) offsets: charset (15), CharStrings (17), Private (18)
  const topLen = 6 + 6 + 11;
  const topIdxLen = 2 + 1 + 2 + topLen;
  const base = header.length + names.length + topIdxLen + strings.length + gsubrs.length;
  const charsetOff = base, csOff = base + charset.length, privOff = csOff + charstrings.length;
  // Top DICT offsets use the 5-byte integer form so the dictionary has a fixed size
  const i32 = (v: number): number[] => [29, (v >> 24) & 255, (v >> 16) & 255, (v >> 8) & 255, v & 255];
  const top = Uint8Array.from([...i32(charsetOff), 15, ...i32(csOff), 17, ...i32(priv.length), ...i32(privOff), 18]);
  return concat(header, names, idx([top]), strings, gsubrs, charset, charstrings, priv);
}

/** A minimal Type 1 font program with one glyph, "A": a 500x700 square. */
export function type1Font(): Uint8Array {
  // Type 1 encryption: four lead bytes, then each byte is XORed with the running key
  const crypt = (data: Uint8Array, r: number, lead: number): Uint8Array => {
    // Random lead bytes (fixed here) precede the plaintext; the key then absorbs each cipher byte
    const input = concat(new Uint8Array(lead).fill(7), data);
    const out = new Uint8Array(input.length);
    for (let i = 0; i < input.length; i++) { const c = input[i]! ^ (r >> 8); out[i] = c; r = ((c + r) * 52845 + 22719) & 0xffff; }
    return out;
  };
  // Type 1 charstring numbers: one byte for −107..107, two bytes beyond
  const n2 = (v: number): number[] => (v >= -107 && v <= 107 ? [v + 139] : v >= 108 ? [247 + ((v - 108) >> 8), (v - 108) & 255] : [251 + ((-v - 108) >> 8), (-v - 108) & 255]);
  // hsbw: 100 600; then rmoveto 0 0; hlineto 500; vlineto 700; hlineto -500; closepath; endchar
  // hsbw 100 600, rmoveto 0 0, hlineto 500, vlineto 700, hlineto −500, closepath, endchar
  const csA = Uint8Array.from([...n2(100), ...n2(600), 13, ...n2(0), ...n2(0), 21, ...n2(500), 6, ...n2(700), 7, ...n2(-500), 6, 9, 14]);
  const csNotdef = Uint8Array.from([...n2(0), ...n2(500), 13, 14]);
  const a = crypt(csA, 4330, 4), nd = crypt(csNotdef, 4330, 4);
  const priv = concat(
    bytes("dup /Private 8 dict dup begin\n/RD {string currentfile exch readstring pop} executeonly def\n/ND {noaccess def} executeonly def\n/NP {noaccess put} executeonly def\n/lenIV 4 def\n/Subrs 0 array\nND\n2 index /CharStrings 2 dict dup begin\n"),
    bytes(`/.notdef ${nd.length} RD `), nd, bytes(" ND\n"), bytes(`/A ${a.length} RD `), a, bytes(" ND\nend end readonly put\n"),
  );
  const clear = bytes("%!PS-AdobeFont-1.0: Test 1.0\n/FontName /Test def\n/FontMatrix [0.001 0 0 0.001 0 0] readonly def\n/Encoding 256 array\n0 1 255 {1 index exch /.notdef put} for\ndup 65 /A put\nreadonly def\ncurrentdict end\ncurrentfile eexec\n");
  return concat(clear, crypt(priv, 55665, 4), bytes("\n0000000000000000000000000000000000000000000000000000000000000000\ncleartomark\n"));
}

/** A baseline JPEG of one 8x8 gray block with the given level (DC only, hand-made Huffman tables). */
export function tinyJpeg(level: number): Uint8Array {
  // A flat 8×8 block has only a DC coefficient: level = 128 + DC / 8 with every quantiser entry 1
  const dc = Math.round((level - 128) * 8);
  // DC category 10 covers 512..1023 (positive values here); one-bit codes for DC symbol 0x0A and AC symbol 0x00
  const bits = "0" + dc.toString(2).padStart(10, "0") + "0";
  const padded = bits + "1".repeat((8 - (bits.length % 8)) % 8);
  // Bit string: DC code 0, ten bits of the DC value, then the AC end-of-block code 0; 0xFF bytes are stuffed with 0x00
  const scan: number[] = [];
  for (let i = 0; i < padded.length; i += 8) { const b = parseInt(padded.slice(i, i + 8), 2); scan.push(b); if (b === 0xff) scan.push(0); }
  const seg = (m: number, d: number[]): number[] => [0xff, m, (d.length + 2) >> 8, (d.length + 2) & 255, ...d];
  return Uint8Array.from([
    0xff, 0xd8,
    ...seg(0xdb, [0, ...new Array<number>(64).fill(1)]),
    ...seg(0xc0, [8, 0, 8, 0, 8, 1, 1, 0x11, 0]),
    ...seg(0xc4, [0x00, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x0a]),
    ...seg(0xc4, [0x10, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x00]),
    ...seg(0xda, [1, 1, 0x00, 0, 63, 0]),
    ...scan, 0xff, 0xd9,
  ]);
}
