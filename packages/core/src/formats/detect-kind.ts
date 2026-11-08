// First-pass routing by content (architect §7.1 step 3). The engine's own `detect` stays authoritative.
// Engine: $CRAFT_ANYTHING engine/src/target.rs::sniff (signature table), $WORDCRAFT engine/io.rs open_by_content,
// $GRIDCRAFT xlsx::sniff, $DECKCRAFT pptx::sniff.

import type { DocumentKind } from "../domain/models.js";
import { formatForExtension } from "./support.js";
import { listZipNames, readStoredEntry } from "./zip-directory.js";

/** The container family of the bytes. */
export type Container = "zip" | "ole" | "pdf" | "rtf" | "html" | "json" | "gzip" | "fig" | "text" | "unknown";

/** Result of the routing sniff. */
export interface Detection {
  readonly container: Container;
  readonly kind?: DocumentKind;
  /** Format id when known ("docx", "xls", "odt", "csv"…). */
  readonly format?: string;
  /** OLE container holding an encrypted OOXML package (needs a password). */
  readonly encrypted: boolean;
  /** The extension names a different kind than the content (the content wins). */
  readonly extensionMismatch: boolean;
}

/** OLE compound-file signature. */
const OLE_SIG = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1] as const;

/** How far into the file a PDF header may sit (the PDF reference tells readers to accept junk before it). */
const PDF_HEADER_WINDOW = 1024;

/** Offset of "%PDF-" followed by a digit within the first KiB, or -1. Engine: $PDFCRAFT hayro-syntax pdf::find_version. */
function findPdfHeader(bytes: Uint8Array): number {
  // A file shorter than the header cannot hold one; longer files are searched only in the first KiB
  const end = Math.min(bytes.length - 5, PDF_HEADER_WINDOW);
  // Scan for "%PDF-d" (0x25 0x50 0x44 0x46 0x2d + an ASCII digit); stops at the first match
  for (let i = 0; i < end; i++) {
    if (bytes[i] === 0x25 && bytes[i + 1] === 0x50 && bytes[i + 2] === 0x44 && bytes[i + 3] === 0x46 && bytes[i + 4] === 0x2d) {
      const v = bytes[i + 5] ?? 0;
      if (v >= 0x30 && v <= 0x39) return i;
    }
  }
  return -1;
}

/** How far into a JSON file the VectorCraft header (`"format": "vectorcraft"`) is looked for. Engine: $VECTORCRAFT format::sniff. */
const VECTOR_HEADER_WINDOW = 4096;

/** The `"format": "vectorcraft"` (or the old `"drawcraft"`) member of a VectorCraft file's header. */
const VECTOR_FORMAT = /"format"\s*:\s*"(?:vectorcraft|drawcraft)"/;

/** True when the first bytes are the JSON header of a VectorCraft document (plain, not compressed). */
function isVectorJson(bytes: Uint8Array): boolean {
  // 1. The header is the first member of the object, so a window of a few KiB is enough
  const head = new TextDecoder("latin1").decode(bytes.subarray(0, VECTOR_HEADER_WINDOW)).replace(/^\uFEFF|^\xEF\xBB\xBF/, "").trimStart();
  // 2. A JSON object that names the format
  return head.startsWith("{") && VECTOR_FORMAT.test(head);
}

/** The `"format": "figcraft"` member of a FigCraft `document.json` header. */
const DESIGN_FORMAT = /"format"\s*:\s*"figcraft"/;

/** True when the first bytes are the JSON header of a FigCraft document (a bare `document.json`). */
function isDesignJson(bytes: Uint8Array): boolean {
  // A window of a few KiB holds the header; the object must start with a brace
  const head = new TextDecoder("latin1").decode(bytes.subarray(0, VECTOR_HEADER_WINDOW)).replace(/^\uFEFF|^\xEF\xBB\xBF/, "").trimStart();
  return head.startsWith("{") && DESIGN_FORMAT.test(head);
}

/** True when `bytes` contains `text` encoded as UTF-16LE (OLE directory entry names). */
function containsUtf16(bytes: Uint8Array, text: string): boolean {
  // Build the UTF-16LE pattern once
  const pat = new Uint8Array(text.length * 2);
  for (let i = 0; i < text.length; i++) pat[i * 2] = text.charCodeAt(i);
  const first = pat[0] ?? 0;
  // Naive scan is fine: done once per open, and stops at the first match
  outer: for (let i = 0; i + pat.length <= bytes.length; i++) {
    if (bytes[i] !== first) continue;
    for (let j = 1; j < pat.length; j++) if (bytes[i + j] !== pat[j]) continue outer;
    return true;
  }
  return false;
}

/** Kind and format from ZIP part names (OOXML and ODF). */
function fromZip(bytes: Uint8Array, names: readonly string[]): { kind?: DocumentKind; format?: string } {
  const set = new Set(names.map((n) => n.toLowerCase()));
  // OOXML main parts are the strongest evidence
  if (set.has("word/document.xml")) return { kind: "word", format: "docx" };
  if (set.has("xl/workbook.xml")) return { kind: "sheet", format: "xlsx" };
  if (set.has("xl/workbook.bin")) return { kind: "sheet", format: "xlsb" };
  if (set.has("ppt/presentation.xml")) return { kind: "slides", format: "pptx" };
  // ODF: the stored `mimetype` entry names the document type
  const mime = readStoredEntry(bytes, "mimetype");
  const mt = mime ? new TextDecoder("latin1").decode(mime) : "";
  if (mt.endsWith("opendocument.text") || mt.endsWith("opendocument.text-template")) return { kind: "word", format: "odt" };
  if (mt.endsWith("opendocument.spreadsheet") || mt.endsWith("opendocument.spreadsheet-template")) return { kind: "sheet", format: "ods" };
  if (mt.endsWith("opendocument.presentation")) return { kind: "slides", format: "odp" };
  // FigCraft: a zip whose root holds `document.json` (OOXML and ODF never have one)
  if (set.has("document.json")) return { kind: "design", format: "figcraft" };
  // Figma: a zip whose root holds `canvas.fig` (the editor's binary document) and no `document.json`
  if (set.has("canvas.fig")) return { kind: "design", format: "fig" };
  // Damaged packages that still carry the format folders
  for (const n of set) {
    if (n.startsWith("word/")) return { kind: "word", format: "docx" };
    if (n.startsWith("xl/")) return { kind: "sheet", format: "xlsx" };
    if (n.startsWith("ppt/")) return { kind: "slides", format: "pptx" };
  }
  return {};
}

/** Kind and format of an OLE file from its stream names. */
function fromOle(bytes: Uint8Array): { kind?: DocumentKind; format?: string; encrypted: boolean } {
  // Encrypted OOXML hides the real package in an "EncryptedPackage" stream
  if (containsUtf16(bytes, "EncryptedPackage")) return { encrypted: true };
  // Legacy binaries are named by their main stream
  if (containsUtf16(bytes, "WordDocument")) return { kind: "word", format: "doc", encrypted: false };
  if (containsUtf16(bytes, "Workbook") || containsUtf16(bytes, "Book")) return { kind: "sheet", format: "xls", encrypted: false };
  if (containsUtf16(bytes, "PowerPoint Document")) return { kind: "slides", format: "ppt", encrypted: false };
  return { encrypted: false };
}

/** Routes bytes to a kind. `bytes` should be the whole file (ZIP directories sit at the end). */
export function detectKind(bytes: Uint8Array, name: string): Detection {
  // The extension is only a hint; the content decides below
  const ext = formatForExtension(name);
  const result = (container: Container, kind: DocumentKind | undefined, format: string | undefined, encrypted = false): Detection => {
    // Extension mismatch: the content kind disagrees with what the extension claims
    const d: { -readonly [K in keyof Detection]: Detection[K] } = { container, encrypted, extensionMismatch: !!kind && !!ext && ext.kind !== kind };
    if (kind) d.kind = kind;
    if (format) d.format = format;
    return d;
  };
  // 1. "PK" → ZIP container: OOXML or ODF
  if (bytes.length >= 4 && bytes[0] === 0x50 && bytes[1] === 0x4b) {
    const names = listZipNames(bytes);
    const z = names ? fromZip(bytes, names) : {};
    // A zip named for FigCraft whose directory cannot be read is a damaged archive: the reader says so
    if (!z.kind && ext?.kind === "design") return result("zip", "design", "figcraft");
    return result("zip", z.kind, z.format);
  }
  // 1b. A bare Figma canvas (what the clipboard carries) or a FigJam one: the magic is `fig-`; the reader tells a design from a whiteboard
  if (bytes.length >= 12 && bytes[0] === 0x66 && bytes[1] === 0x69 && bytes[2] === 0x67 && bytes[3] === 0x2d) return result("fig", "design", "fig");
  // 2. OLE signature → legacy binary or encrypted OOXML; the encrypted kind comes from the extension
  if (bytes.length >= 8 && OLE_SIG.every((v, i) => bytes[i] === v)) {
    const o = fromOle(bytes);
    if (o.encrypted) return result("ole", ext?.kind, ext?.format, true);
    return result("ole", o.kind ?? ext?.kind, o.format ?? ext?.format);
  }
  // 3. PDF: the header sits at offset 0, or later only when the extension also says PDF (junk before the header)
  const pdfAt = findPdfHeader(bytes);
  if (pdfAt === 0 || (pdfAt > 0 && ext?.format === "pdf")) return result("pdf", "pdf", "pdf");
  // 3b. VectorCraft: JSON naming its format (content wins), or gzip when the extension says VectorCraft (the JSON is inside)
  if (isVectorJson(bytes)) return result("json", "vector", "vectorcraft");
  if (isDesignJson(bytes)) return result("json", "design", "figcraft");
  if (bytes.length >= 2 && bytes[0] === 0x1f && bytes[1] === 0x8b && ext?.kind === "vector") return result("gzip", "vector", "vectorcraft");
  // A file named for VectorCraft that starts like JSON but lacks a readable header is damaged, not foreign: the reader says so
  if ((ext?.kind === "vector" || ext?.kind === "design") && /^(?:\uFEFF|\xEF\xBB\xBF)?\s*[{[]/.test(new TextDecoder("latin1").decode(bytes.subarray(0, 64)))) return result("json", ext.kind, ext.format);
  // 4. Text-based formats: look at the first bytes only
  const head = new TextDecoder("latin1").decode(bytes.subarray(0, 512)).replace(/^\uFEFF|^\xEF\xBB\xBF/, "").trimStart().toLowerCase();
  if (head.startsWith("{\\rtf")) return result("rtf", "word", "rtf");
  if (head.startsWith("<!doctype html") || head.startsWith("<html")) return result("html", "word", "html");
  // 5. Plain text: trust the extension (csv/tsv → sheet, md/txt → word) when the bytes have no NULs
  if (ext && (ext.format === "csv" || ext.format === "tsv" || ext.format === "md" || ext.format === "txt") && !bytes.subarray(0, 4096).includes(0)) {
    return result("text", ext.kind, ext.format);
  }
  return result("unknown", undefined, undefined);
}
