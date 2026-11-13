// Design open path (ADR 0023): read the file into the model and build the handle.
// Engine: $FIGCRAFT format::read.

import type { DesignHandle, OpenLimits } from "@viewdocs/core";
import type { FontDb } from "../fonts/font-db.js";
import type { PictureKeeper } from "../image/picture-cache.js";
import { isBareCanvas, zipHasCanvas } from "./figma/container.js";
import { readFigDocument } from "./figma/read.js";
import { createDesignHandle } from "./handle.js";
import { readDesignFile } from "./read.js";

/** Opens FigCraft bytes. Throws typed errors only (CorruptDocumentError, UnsupportedFormatError, LimitError). */
export function openDesign(bytes: Uint8Array, deps: { readonly fonts: FontDb; readonly limits: OpenLimits; readonly pictures?: PictureKeeper }): DesignHandle {
  // 1. Read the document model within the limits: a Figma archive (it holds `canvas.fig`) by its own reader, else a FigCraft zip or JSON
  const doc = isBareCanvas(bytes) || zipHasCanvas(bytes, deps.limits) ? readFigDocument(bytes, deps.limits) : readDesignFile(bytes, deps.limits);
  // 2. The handle lowers screens lazily on first use
  return createDesignHandle(doc, { fonts: deps.fonts, maxPages: deps.limits.maxPages, maxBitmapSide: deps.limits.maxBitmapSide, ...(deps.pictures ? { pictures: deps.pictures } : {}) });
}
