// PDF object model (ISO 32000-2 §7.3). Immutable values; PDF `null` is `undefined` (convention §7: no `null`).
// Engine: $PDFCRAFT cos::object (Object, Dict, Stream), hayro-syntax object/*.

/** A name object (`/Type`): the text without the slash, `#xx` escapes already decoded. */
export class PdfName {
  constructor(readonly name: string) {}
}

/** An indirect reference (`12 0 R`). */
export class PdfRef {
  constructor(readonly num: number, readonly gen: number) {}
}

/** A string object: raw bytes (PDFDocEncoding, UTF-16BE or binary; the reader decides). */
export class PdfString {
  constructor(readonly bytes: Uint8Array) {}
}

/** A bare keyword: content-stream operators and the structural words `obj`, `endobj`, `stream`… */
export class PdfKeyword {
  constructor(readonly word: string) {}
}

/** A dictionary: names (without slash) to objects, in file order. */
export type PdfDict = ReadonlyMap<string, PdfObj>;

/** A stream: its dictionary and its still-encoded bytes (decrypted already when the file is encrypted). */
export class PdfStream {
  constructor(readonly dict: PdfDict, readonly raw: Uint8Array, readonly num: number, readonly gen: number) {}
}

/** Any PDF object. `undefined` is `null`; arrays and dictionaries are read-only views. */
export type PdfObj = number | boolean | PdfName | PdfString | PdfRef | PdfStream | PdfKeyword | readonly PdfObj[] | PdfDict | undefined;

/** True for a dictionary (not a stream, array or other object). */
export function isDict(o: PdfObj): o is PdfDict {
  return o instanceof Map;
}

/** True for an array. */
export function isArray(o: PdfObj): o is readonly PdfObj[] {
  return Array.isArray(o);
}

/** True for a name, optionally a specific one. */
export function isName(o: PdfObj, name?: string): o is PdfName {
  return o instanceof PdfName && (name === undefined || o.name === name);
}

/** The dictionary of a dictionary or of a stream; undefined for anything else. */
export function dictOf(o: PdfObj): PdfDict | undefined {
  if (o instanceof PdfStream) return o.dict;
  return isDict(o) ? o : undefined;
}

/** A finite number, or undefined. */
export function numberOf(o: PdfObj): number | undefined {
  return typeof o === "number" && Number.isFinite(o) ? o : undefined;
}

/** The text of a name object, or undefined. */
export function nameOf(o: PdfObj): string | undefined {
  return o instanceof PdfName ? o.name : undefined;
}

/** Decodes a string object as a PDF text string: UTF-16BE (BOM FE FF), UTF-8 (BOM EF BB BF) or PDFDocEncoding. */
export function textOf(s: PdfString): string {
  const b = s.bytes;
  // UTF-16BE with a byte-order mark: two bytes per unit (a lone trailing byte is dropped)
  if (b.length >= 2 && b[0] === 0xfe && b[1] === 0xff) {
    let out = "";
    for (let i = 2; i + 1 < b.length; i += 2) out += String.fromCharCode((b[i]! << 8) | b[i + 1]!);
    return out;
  }
  // UTF-16LE with a byte-order mark (not in the spec, but written by some tools)
  if (b.length >= 2 && b[0] === 0xff && b[1] === 0xfe) {
    let out = "";
    for (let i = 2; i + 1 < b.length; i += 2) out += String.fromCharCode(b[i]! | (b[i + 1]! << 8));
    return out;
  }
  // UTF-8 with a byte-order mark (PDF 2.0)
  if (b.length >= 3 && b[0] === 0xef && b[1] === 0xbb && b[2] === 0xbf) return new TextDecoder("utf-8").decode(b.subarray(3));
  // Otherwise PDFDocEncoding: Latin-1 except 0x18..0x1f and 0x80..0xa0, which hold typographic punctuation
  let out = "";
  for (let i = 0; i < b.length; i++) out += String.fromCharCode(PDF_DOC[b[i]!] ?? b[i]!);
  return out;
}

/** PDFDocEncoding code units that differ from Latin-1 (ISO 32000-2 Annex D.2). */
const PDF_DOC: Readonly<Record<number, number>> = {
  0x18: 0x2d8, 0x19: 0x2c7, 0x1a: 0x2c6, 0x1b: 0x2d9, 0x1c: 0x2dd, 0x1d: 0x2db, 0x1e: 0x2da, 0x1f: 0x2dc,
  0x80: 0x2022, 0x81: 0x2020, 0x82: 0x2021, 0x83: 0x2026, 0x84: 0x2014, 0x85: 0x2013, 0x86: 0x192, 0x87: 0x2044,
  0x88: 0x2039, 0x89: 0x203a, 0x8a: 0x2212, 0x8b: 0x2030, 0x8c: 0x201e, 0x8d: 0x201c, 0x8e: 0x201d, 0x8f: 0x2018,
  0x90: 0x2019, 0x91: 0x201a, 0x92: 0x2122, 0x93: 0xfb01, 0x94: 0xfb02, 0x95: 0x141, 0x96: 0x152, 0x97: 0x160,
  0x98: 0x178, 0x99: 0x17d, 0x9a: 0x131, 0x9b: 0x142, 0x9c: 0x153, 0x9d: 0x161, 0x9e: 0x17e, 0xa0: 0x20ac,
};
