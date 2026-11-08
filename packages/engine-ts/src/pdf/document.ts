// The PDF file reader (ISO 32000-2 §7.5): header, cross-reference tables and streams, hybrid files, object streams,
// incremental updates, decryption, and repair by scanning when the cross-reference data is wrong or missing.
// Objects are parsed lazily and cached. Every count and length from the file is bounded (convention §11.6).
// Engine: $PDFCRAFT cos::Document::open_with_password (document/{open,reader,xref,objects}.rs, security.rs),
// hayro-syntax xref.rs (root_xref, fallback; MAX_XREF_CHAIN_DEPTH 256, MAX_REFERENCE_HOPS 32).

import { CorruptDocumentError, LimitError, type OpenLimits } from "@viewdocs/core";
import { SecurityHandler } from "./crypt.js";
import { decodeStream, filterChain, type DecodedStream } from "./filters.js";
import {
  PdfKeyword, PdfName, PdfRef, PdfStream, PdfString, dictOf, isArray, isDict, isName, numberOf, type PdfDict, type PdfObj,
} from "./objects.js";
import { Lexer, indexOfBytes, intOf, lastIndexOfBytes, readIndirectObject } from "./parser.js";

/** Hostile-input limits of the PDF reader (named, per convention §11.2); derived from the open limits. */
export interface PdfLimits {
  /** Decoded bytes of one stream. */
  readonly maxStreamBytes: number;
  /** Entries in the cross-reference data. */
  readonly maxObjects: number;
  /** Pages walked in the page tree. */
  readonly maxPages: number;
  /** Pixels of one decoded image. */
  readonly maxImagePixels: number;
  /** Content-stream operators run for one page. */
  readonly maxOperators: number;
  /** Decoded content bytes of one page (all its streams and forms). */
  readonly maxPageBytes: number;
}

/** Maps the shared open limits to the PDF reader's limits. Engine: $PDFCRAFT cos budget MAX_PAGE_DECODED 256 MiB, hayro MAX_PAGE_CONTENT. */
export function pdfLimits(l: OpenLimits): PdfLimits {
  return {
    // One stream never decodes past the part limit or 256 MiB, whichever is smaller
    maxStreamBytes: Math.min(l.maxPartBytes, 256 * 1024 * 1024),
    // Cross-reference entries, operators and bytes have fixed upper bounds; the page and image caps follow the open limits
    maxObjects: 8_000_000,
    maxPages: l.maxPages,
    maxImagePixels: 40_000_000,
    maxOperators: 4_000_000,
    maxPageBytes: 256 * 1024 * 1024,
  };
}

/** One cross-reference entry: 0 = free, 1 = at a file offset, 2 = inside an object stream. */
interface XrefEntry { readonly t: 0 | 1 | 2; readonly a: number; readonly b: number }

/** An object stream's index: object numbers and their offsets after `/First`. */
interface ObjStm { readonly data: Uint8Array; readonly first: number; readonly nums: readonly number[]; readonly offs: readonly number[] }

/** Follow at most this many references in a row (a reference cycle ends in `undefined`). Engine: hayro MAX_REFERENCE_HOPS. */
const MAX_REF_HOPS = 32;
/** Longest `/Prev` chain followed. Engine: hayro MAX_XREF_CHAIN_DEPTH. */
const MAX_XREF_CHAIN = 256;
/** How far into the file a header may sit, and how far from the end `startxref` is searched. */
const HEADER_WINDOW = 1024;
const STARTXREF_WINDOW = 2048;

/** An open PDF: object access, stream decoding, warnings. */
export class PdfDocument {
  /** Counts of what was repaired or skipped, by warning code. */
  readonly warnings = new Map<string, number>();
  /** The merged trailer (newest `/Root`, `/Encrypt`, `/ID`, `/Info`). */
  trailer: PdfDict = new Map();
  /** True when the file asks for a password (encrypted), even if the empty one opened it. */
  encrypted = false;

  private readonly xref = new Map<number, XrefEntry>();
  private readonly cache = new Map<number, PdfObj>();
  private readonly loading = new Set<number>();
  private readonly objStms = new Map<number, ObjStm | undefined>();
  private headerOffset = 0;
  private security: SecurityHandler | undefined;
  private encryptNum = -1;
  private rebuilt = false;

  private constructor(readonly data: Uint8Array, readonly limits: PdfLimits) {}

  /** Opens a file. Throws typed errors only: CorruptDocumentError, NeedsPasswordError, WrongPasswordError, LimitError… */
  static open(data: Uint8Array, password: string | undefined, limits: PdfLimits): PdfDocument {
    const doc = new PdfDocument(data, limits);
    doc.init(password);
    return doc;
  }

  /** Records a warning (repeats are counted). */
  warn(code: string): void {
    this.warnings.set(code, (this.warnings.get(code) ?? 0) + 1);
  }

  /** The open sequence: header → cross-reference chain → security → catalog check → repair when needed. */
  private init(password: string | undefined): void {
    // 1. The header may sit after leading junk (up to a KiB); offsets in the file are relative to it
    const h = indexOfBytes(this.data, "%PDF-", 0, HEADER_WINDOW);
    if (h < 0) throw new CorruptDocumentError("no PDF header");
    this.headerOffset = h;
    // 2. Read the cross-reference chain; any failure here means "repair", not "give up"
    let ok = true;
    try { this.readXrefChain(); } catch (e) { if (e instanceof LimitError) throw e; ok = false; }
    // 3. Security first: the catalog may sit in an encrypted object stream, so it cannot be checked before the key is known
    if (ok) this.setupSecurity(password);
    // 4. A missing catalog (or one without /Pages) means the cross-reference data is wrong: rebuild it by scanning.
    // After the rebuild any catalog is accepted: a damaged page tree is recovered later from the page objects themselves.
    if (!ok || !this.hasRoot(true)) {
      this.rebuild();
      this.setupSecurity(password);
      this.registerObjectStreams();
      if (!this.hasRoot(false)) throw new CorruptDocumentError("no document catalog");
    }
  }

  // ---- objects -------------------------------------------------------------------------------------------

  /** Loads object `num` (cached); undefined for free, missing or unreadable objects. */
  get(num: number): PdfObj {
    if (this.cache.has(num)) return this.cache.get(num);
    const e = this.xref.get(num);
    // Free and unknown numbers are null; an object that is mid-load answers null to its own recursive request
    if (!e || e.t === 0 || this.loading.has(num)) return undefined;
    // A /Length that points at the object being loaded would recurse: the guard answers undefined to the inner request
    this.loading.add(num);
    let obj: PdfObj;
    try {
      obj = e.t === 1 ? this.loadAt(num, e.a) : this.loadFromStream(num, e.a, e.b);
    } finally {
      this.loading.delete(num);
    }
    // Both hits and misses are cached so a missing object is looked up once
    this.cache.set(num, obj);
    return obj;
  }

  /** Follows references until a direct object (at most `MAX_REF_HOPS`). */
  resolve(o: PdfObj): PdfObj {
    let cur = o;
    // Each hop loads one object; a cycle or a long chain ends in undefined (null)
    for (let i = 0; i < MAX_REF_HOPS; i++) {
      if (!(cur instanceof PdfRef)) return cur;
      cur = this.get(cur.num);
    }
    return undefined;
  }

  /** The dictionary behind an object (a dictionary or a stream's), or undefined. */
  dict(o: PdfObj): PdfDict | undefined {
    return dictOf(this.resolve(o));
  }

  /** A resolved number entry of a dictionary. */
  num(d: PdfDict | undefined, key: string): number | undefined {
    return numberOf(this.resolve(d?.get(key)));
  }

  /** A resolved array entry of a dictionary, with its elements resolved one level. */
  array(d: PdfDict | undefined, key: string): readonly PdfObj[] | undefined {
    const a = this.resolve(d?.get(key));
    return isArray(a) ? a.map((x) => this.resolve(x)) : undefined;
  }

  /** A resolved name entry of a dictionary. */
  name(d: PdfDict | undefined, key: string): string | undefined {
    const n = this.resolve(d?.get(key));
    return n instanceof PdfName ? n.name : undefined;
  }

  /** Runs a stream's filter chain, bounded by `limits.maxStreamBytes` (a caller may ask for less, never for more). */
  decode(stream: PdfStream, maxOutput = this.limits.maxStreamBytes): DecodedStream {
    return decodeStream(stream, (o) => this.resolve(o), Math.min(maxOutput, this.limits.maxStreamBytes));
  }

  /** Decoded bytes of a stream with no image codec in its chain (empty when the chain ends in one). */
  bytes(stream: PdfStream, maxOutput = this.limits.maxStreamBytes): Uint8Array {
    const d = this.decode(stream, maxOutput);
    return d.image ? new Uint8Array(0) : d.data;
  }

  /** Number of objects the cross-reference data lists. */
  get objectCount(): number {
    return this.xref.size;
  }

  /** The numbers of all listed objects, ascending (used only to repair a broken page tree). */
  objectNumbers(): number[] {
    return [...this.xref.keys()].sort((a, b) => a - b);
  }

  // ---- loading -------------------------------------------------------------------------------------------

  /** Reads the object at a file offset; a header that names another object triggers one repair. */
  private loadAt(num: number, offset: number): PdfObj {
    const length = (o: PdfObj): number | undefined => intOf(this.resolve(o));
    // Try the offset as written, then relative to the header (junk before `%PDF-` shifts every offset)
    const bases = this.headerOffset > 0 ? [this.headerOffset, 0] : [0];
    for (const base of bases) {
      const r = readIndirectObject(this.data, offset + base, length);
      if (r && r.num === num) return this.decryptObject(r.obj, num, r.gen);
    }
    // The offset is wrong: rebuild the table once and try again. The security handler survives the rebuild (same
    // /Encrypt dictionary, same key), so the password is not needed again.
    if (!this.rebuilt) {
      this.rebuild();
      this.registerObjectStreams();
      return this.reload(num);
    }
    return undefined;
  }

  /** Loads an object after a rebuild, from the offsets the scan found. */
  private reload(num: number): PdfObj {
    const e = this.xref.get(num);
    // After a rebuild the offsets come from the scan itself, so they are exact and need no second attempt
    if (!e || e.t === 0) return undefined;
    const length = (o: PdfObj): number | undefined => intOf(this.resolve(o));
    // After a rebuild the offsets come from the scan itself, so they are exact
    if (e.t === 1) {
      const r = readIndirectObject(this.data, e.a, length);
      return r && r.num === num ? this.decryptObject(r.obj, num, r.gen) : undefined;
    }
    return this.loadFromStream(num, e.a, e.b);
  }

  /** Reads object `num` out of object stream `stm` (objects in object streams are not encrypted individually). */
  private loadFromStream(num: number, stm: number, index: number): PdfObj {
    const os = this.objectStream(stm);
    if (!os) return undefined;
    // The index in the entry may be stale; fall back to a search by object number
    // The index in the entry may be stale in damaged files; fall back to a search by object number
    const i = os.nums[index] === num ? index : os.nums.indexOf(num);
    if (i < 0) return undefined;
    const off = os.first + (os.offs[i] ?? 0);
    if (off >= os.data.length) return undefined;
    const lex = new Lexer(os.data, off);
    return lex.readObject(true);
  }

  /** Decodes and indexes an object stream (cached). */
  private objectStream(stm: number): ObjStm | undefined {
    if (this.objStms.has(stm)) return this.objStms.get(stm);
    // Guard against a cycle (an object stream listed inside itself) while loading it
    this.objStms.set(stm, undefined);
    const s = this.get(stm);
    let result: ObjStm | undefined;
    if (s instanceof PdfStream) {
      const data = this.bytes(s);
      const n = this.num(s.dict, "N") ?? 0;
      const first = this.num(s.dict, "First") ?? 0;
      // N object pairs must fit in the data before First; a larger claim is damaged or hostile
      if (Number.isInteger(n) && n >= 0 && n <= data.length / 2 && first >= 0 && first <= data.length) {
        const lex = new Lexer(data, 0, first);
        const nums: number[] = [], offs: number[] = [];
        // The header is N pairs "objnum offset"
        for (let k = 0; k < n; k++) {
          const a = lex.readObject(false), b = lex.readObject(false);
          if (typeof a !== "number" || typeof b !== "number") break;
          nums.push(a); offs.push(b);
        }
        result = { data, first, nums, offs };
      }
    }
    this.objStms.set(stm, result);
    return result;
  }

  // ---- decryption ----------------------------------------------------------------------------------------

  /** Decrypts strings and stream data of a freshly loaded object (a no-op for unencrypted files and exempt objects). */
  private decryptObject(o: PdfObj, num: number, gen: number): PdfObj {
    const sec = this.security;
    // The /Encrypt dictionary itself is never encrypted
    if (!sec || num === this.encryptNum) return o;
    return this.decryptValue(sec, o, num, gen);
  }

  /** Recursive worker: rebuilds containers around decrypted strings. */
  private decryptValue(sec: SecurityHandler, o: PdfObj, num: number, gen: number): PdfObj {
    if (o instanceof PdfString) return new PdfString(sec.decryptString(num, gen, o.bytes));
    if (isArray(o)) return o.map((x) => this.decryptValue(sec, x, num, gen));
    if (o instanceof PdfStream) {
      const dict = this.decryptValue(sec, o.dict, num, gen) as PdfDict;
      // Exempt: cross-reference streams, identity crypt filters, and clear metadata
      const type = isName(dict.get("Type")) ? (dict.get("Type") as PdfName).name : undefined;
      if (type === "XRef" || (type === "Metadata" && !sec.encryptMetadata) || this.hasIdentityCrypt(dict)) return new PdfStream(dict, o.raw, num, gen);
      return new PdfStream(dict, sec.decryptStream(num, gen, o.raw), num, gen);
    }
    if (isDict(o)) {
      const m = new Map<string, PdfObj>();
      // Dictionary values may hold strings; keys never need decrypting
      for (const [k, v] of o) m.set(k, this.decryptValue(sec, v, num, gen));
      return m;
    }
    return o;
  }

  /** True when the stream's filters include `/Crypt` with the identity filter (not encrypted). */
  private hasIdentityCrypt(dict: PdfDict): boolean {
    for (const f of filterChain(dict, (o) => this.resolve(o))) {
      // A crypt filter without a name means Identity
      if (f.name === "Crypt") return (isName(f.parms?.get("Name")) ? (f.parms?.get("Name") as PdfName).name : "Identity") === "Identity";
    }
    return false;
  }

  /** Creates the security handler from the trailer (authenticating the password) and drops anything cached before it existed. */
  private setupSecurity(password: string | undefined): void {
    const enc = this.trailer.get("Encrypt");
    if (enc === undefined) { this.encrypted = false; return; }
    this.encrypted = true;
    // The /Encrypt dictionary is read plain: security is not set up yet, and it is exempt afterwards
    this.security = undefined;
    this.cache.clear();
    this.objStms.clear();
    this.encryptNum = enc instanceof PdfRef ? enc.num : -1;
    const dict = this.dict(enc);
    if (!dict) throw new CorruptDocumentError("unreadable /Encrypt dictionary");
    const idArr = this.resolve(this.trailer.get("ID"));
    const id0 = isArray(idArr) && this.resolve(idArr[0]) instanceof PdfString ? (this.resolve(idArr[0]) as PdfString).bytes : new Uint8Array(0);
    // Resolve indirect entries of the dictionary once (/CF and its entries are often references)
    const flat = new Map<string, PdfObj>();
    for (const [k, v] of dict) flat.set(k, this.resolveDeep(v, 0));
    this.security = SecurityHandler.open(flat, id0, password);
    // Anything loaded while the handler was missing was not decrypted
    this.cache.clear();
    this.objStms.clear();
  }

  /** Resolves references inside a small structure (the /Encrypt dictionary), depth-limited. */
  private resolveDeep(o: PdfObj, depth: number): PdfObj {
    const r = this.resolve(o);
    // Only a few levels are resolved: /Encrypt is small and a hostile one could nest forever
    if (depth > 4) return r;
    // Arrays and dictionaries are rebuilt with their entries resolved one level deeper
    if (isArray(r)) return r.map((x) => this.resolveDeep(x, depth + 1));
    if (isDict(r)) {
      const m = new Map<string, PdfObj>();
      for (const [k, v] of r) m.set(k, this.resolveDeep(v, depth + 1));
      return m;
    }
    return r;
  }

  // ---- cross-reference data ------------------------------------------------------------------------------

  /** True when the trailer names a catalog dictionary (strict: one that also has a /Pages entry). */
  private hasRoot(strict: boolean): boolean {
    const root = this.dict(this.trailer.get("Root"));
    return root !== undefined && (!strict || root.has("Pages"));
  }

  /** Reads every cross-reference section from the last `startxref`, newest first, following /Prev and /XRefStm. */
  private readXrefChain(): void {
    const tail = Math.max(0, this.data.length - STARTXREF_WINDOW);
    const at = lastIndexOfBytes(this.data, "startxref", tail);
    if (at < 0) throw new CorruptDocumentError("no startxref");
    const lex = new Lexer(this.data, at + 9);
    const start = lex.readObject(false);
    if (typeof start !== "number") throw new CorruptDocumentError("bad startxref");
    const seen = new Set<number>();
    let offset: number | undefined = start;
    let first = true;
    // Newest section first; a seen-set cuts /Prev cycles and the depth cap bounds long chains
    for (let depth = 0; offset !== undefined && depth < MAX_XREF_CHAIN; depth++) {
      if (seen.has(offset)) break;
      seen.add(offset);
      const section = this.readXrefSection(offset);
      if (!section) { if (first) throw new CorruptDocumentError("unreadable xref"); break; }
      // The newest trailer wins; older ones only fill keys that are still missing
      const merged = new Map(first ? section.trailer : this.trailer);
      if (!first) for (const [k, v] of section.trailer) if (!merged.has(k)) merged.set(k, v);
      this.trailer = merged;
      first = false;
      // Hybrid files: the /XRefStm stream holds the entries for objects in object streams, checked right after this table
      const stm = intOf(section.trailer.get("XRefStm"));
      if (stm !== undefined && !seen.has(stm)) { seen.add(stm); this.readXrefSection(stm); }
      // Now the table's free entries apply (to objects the hybrid stream did not list)
      for (const n of section.frees ?? []) this.addEntry(n, { t: 0, a: 0, b: 0 });
      offset = intOf(section.trailer.get("Prev"));
    }
    if (this.xref.size > this.limits.maxObjects) throw new LimitError("maxObjects", this.xref.size, this.limits.maxObjects);
  }

  /** Reads one cross-reference table or stream at `offset` (as written, then shifted by the header offset). */
  private readXrefSection(offset: number): { readonly trailer: PdfDict; readonly frees?: readonly number[] } | undefined {
    // Offsets are tried as written and shifted by the header offset (junk before %PDF- moves everything)
    const offsets = this.headerOffset > 0 ? [offset + this.headerOffset, offset] : [offset];
    for (const o of offsets) {
      if (o < 0 || o >= this.data.length) continue;
      const lex = new Lexer(this.data, o);
      lex.skipWs();
      // A classic table starts with the keyword "xref"; anything else must be a cross-reference stream object
      // A classic table starts with the keyword xref, otherwise the section must be a cross-reference stream object
      if (this.data[lex.pos] === 0x78 && indexOfBytes(this.data, "xref", lex.pos, lex.pos + 4) === lex.pos) {
        const t = this.readXrefTable(lex, lex.pos + 4);
        if (t) return t;
      } else {
        const t = this.readXrefStream(lex.pos);
        if (t) return t;
      }
    }
    return undefined;
  }

  /** Adds an entry only when the number has none yet (sections are read newest first, so the first one wins). */
  private addEntry(num: number, e: XrefEntry): void {
    if (this.xref.has(num)) return;
    if (this.xref.size >= this.limits.maxObjects) throw new LimitError("maxObjects", this.xref.size, this.limits.maxObjects);
    this.xref.set(num, e);
  }

  /** Parses a classic table: subsections of "offset gen n|f" lines, then the trailer dictionary. Free entries are returned, not added. */
  private readXrefTable(lex: Lexer, from: number): { readonly trailer: PdfDict; readonly frees: readonly number[] } | undefined {
    const frees: number[] = [];
    lex.pos = from;
    // Subsections until the "trailer" keyword
    for (let sub = 0; sub < 100_000; sub++) {
      lex.skipWs();
      if (this.data[lex.pos] === 0x74) break;
      let start = lex.readObject(false);
      const count = lex.readObject(false);
      if (typeof start !== "number" || typeof count !== "number" || !Number.isInteger(start) || !Number.isInteger(count) || count < 0) return undefined;
      // Each entry needs at least ~18 bytes: a larger count than the file can hold is hostile or damaged
      if (count > (this.data.length - lex.pos) / 10 + 1) return undefined;
      for (let i = 0; i < count; i++) {
        const off = lex.readObject(false), gen = lex.readObject(false), kind = lex.readObject(false);
        if (typeof off !== "number" || typeof gen !== "number" || !(kind instanceof PdfKeyword)) return undefined;
        // Quirk: "1 N" subsections whose first entry is the free head (0 65535 f) are really numbered from 0
        if (i === 0 && start === 1 && kind.word === "f" && gen === 65535) start = 0;
        // A free entry must not hide what the hybrid /XRefStm says about the same object: the caller adds frees after it
        if (kind.word === "n") this.addEntry(start + i, { t: 1, a: off, b: gen }); else frees.push(start + i);
      }
    }
    const kw = lex.readObject(false);
    if (!(kw instanceof PdfKeyword) || kw.word !== "trailer") return undefined;
    const trailer = lex.readObject(true);
    return isDict(trailer) ? { trailer, frees } : undefined;
  }

  /** Parses a cross-reference stream object: `/W` field widths, `/Index` ranges, binary entries. */
  private readXrefStream(offset: number): { readonly trailer: PdfDict } | undefined {
    const r = readIndirectObject(this.data, offset, () => undefined);
    if (!r || !(r.obj instanceof PdfStream)) return undefined;
    const s = r.obj;
    const w = s.dict.get("W");
    if (!isArray(w) || w.length < 3) return undefined;
    const widths = [numberOf(w[0]) ?? 0, numberOf(w[1]) ?? 0, numberOf(w[2]) ?? 0];
    // Field widths are small (the spec allows up to 8 bytes in theory; 4 covers every real file)
    if (widths.some((x) => !Number.isInteger(x) || x < 0 || x > 8)) return undefined;
    const rowLen = widths[0]! + widths[1]! + widths[2]!;
    // Rows must have a positive width or the stream holds no entries
    if (rowLen === 0) return undefined;
    const data = decodeStream(s, (o) => o, this.limits.maxStreamBytes).data;
    const size = intOf(s.dict.get("Size")) ?? 0;
    const idx = s.dict.get("Index");
    const ranges: number[] = isArray(idx) ? idx.map((x) => numberOf(x) ?? 0) : [0, size];
    let pos = 0;
    // Each range "first count" consumes `count` rows
    for (let k = 0; k + 1 < ranges.length; k += 2) {
      const first = ranges[k]!, count = ranges[k + 1]!;
      if (!Number.isInteger(first) || !Number.isInteger(count) || first < 0 || count < 0) return undefined;
      for (let i = 0; i < count; i++) {
        if (pos + rowLen > data.length) break;
        const field = (n: number, def: number): number => {
          // Big-endian field of width n; a zero width means the default value
          if (n === 0) return def;
          let v = 0;
          for (let j = 0; j < n; j++) v = v * 256 + data[pos++]!;
          return v;
        };
        const t = field(widths[0]!, 1), f2 = field(widths[1]!, 0), f3 = field(widths[2]!, 0);
        // Types 0 and 1 and 2: free, at an offset, inside an object stream (other types are ignored)
        if (t === 0) this.addEntry(first + i, { t: 0, a: 0, b: 0 });
        else if (t === 1) this.addEntry(first + i, { t: 1, a: f2, b: f3 });
        else if (t === 2) this.addEntry(first + i, { t: 2, a: f2, b: f3 });
      }
    }
    return { trailer: s.dict };
  }

  // ---- repair --------------------------------------------------------------------------------------------

  /**
   * Rebuilds the cross-reference table by scanning for `N G obj` headers (the last definition of a number wins, as
   * for incremental updates) and finds the trailer from `trailer` dictionaries, a cross-reference stream or the catalog.
   * Engine: $PDFCRAFT hayro-syntax xref::fallback / fallback_xref_map.
   */
  private rebuild(): void {
    this.warn("repaired");
    this.rebuilt = true;
    this.xref.clear();
    this.cache.clear();
    this.objStms.clear();
    const d = this.data;
    // 1. Every "obj" keyword preceded by "<digits> <digits>" starts an object
    for (let i = 0; i + 3 <= d.length; i++) {
      if (d[i] !== 0x6f || d[i + 1] !== 0x62 || d[i + 2] !== 0x6a) continue;
      // The keyword must be a whole word: "endobj" has a letter before it
      let j = i - 1;
      if (j < 0 || !isSpace(d[j]!)) continue;
      while (j >= 0 && isSpace(d[j]!)) j--;
      const genEnd = j + 1;
      while (j >= 0 && d[j]! >= 48 && d[j]! <= 57) j--;
      const genStart = j + 1;
      // A header needs generation digits after white space, then another run of digits for the number
      if (genStart === genEnd || j < 0 || !isSpace(d[j]!)) continue;
      while (j >= 0 && isSpace(d[j]!)) j--;
      const numEnd = j + 1;
      while (j >= 0 && d[j]! >= 48 && d[j]! <= 57) j--;
      const numStart = j + 1;
      // The object number is at most ten digits (a longer run is not a header)
      if (numStart === numEnd || numEnd - numStart > 10) continue;
      let num = 0, gen = 0;
      for (let k = numStart; k < numEnd; k++) num = num * 10 + (d[k]! - 48);
      for (let k = genStart; k < genEnd; k++) gen = gen * 10 + (d[k]! - 48);
      if (this.xref.size >= this.limits.maxObjects && !this.xref.has(num)) throw new LimitError("maxObjects", this.xref.size, this.limits.maxObjects);
      this.xref.set(num, { t: 1, a: numStart, b: gen });
    }
    // 2. The trailer: the newest `trailer` dictionary with a /Root, completed from older ones
    const trailer = new Map<string, PdfObj>();
    let at = 0;
    const found: PdfDict[] = [];
    for (let guard = 0; guard < 100_000; guard++) {
      at = indexOfBytes(d, "trailer", at);
      if (at < 0) break;
      const dict = new Lexer(d, at + 7).readObject(true);
      if (isDict(dict)) found.push(dict);
      at += 7;
    }
    for (let i = found.length - 1; i >= 0; i--) for (const [k, v] of found[i]!) if (!trailer.has(k)) trailer.set(k, v);
    this.trailer = trailer;
    // 3. No usable trailer (cross-reference-stream files): take it from an /XRef stream's dictionary, else find the catalog
    if (!trailer.has("Root")) this.trailerFromObjects();
  }

  /** Last-resort trailer: a cross-reference stream dictionary, or an object whose /Type is /Catalog. */
  private trailerFromObjects(): void {
    // Start from what the trailer scan found, then fill the gaps from the objects themselves
    const t = new Map<string, PdfObj>(this.trailer);
    let catalog: number | undefined;
    // Parse objects in file order (bounded); remember /XRef stream keys and the last catalog
    let seen = 0;
    for (const [num, e] of this.xref) {
      if (e.t !== 1 || ++seen > 500_000) continue;
      const r = readIndirectObject(this.data, e.a, () => undefined);
      const dict = r ? dictOf(r.obj) : undefined;
      if (!dict) continue;
      const type = dict.get("Type");
      if (isName(type, "XRef")) for (const k of ["Root", "Encrypt", "ID", "Info"]) { const v = dict.get(k); if (v !== undefined && !t.has(k)) t.set(k, v); }
      if (isName(type, "Catalog")) catalog = num;
    }
    if (!t.has("Root") && catalog !== undefined) t.set("Root", new PdfRef(catalog, 0));
    this.trailer = t;
  }

  /** After a rebuild: lists the objects held in object streams (their entries were not in the scanned table). */
  private registerObjectStreams(): void {
    if (!this.rebuilt) return;
    // Only streams whose dictionary says /Type /ObjStm matter; objects with their own top-level definition keep it
    const streams: number[] = [];
    let seen = 0;
    for (const [num, e] of this.xref) {
      if (e.t !== 1 || ++seen > 500_000) continue;
      const o = this.get(num);
      if (o instanceof PdfStream && isName(o.dict.get("Type"), "ObjStm")) streams.push(num);
    }
    for (const stm of streams) {
      const os = this.objectStream(stm);
      if (!os) continue;
      // Each listed number maps to (stream, index) unless the scan found a top-level object of that number
      os.nums.forEach((n, i) => { if (!this.xref.has(n) && this.xref.size < this.limits.maxObjects) this.xref.set(n, { t: 2, a: stm, b: i }); });
    }
    // The tail of the file (and with it the trailer) may be gone: the catalog is then looked for among the compressed objects
    if (!this.trailer.has("Root")) {
      let seen = 0;
      for (const [num, e] of this.xref) {
        if (e.t !== 2 || ++seen > 200_000) continue;
        const d = this.dict(new PdfRef(num, 0));
        if (d && isName(d.get("Type"), "Catalog")) { this.trailer = new Map([...this.trailer, ["Root", new PdfRef(num, 0)]]); break; }
      }
    }
  }
}

/** True for PDF white space. */
function isSpace(c: number): boolean {
  return c === 32 || c === 10 || c === 13 || c === 9 || c === 12 || c === 0;
}
