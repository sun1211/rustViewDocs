// The container of a Figma `.fig` file: a zip holding `canvas.fig` (the document), `meta.json`, a thumbnail and `images/<hash>` members, or the bare canvas.
// `canvas.fig` is an 8-byte `fig-...` magic, a little-endian u32 version and length-prefixed chunks, each compressed with zstd or raw deflate: a binary
// schema in the kiwi format, then a message written with it. Chunks are inflated within a size cap; nothing is fetched or executed.
// Engine: $FIGCRAFT format (fig: Archive::open, chunks, inflate_within, MAX_CANVAS / MAX_CHUNK / MAX_SCHEMA).

import { CorruptDocumentError, LimitError, UnsupportedFormatError, type OpenLimits } from "@viewdocs/core";
import { Decompress as ZstdDecompress } from "fzstd";
import { Inflate, Unzlib } from "fflate";
import { OpcPackage } from "../../package/opc.js";
import { isRec, str } from "../../vector/model.js";
import { decodeMessage, decodeSchema, valueBudget, type KeepField, type KObject } from "./kiwi.js";

/** The magic of a design document; a FigJam whiteboard has `fig-jam.` and is not a design. */
const FIG_MAGIC = "fig-";
const JAM_MAGIC = "fig-jam.";
/** Most chunks read from a canvas, and the largest a schema may inflate to (Figma's own is well under 1 MB). */
const MAX_CHUNKS = 16;
const MAX_SCHEMA = 16 * 1024 * 1024;
/** Longest image hash an `images/` member is looked up by (128 hex digits). */
const MAX_HASH = 128;

/** What a `.fig` file holds. */
export interface FigFile {
  /** The document name from `meta.json`, when it has one. */
  readonly name: string | undefined;
  /** The decoded message (`nodeChanges`, `blobs`, ...), with the fields `keep` dropped left out. */
  readonly message: KObject;
  /** Image bytes by hash (lowercase hex), from the archive's `images/` members. */
  readonly image: (hash: string) => Uint8Array | undefined;
}

/** True when the bytes look like a `.fig` file: a bare canvas or a zip. */
export function startsLikeFig(bytes: Uint8Array): boolean {
  // The `fig-` magic of a canvas, or the `PK` of an archive (whether it holds a canvas is for `readFigFile`)
  return startsWith(bytes, FIG_MAGIC) || (bytes.length >= 4 && bytes[0] === 0x50 && bytes[1] === 0x4b);
}

/** True when the bytes are a bare canvas (what the clipboard carries): they begin with the `fig-` magic. */
export function isBareCanvas(bytes: Uint8Array): boolean {
  return startsWith(bytes, FIG_MAGIC);
}

/** True when the bytes are an archive that holds `canvas.fig`. */
export function zipHasCanvas(bytes: Uint8Array, limits: OpenLimits): boolean {
  // A zip that cannot be read is not a figure file; one that can must list the canvas
  try { return new OpcPackage(bytes, limits).has("canvas.fig"); } catch { return false; }
}

/** True when `bytes` begin with the ASCII `text`. */
function startsWith(bytes: Uint8Array, text: string): boolean {
  // Compare byte by byte
  if (bytes.length < text.length) return false;
  for (let i = 0; i < text.length; i++) if (bytes[i] !== text.charCodeAt(i)) return false;
  return true;
}

/** Inflates one chunk (zstd by its magic number, else raw deflate, else zlib), refusing one that unpacks to more than `max` bytes. */
export function inflateWithin(data: Uint8Array, max: number): Uint8Array {
  // The pieces the decoder hands out; their total is checked against the cap as it grows
  const parts: Uint8Array[] = [];
  let total = 0;
  // Every piece the decoder produces counts against the cap, so a bomb stops early
  const sink = (chunk: Uint8Array): void => {
    total += chunk.length;
    if (total > max) throw new LimitError("maxPartBytes", total, max);
    parts.push(chunk);
  };
  if (data.length >= 4 && data[0] === 0x28 && data[1] === 0xb5 && data[2] === 0x2f && data[3] === 0xfd) {
    // zstd
    try {
      const z = new ZstdDecompress((chunk) => sink(chunk));
      z.push(data, true);
    } catch (e) {
      if (e instanceof LimitError) throw e;
      throw new CorruptDocumentError("damaged zstd chunk", { cause: e });
    }
  } else {
    // Raw deflate first, zlib when that does not decode
    try {
      const inf = new Inflate((chunk) => sink(chunk));
      inf.push(data, true);
    } catch (e) {
      if (e instanceof LimitError) throw e;
      parts.length = 0;
      total = 0;
      try {
        const z = new Unzlib((chunk) => sink(chunk));
        z.push(data, true);
      } catch (e2) {
        if (e2 instanceof LimitError) throw e2;
        throw new CorruptDocumentError("damaged deflate chunk", { cause: e2 });
      }
    }
  }
  // One buffer from the pieces
  if (parts.length === 1 && parts[0]) return parts[0];
  const out = new Uint8Array(total);
  let p = 0;
  for (const c of parts) { out.set(c, p); p += c.length; }
  return out;
}

/** The length-prefixed chunks after the 12-byte header of a canvas. */
function chunksOf(canvas: Uint8Array): Uint8Array[] {
  // A header, then (u32 length, bytes) pairs up to the end or the chunk cap
  if (canvas.length < 12 || !startsWith(canvas, FIG_MAGIC)) throw new CorruptDocumentError("canvas.fig has no header");
  const view = new DataView(canvas.buffer, canvas.byteOffset, canvas.byteLength);
  // The chunks found so far (at most MAX_CHUNKS are read)
  const out: Uint8Array[] = [];
  let pos = 12;
  while (pos < canvas.length && out.length < MAX_CHUNKS) {
    if (pos + 4 > canvas.length) throw new CorruptDocumentError("truncated chunk");
    const len = view.getUint32(pos, true);
    const start = pos + 4;
    const end = start + len;
    if (end > canvas.length) throw new CorruptDocumentError("truncated chunk");
    out.push(canvas.subarray(start, end));
    pos = end;
  }
  return out;
}

/** Reads a `.fig` file into its decoded message; `keep` drops message fields that are not needed. Throws typed errors only. */
export function readFigFile(bytes: Uint8Array, limits: OpenLimits, keep?: KeepField): FigFile {
  // 1. The canvas: the whole input when it is bare, else the archive's `canvas.fig` and the name in `meta.json`
  let canvas: Uint8Array = bytes;
  let pkg: OpcPackage | undefined;
  let name: string | undefined;
  if (!startsWith(bytes, FIG_MAGIC)) {
    pkg = new OpcPackage(bytes, limits);
    const c = pkg.bytes("canvas.fig");
    if (!c) throw new CorruptDocumentError("no canvas.fig");
    canvas = c;
    try {
      const meta: unknown = JSON.parse(pkg.text("meta.json") ?? "");
      const n = isRec(meta) ? str(meta["file_name"], "").trim() : "";
      if (n) name = n;
    } catch { name = undefined; }
  }
  // 2. A whiteboard is another product's file
  if (startsWith(canvas, JAM_MAGIC)) throw new UnsupportedFormatError("FigJam whiteboard");
  // 3. The schema chunk and the message chunk, each inflated within its cap
  const chunks = chunksOf(canvas);
  const [schemaChunk, messageChunk] = chunks;
  if (!schemaChunk || !messageChunk) throw new CorruptDocumentError("canvas.fig needs a schema and a message chunk");
  const schema = decodeSchema(inflateWithin(schemaChunk, MAX_SCHEMA));
  const raw = inflateWithin(messageChunk, limits.maxPartBytes);
  // 4. The message, within a value budget that follows the compressed size
  const message = decodeMessage(schema, "Message", raw, valueBudget(Math.min(canvas.length, bytes.length)), keep);
  // 5. Images are read from the archive by their hash (a name that is not a plain hex hash is refused)
  const image = (hash: string): Uint8Array | undefined => (pkg && hash.length <= MAX_HASH && /^[0-9a-fA-F]+$/.test(hash) ? pkg.bytes(`images/${hash.toLowerCase()}`) : undefined);
  return { name, message, image };
}
