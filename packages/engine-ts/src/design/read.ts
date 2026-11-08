// Reading a `.figcraft` file: a zip holding `document.json` (and `images/<hash>`, a thumbnail, history that the viewer ignores), or the bare JSON. Zip
// limits (entry count, part and total size, compression ratio) come from the open limits through `OpcPackage`.
// Engine: $FIGCRAFT format (read, Unpacked limits MAX_MEMBER / DOCUMENT_RATIO / MAX_UNPACKED).

import { CorruptDocumentError, UnsupportedFormatError, type OpenLimits } from "@viewdocs/core";
import { OpcPackage } from "../package/opc.js";
import { isRec, num, str } from "../vector/model.js";
import { readDocument, type DDocument } from "./model.js";

/** Newest file version this reader understands (the reference writes 1). */
export const MAX_VERSION = 1;

/** True when the bytes start a zip archive. */
export function isZip(bytes: Uint8Array): boolean {
  return bytes.length >= 4 && bytes[0] === 0x50 && bytes[1] === 0x4b;
}

/** Reads a FigCraft file into the document model. Throws typed errors only. */
export function readDesignFile(bytes: Uint8Array, limits: OpenLimits): DDocument {
  // 1. The JSON text: from the archive's `document.json`, or the bytes themselves
  let pkg: OpcPackage | undefined;
  let json: Uint8Array | undefined = bytes;
  if (isZip(bytes)) {
    pkg = new OpcPackage(bytes, limits);
    json = pkg.bytes("document.json");
    if (!json) throw new CorruptDocumentError("no document.json");
  }
  let root: unknown;
  try {
    // 2. Anything that does not parse is not a FigCraft file (the decoder drops a leading byte-order mark)
    root = JSON.parse(new TextDecoder("utf-8").decode(json));
  } catch (e) {
    throw new CorruptDocumentError("not a FigCraft file", { cause: e });
  }
  if (!isRec(root)) throw new CorruptDocumentError("not a FigCraft file");
  // 3. The header: the format name and a version this reader knows
  if (str(root["format"], "") !== "figcraft") throw new CorruptDocumentError("not a FigCraft file");
  const version = num(root["version"], 0);
  if (version > MAX_VERSION) throw new UnsupportedFormatError(`figcraft v${version}`);
  // 4. Images are read from the archive when asked, by their hash (a name that is not a plain hash is refused)
  const image = (hash: string): Uint8Array | undefined => (pkg && /^[A-Za-z0-9_-]{1,128}$/.test(hash) ? pkg.bytes(`images/${hash}`) : undefined);
  return readDocument(root, image);
}
