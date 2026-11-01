// First-pass routing by content. The engine's own sniff stays authoritative.
// Mirrors the signature table idea of craft-anything `target.rs::sniff` and the engines' open dispatch.

import type { DocumentKind } from "../domain/models.js";

export type Container = "zip" | "ole" | "rtf" | "text" | "unknown";

export interface Detection {
  container: Container;
  kind?: DocumentKind;
  /** Old binary format (.doc/.xls/.ppt) in an OLE container. */
  legacy: boolean;
  /** OLE container holding an encrypted OOXML package. */
  encrypted: boolean;
  /** Extension disagrees with the content (the content wins). */
  extensionMismatch: boolean;
}

const EXT_KIND: Record<string, DocumentKind> = {
  docx: "word", docm: "word", dotx: "word", dotm: "word", doc: "word", dot: "word", rtf: "word",
  xlsx: "sheet", xlsm: "sheet", xltx: "sheet", xltm: "sheet", xls: "sheet", xlsb: "sheet", csv: "sheet", tsv: "sheet", ods: "sheet",
  pptx: "slides", pptm: "slides", ppsx: "slides", potx: "slides", potm: "slides", ppt: "slides", pps: "slides",
};

export function kindFromExtension(name: string): DocumentKind | undefined {
  const dot = name.lastIndexOf(".");
  if (dot < 0) return undefined;
  return EXT_KIND[name.slice(dot + 1).toLowerCase()];
}

const u16 = (b: Uint8Array, o: number) => (b[o] ?? 0) | ((b[o + 1] ?? 0) << 8);
const u32 = (b: Uint8Array, o: number) => (u16(b, o) | (u16(b, o + 2) << 16)) >>> 0;

/** Entry names from the ZIP central directory, or undefined if no valid directory is found. */
export function listZipNames(bytes: Uint8Array, maxEntries = 100_000): string[] | undefined {
  // The end-of-central-directory record sits within the last 64 KiB + 22 bytes (ZIP comment is at most 65535)
  const min = Math.max(0, bytes.length - 22 - 65535);
  let eocd = -1;
  // Scan backwards for the EOCD signature "PK\x05\x06" (the last match is the real one)
  for (let i = bytes.length - 22; i >= min; i--) {
    if (u32(bytes, i) === 0x06054b50) { eocd = i; break; }
  }
  // Not a ZIP (or truncated): no directory to read
  if (eocd < 0) return undefined;
  // Entry count and the central directory offset come from fixed EOCD fields
  const count = u16(bytes, eocd + 10);
  let p = u32(bytes, eocd + 16);
  const names: string[] = [];
  const dec = new TextDecoder();
  // Walk the central directory: fixed 46-byte header + name + extra + comment per entry
  for (let n = 0; n < count && n < maxEntries; n++) {
    // A bad signature or truncated directory ends the walk; keep whatever names were read
    if (p + 46 > bytes.length || u32(bytes, p) !== 0x02014b50) return names.length ? names : undefined;
    const nl = u16(bytes, p + 28), el = u16(bytes, p + 30), cl = u16(bytes, p + 32);
    if (p + 46 + nl > bytes.length) return undefined;
    names.push(dec.decode(bytes.subarray(p + 46, p + 46 + nl)));
    p += 46 + nl + el + cl;
  }
  return names;
}

function kindFromNames(names: string[]): DocumentKind | undefined {
  // Case-insensitive match on the part names that define each Office format
  const set = new Set(names.map((n) => n.toLowerCase()));
  // Main-part names are the strongest evidence of the format
  if (set.has("word/document.xml")) return "word";
  if (set.has("xl/workbook.xml")) return "sheet";
  if (set.has("ppt/presentation.xml")) return "slides";
  // Fallback: a package whose main part is missing but still has format folders
  for (const n of set) {
    if (n.startsWith("word/")) return "word";
    if (n.startsWith("xl/")) return "sheet";
    if (n.startsWith("ppt/")) return "slides";
  }
  return undefined;
}

const OLE_SIG = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

function containsUtf16(bytes: Uint8Array, text: string): boolean {
  // Build the UTF-16LE form of the text: OLE stream names are stored as UTF-16
  const pat = new Uint8Array(text.length * 2);
  for (let i = 0; i < text.length; i++) pat[i * 2] = text.charCodeAt(i);
  const first = pat[0] ?? 0;
  // Naive substring search is fine: the buffer is scanned once per open
  outer: for (let i = 0; i + pat.length <= bytes.length; i++) {
    if (bytes[i] !== first) continue;
    for (let j = 1; j < pat.length; j++) if (bytes[i + j] !== pat[j]) continue outer;
    return true;
  }
  return false;
}

export function detect(bytes: Uint8Array, name: string): Detection {
  // The extension is only a hint; content decides below
  const extKind = kindFromExtension(name);
  const res = (d: Partial<Detection> & { container: Container }): Detection => ({
    legacy: false, encrypted: false, extensionMismatch: false, ...d,
  });
  // "PK" -> ZIP container (all modern Office formats)
  if (bytes.length >= 4 && bytes[0] === 0x50 && bytes[1] === 0x4b) {
    const names = listZipNames(bytes);
    const kind = names ? kindFromNames(names) : undefined;
    return res({ container: "zip", kind, extensionMismatch: !!kind && !!extKind && kind !== extKind });
  }
  // OLE signature -> legacy binary format OR an encrypted OOXML package
  if (bytes.length >= 8 && OLE_SIG.every((v, i) => bytes[i] === v)) {
    // Encrypted OOXML files hide the real package in an "EncryptedPackage" stream
    const encrypted = containsUtf16(bytes, "EncryptedPackage");
    return res({ container: "ole", kind: extKind, legacy: !encrypted, encrypted });
  }
  // RTF is plain text starting with "{\rtf"
  const head = new TextDecoder("latin1").decode(bytes.subarray(0, 8));
  if (head.startsWith("{\\rtf")) return res({ container: "rtf", kind: "word", legacy: true });
  if (extKind === "sheet" && /\.(csv|tsv)$/i.test(name)) return res({ container: "text", kind: "sheet" });
  return res({ container: "unknown", kind: undefined });
}
