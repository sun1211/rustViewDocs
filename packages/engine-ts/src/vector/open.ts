// Vector open path (ADR 0022): read the file into the model and build the handle.
// Engine: $VECTORCRAFT format::load_file.

import type { OpenLimits, VectorHandle } from "@viewdocs/core";
import type { FontDb } from "../fonts/font-db.js";
import type { PictureKeeper } from "../image/picture-cache.js";
import { createVectorHandle } from "./handle.js";
import { readVectorFile } from "./read.js";

/** Opens VectorCraft bytes. Throws typed errors only (CorruptDocumentError, UnsupportedFormatError, LimitError). */
export function openVector(bytes: Uint8Array, deps: { readonly fonts: FontDb; readonly limits: OpenLimits; readonly pictures?: PictureKeeper }): VectorHandle {
  // 1. Read the whole document model (gzip, JSON, images) within the limits
  const doc = readVectorFile(bytes, deps.limits);
  // 2. The handle lowers artboards lazily on first use
  return createVectorHandle(doc, { fonts: deps.fonts, maxPages: deps.limits.maxPages, maxBitmapSide: deps.limits.maxBitmapSide, ...(deps.pictures ? { pictures: deps.pictures } : {}) });
}
