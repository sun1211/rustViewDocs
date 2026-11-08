// Design open path (ADR 0023): read the file into the model and build the handle.
// Engine: $FIGCRAFT format::read.

import type { DesignHandle, OpenLimits } from "@viewdocs/core";
import type { FontDb } from "../fonts/font-db.js";
import { createDesignHandle } from "./handle.js";
import { readDesignFile } from "./read.js";

/** Opens FigCraft bytes. Throws typed errors only (CorruptDocumentError, UnsupportedFormatError, LimitError). */
export function openDesign(bytes: Uint8Array, deps: { readonly fonts: FontDb; readonly limits: OpenLimits }): DesignHandle {
  // 1. Read the document model (zip or JSON) within the limits
  const doc = readDesignFile(bytes, deps.limits);
  // 2. The handle lowers screens lazily on first use
  return createDesignHandle(doc, { fonts: deps.fonts, maxPages: deps.limits.maxPages, maxBitmapSide: deps.limits.maxBitmapSide });
}
