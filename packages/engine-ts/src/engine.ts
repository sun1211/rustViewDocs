// TsDocumentEngine: the DocumentEngine contract implemented in TypeScript (ADR 0018).
// Engine: open dispatch of $WORDCRAFT engine/io.rs, $GRIDCRAFT engine/io.rs open_bytes_with, $DECKCRAFT pptx::import_checked.

import {
  CancelledError, CorruptDocumentError, ENGINE_API_VERSION, LimitError, UnsupportedFormatError, ViewDocsError, detectKind,
  type DocumentEngine, type EngineCapabilities, type EngineDetection, type EngineDocument, type EngineOpenRequest, type FontFile,
} from "@viewdocs/core";
import { decryptOoxml } from "./crypto/ooxml-decrypt.js";
import { FontDb } from "./fonts/font-db.js";
import { parseCfb } from "./package/cfb.js";
import { OpcPackage } from "./package/opc.js";
import { PictureCache } from "./image/picture-cache.js";
import { DEFAULT_PICTURE_BYTES, ImageCache } from "./scene/render-scene.js";
import { openPdf } from "./pdf/open.js";
import { openVector } from "./vector/open.js";
import { openDesign } from "./design/open.js";
import { openSheetFormat } from "./sheet/open.js";
import { createSlidesHandle } from "./slides/handle.js";
import { readPptx } from "./slides/deck.js";
import { openWordFormat } from "./word/open.js";

/** What this engine reads (architect §9.1, ADR 0018). */
export const TS_CAPABILITIES: EngineCapabilities = {
  word: { formats: ["docx", "doc", "rtf", "odt", "html", "md", "txt"], password: true, legacy: ["doc"], recalc: false },
  sheet: { formats: ["xlsx", "xlsb", "xls", "ods", "csv", "tsv"], password: true, legacy: ["xls"], recalc: true },
  slides: { formats: ["pptx"], password: true, legacy: [], recalc: false },
  pdf: { formats: ["pdf"], password: true, legacy: [], recalc: false },
  vector: { formats: ["vectorcraft", "drawcraft"], password: false, legacy: [], recalc: false },
  design: { formats: ["figcraft", "fig"], password: false, legacy: [], recalc: false },
};

/** The TypeScript engine adapter. One instance holds the registered fonts (no module state). */
export class TsDocumentEngine implements DocumentEngine {
  readonly engineApiVersion = ENGINE_API_VERSION;
  readonly capabilities = TS_CAPABILITIES;
  private readonly fonts = new FontDb();
  /** The pictures of every open document, in one byte budget. Each document gets its own view of it (`ImageCache`) so closing frees its share. */
  private readonly pictures: PictureCache;
  /** Whether JPEGs drawn small are decoded at reduced size (N-6b). */
  private readonly reducedJpeg: boolean;
  /** The packages of the open Word, sheet and slide documents: their kept media bytes are dropped with the pictures. */
  private readonly packages = new Set<OpcPackage>();

  /** @param options the picture budget (bytes of decoded and reduced pictures kept; default 256 MiB, the desktop profile) */
  constructor(options: TsEngineOptions = {}) {
    this.pictures = new PictureCache(options.decodedImageBytes ?? DEFAULT_PICTURE_BYTES);
    this.reducedJpeg = options.reducedJpeg !== false;
  }

  /** Bytes of inflated media parts the open packages keep now: a probe for tests and the soak run. */
  get mediaBytes(): number {
    // The sum over the packages of the documents still open
    let sum = 0;
    for (const pkg of this.packages) sum += pkg.mediaBytes;
    return sum;
  }

  /** Bytes of pictures the engine holds now (decoded pictures, reduced copies, PDF images): a probe for tests and the soak run. */
  get pictureBytes(): number { return this.pictures.bytes; }

  /**
   * Drops the decoded pictures and the media bytes the open packages kept (the host calls this when the app is hidden, idle or
   * suspended); open documents read and decode them again when drawn.
   */
  releaseMemory(): void {
    // 1. Decoded pictures and reduced copies, in the shared budget
    this.pictures.clear();
    // 2. The inflated media parts of each open package (read from the ZIP again on the next use)
    for (const pkg of this.packages) pkg.releaseMedia();
  }

  /** Content sniff; encrypted packages report the kind from the extension. */
  async detect(head: Uint8Array, name: string): Promise<EngineDetection | undefined> {
    const d = detectKind(head, name);
    if (!d.kind || !d.format) return undefined;
    // Formats this engine cannot read are not "detected" as openable
    if (!this.capabilities[d.kind].formats.includes(d.format)) return undefined;
    return { kind: d.kind, format: d.format, encrypted: d.encrypted };
  }

  /** Registers fonts (idempotent per id). */
  async registerFonts(fonts: readonly FontFile[]): Promise<void> {
    this.fonts.add(fonts);
  }

  /** Opens bytes; every unexpected failure becomes a typed error (hostile input must not crash the host). */
  async open(req: EngineOpenRequest, signal?: AbortSignal): Promise<EngineDocument> {
    if (signal?.aborted) throw new CancelledError();
    // 1. Size check before any parsing
    if (req.bytes.length > req.limits.maxFileBytes) throw new LimitError("maxFileBytes", req.bytes.length, req.limits.maxFileBytes);
    try {
      return this.dispatch(req.bytes, req, false);
    } catch (e) {
      if (e instanceof ViewDocsError) throw e;
      // A RangeError/TypeError from malformed structure is a damaged file, not an engine crash
      throw new CorruptDocumentError("unexpected structure", { cause: e });
    }
  }

  /** Routes by content to the reader of the detected format. */
  private dispatch(bytes: Uint8Array, req: EngineOpenRequest, encrypted: boolean): EngineDocument {
    // Detect from content; deps are shared by every reader
    const d = detectKind(bytes, req.name);
    // This document's view of the shared picture cache: its pictures are given back when it closes
    const images = new ImageCache(undefined, this.pictures, this.reducedJpeg);
    const deps = { fonts: this.fonts, images, limits: req.limits, encrypted, password: req.password };
    // 2. OLE: an encrypted OOXML package (decrypt, then route the inner ZIP) or a legacy binary
    if (d.container === "ole") {
      const cf = parseCfb(bytes, req.limits.maxPartBytes);
      if (d.encrypted) {
        if (encrypted) throw new CorruptDocumentError("nested encryption");
        const plain = decryptOoxml(cf, req.password, req.limits.maxTotalBytes);
        return this.dispatch(plain, { ...req, name: req.name }, true);
      }
      if (d.format === "doc") return openWordFormat("doc", bytes, deps, cf);
      if (d.format === "xls") return openSheetFormat("xls", bytes, deps, cf);
      throw new UnsupportedFormatError(d.format ?? "ole", true);
    }
    // 3a. PDF: its own container, read by the PDF engine (it decrypts with the password itself)
    if (d.container === "pdf") return openPdf(bytes, { fonts: this.fonts, limits: req.limits, password: req.password, pictures: images, reducedJpeg: this.reducedJpeg });
    // 3b. VectorCraft: JSON (or gzip of it), its own reader
    if (d.container === "json" || d.container === "gzip" || d.container === "fig") return d.kind === "design" ? openDesign(bytes, { fonts: this.fonts, limits: req.limits, pictures: images }) : openVector(bytes, { fonts: this.fonts, limits: req.limits, pictures: images });
    // 3. Text formats need no container
    if (d.container === "rtf" || d.container === "html") return openWordFormat(d.container, bytes, deps);
    if (d.container === "text") {
      if (d.format === "csv" || d.format === "tsv") return openSheetFormat(d.format, bytes, deps);
      if (d.format === "md" || d.format === "txt") return openWordFormat(d.format, bytes, deps);
    }
    // 4. ZIP packages: OOXML and ODF
    if (d.container !== "zip" || !d.kind || !d.format) throw new UnsupportedFormatError(d.container === "zip" ? "zip" : d.format ?? "unknown");
    // A design archive is read whole at open; the other packages stay with their document and are tracked for `releaseMemory`
    if (d.kind === "design") return openDesign(bytes, { fonts: this.fonts, limits: req.limits, pictures: images });
    const pkg = new OpcPackage(bytes, req.limits);
    switch (d.kind) {
      case "word": return this.tracked(openWordFormat(d.format, bytes, deps, undefined, pkg), pkg);
      case "sheet": return this.tracked(openSheetFormat(d.format, bytes, deps, undefined, pkg), pkg);
      case "slides":
        if (d.format !== "pptx") throw new UnsupportedFormatError(d.format);
        return this.tracked(createSlidesHandle(readPptx(pkg), deps), pkg);
      // PDF and vector documents never reach the ZIP branch: their containers were handled above
      case "pdf": case "vector": throw new UnsupportedFormatError(d.format);
    }
  }

  /** Tracks an opened document's package until the document is disposed (a failed open never gets here, so nothing is left behind). */
  private tracked<D extends EngineDocument>(doc: D, pkg: OpcPackage): D {
    // 1. While the document is open, `releaseMemory` reaches its package
    this.packages.add(pkg);
    // 2. Disposing the document forgets the package, then closes the document as before
    const dispose = doc.dispose.bind(doc);
    doc.dispose = (): void => { this.packages.delete(pkg); dispose(); };
    return doc;
  }
}

/** Options of the engine. */
export interface TsEngineOptions {
  /** Byte budget of decoded and reduced pictures kept while drawing (`OpenLimits.maxDecodedImageBytes` of the host's profile). */
  readonly decodedImageBytes?: number;
  /**
   * Whether JPEGs drawn at half size or less are decoded at 1/2, 1/4 or 1/8 of their size (default yes; performance round 3, N-6b).
   * Off, every JPEG is decoded in full and reduced after, which is what the tests compare against.
   */
  readonly reducedJpeg?: boolean;
}

/** Creates a fresh engine. */
export function createTsEngine(options: TsEngineOptions = {}): TsDocumentEngine {
  return new TsDocumentEngine(options);
}
