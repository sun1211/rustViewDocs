// Reading a `.vectorcraft` / `.drawcraft` file: optional gzip (with a size cap), the UTF-8 JSON, the header checks, the images
// (base64 inline, or in the binary tail that follows the JSON in version 4), and the document model.
// Engine: $VECTORCRAFT format::{load_file, sniff, is_compressed, json_part}, stream.rs / unpack.rs (limits MAX_JSON, MAX_BLOB, MAX_BLOBS).
// The tail marker `BLOB_MAGIC` lives in the external `craft-vectorcraft-format` crate (not vendored): the tail is found by trying
// marker lengths until every blob entry starts with a known image signature (see `findTail`).

import { CorruptDocumentError, LimitError, UnsupportedFormatError, type OpenLimits } from "@viewdocs/core";
import { Gunzip } from "fflate";
import { isRec, num, readDocument, str, type Rec, type VDocument, type VImage } from "./model.js";

/** Newest file version this reader understands (the reference's `VERSION`). */
export const MAX_VERSION = 4;
/** Most bytes a compressed file may unpack to (the reference caps the JSON at 1 GiB; a viewer holds the text and the model at once). */
export const MAX_UNPACKED = 256 * 1024 * 1024;
/** Most images one document may carry. */
export const MAX_IMAGES = 20_000;
/** Longest marker (in bytes, NUL included) tried when looking for the start of the binary tail. */
const MAX_MARKER = 64;

/** True when the bytes start a gzip stream. */
export function isGzip(bytes: Uint8Array): boolean {
  return bytes.length >= 2 && bytes[0] === 0x1f && bytes[1] === 0x8b;
}

/** Unpacks gzip data, refusing output past `max` bytes (a decompression bomb throws LimitError) and damaged data (CorruptDocumentError). */
export function gunzipBounded(data: Uint8Array, max: number): Uint8Array {
  const chunks: Uint8Array[] = [];
  let total = 0;
  // 1. The handler checks the cap as each chunk appears, before it is kept
  const gz = new Gunzip((chunk) => {
    total += chunk.length;
    if (total > max) throw new LimitError("maxUnpackedBytes", total, max);
    chunks.push(chunk);
  });
  try {
    // 2. Small slices keep the burst of one push small (a slice can expand about a thousand times)
    for (let o = 0; o < data.length; o += 16_384) gz.push(data.subarray(o, Math.min(data.length, o + 16_384)), o + 16_384 >= data.length);
  } catch (e) {
    if (e instanceof LimitError) throw e;
    throw new CorruptDocumentError("damaged compressed data", { cause: e });
  }
  // 3. One buffer
  const out = new Uint8Array(total);
  let at = 0;
  for (const c of chunks) { out.set(c, at); at += c.length; }
  return out;
}

const B64 = (() => {
  // Lookup table: character code to 6-bit value, 255 for anything outside the alphabet
  const t = new Uint8Array(256).fill(255);
  "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".split("").forEach((c, i) => { t[c.charCodeAt(0)] = i; });
  t["-".charCodeAt(0)] = 62; t["_".charCodeAt(0)] = 63;
  return t;
})();

/** Base64 to bytes through a lookup table; whitespace and other characters are skipped, `=` ends the data. Output is capped at `max`. */
export function base64Decode(s: string, max: number): Uint8Array | undefined {
  // 1. At most 3 bytes per 4 characters; a longer result than the cap is refused before allocating
  if ((s.length / 4) * 3 > max + 3) return undefined;
  const out = new Uint8Array(Math.floor((s.length * 3) / 4) + 3);
  let o = 0, acc = 0, bits = 0;
  // 2. Accumulate six bits per character, emit a byte whenever eight are available
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c === 61) break;
    const v = c < 256 ? B64[c]! : 255;
    if (v === 255) continue;
    acc = (acc << 6) | v; bits += 6;
    if (bits >= 8) { bits -= 8; out[o++] = (acc >> bits) & 255; acc &= (1 << bits) - 1; }
  }
  return out.subarray(0, o);
}

/** Does the data start with a known image (or PDF/ICC) signature? */
function looksLikeData(b: Uint8Array, mime: string): boolean {
  // PNG, JPEG, GIF, BMP, WebP (RIFF), PDF, ICC ("acsp" at 36); an unknown MIME type accepts any non-empty data
  if (b.length < 4) return false;
  // An unknown MIME type accepts any data
  if (mime === "image/png") return b[0] === 0x89 && b[1] === 0x50 && b[2] === 0x4e && b[3] === 0x47;
  if (mime === "image/jpeg") return b[0] === 0xff && b[1] === 0xd8;
  if (mime === "image/gif") return b[0] === 0x47 && b[1] === 0x49 && b[2] === 0x46;
  if (mime === "image/bmp") return b[0] === 0x42 && b[1] === 0x4d;
  if (mime === "image/webp") return b[0] === 0x52 && b[1] === 0x49 && b[2] === 0x46 && b[3] === 0x46;
  if (mime === "application/pdf") return b[0] === 0x25 && b[1] === 0x50;
  return true;
}

/** A blob entry `[offset, length]` of an image record, when well formed. */
function blobRef(v: unknown): readonly [number, number] | undefined {
  // Two non-negative integers
  if (!Array.isArray(v) || v.length < 2) return undefined;
  const [o, l] = v as unknown[];
  return typeof o === "number" && typeof l === "number" && Number.isInteger(o) && Number.isInteger(l) && o >= 0 && l > 0 ? [o, l] : undefined;
}

/**
 * Where the binary tail's data starts: the bytes after the first NUL, past a marker of unknown length. Each candidate length is
 * tried, and the first for which every blob entry lies inside the file and starts like its MIME type says wins.
 */
function findTail(bytes: Uint8Array, nul: number, entries: readonly { readonly mime: string; readonly ref: readonly [number, number] }[]): number | undefined {
  // 1. No entries: nothing to locate
  if (entries.length === 0) return undefined;
  // 2. Try marker lengths 1…MAX_MARKER (the NUL is the first marker byte)
  for (let len = 1; len <= MAX_MARKER; len++) {
    const start = nul + len;
    const ok = entries.every((e) => start + e.ref[0] + e.ref[1] <= bytes.length && looksLikeData(bytes.subarray(start + e.ref[0], start + e.ref[0] + Math.min(e.ref[1], 16)), e.mime));
    if (ok) return start;
  }
  return undefined;
}

/** The images of the file's `images` map: inline base64 or entries of the tail. Undecodable ones are present without bytes. */
function readImages(root: Rec, bytes: Uint8Array, nul: number, limits: OpenLimits): Map<string, VImage> {
  const out = new Map<string, VImage>();
  // Inline base64 data is decoded within the part limit
  const imgs = root["images"];
  if (!isRec(imgs)) return out;
  // 1. Collect the blob entries so the tail can be located once for all of them
  const keys = Object.keys(imgs).slice(0, MAX_IMAGES);
  const refs: { readonly key: string; readonly mime: string; readonly ref: readonly [number, number] }[] = [];
  for (const k of keys) {
    const e = imgs[k];
    if (isRec(e) && blobRef(e["blob"])) refs.push({ key: k, mime: str(e["mime"], ""), ref: blobRef(e["blob"])! });
  }
  const tail = nul >= 0 ? findTail(bytes, nul, refs) : undefined;
  // 2. Decode every entry; each image is capped by the part limit, all together by the total limit
  let total = 0;
  for (const k of keys) {
    const e = imgs[k];
    if (!isRec(e)) continue;
    const mime = str(e["mime"], "");
    let data: Uint8Array | undefined;
    const ref = blobRef(e["blob"]);
    if (ref && tail !== undefined) data = bytes.subarray(tail + ref[0], tail + ref[0] + ref[1]);
    else if (typeof e["data"] === "string") data = base64Decode(e["data"], limits.maxPartBytes);
    if (data && (data.length > limits.maxPartBytes || (total += data.length) > limits.maxTotalBytes)) data = undefined;
    out.set(k, { mime, bytes: data });
  }
  return out;
}

/** Reads a VectorCraft file into the document model. Throws typed errors only. */
export function readVectorFile(input: Uint8Array, limits: OpenLimits): VDocument {
  // 1. Compressed files are unpacked first, within a cap tied to the open limits
  const bytes = isGzip(input) ? gunzipBounded(input, Math.min(MAX_UNPACKED, limits.maxTotalBytes)) : input;
  // 2. The JSON ends at the first NUL (the binary tail's marker begins with one; JSON text never holds a raw NUL)
  const nul = bytes.indexOf(0);
  const jsonBytes = nul >= 0 ? bytes.subarray(0, nul) : bytes;
  let root: unknown;
  try {
    // 3. The decoder drops a leading byte-order mark; anything that does not parse is not a VectorCraft file
    const text = new TextDecoder("utf-8").decode(jsonBytes);
    root = JSON.parse(text);
  } catch (e) {
    throw new CorruptDocumentError("not a VectorCraft file", { cause: e });
  }
  if (!isRec(root)) throw new CorruptDocumentError("not a VectorCraft file");
  // 4. The header: the format name (the old one still opens) and a version this reader knows
  const format = str(root["format"], "");
  if (format !== "vectorcraft" && format !== "drawcraft") throw new CorruptDocumentError("not a VectorCraft file");
  const version = num(root["version"], 0);
  if (version > MAX_VERSION) throw new UnsupportedFormatError(`vectorcraft v${version}`);
  // 5. Images, then the document
  return readDocument(root, readImages(root, bytes, nul, limits));
}
