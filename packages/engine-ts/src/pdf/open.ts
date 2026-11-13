// PDF open path (ADR 0021): parse the file (decrypting with the password when needed) and build the handle.
// Engine: $PDFCRAFT cos::Document::open_with_password and hayro-syntax Pdf::new_with_password.

import type { OpenLimits, PdfHandle } from "@viewdocs/core";
import type { FontDb } from "../fonts/font-db.js";
import type { PictureKeeper } from "../image/picture-cache.js";
import { PdfDocument, pdfLimits } from "./document.js";
import { createPdfHandle } from "./handle.js";

/** Opens PDF bytes. Throws typed errors only (NeedsPasswordError, WrongPasswordError, CorruptDocumentError, LimitError). */
export function openPdf(bytes: Uint8Array, deps: { readonly fonts: FontDb; readonly limits: OpenLimits; readonly password?: string | undefined; readonly pictures?: PictureKeeper; readonly reducedJpeg?: boolean }): PdfHandle {
  // 1. Read the structure; the password is used here and nowhere else
  const doc = PdfDocument.open(bytes, deps.password, pdfLimits(deps.limits));
  // 2. The handle interprets pages lazily on first use
  return createPdfHandle(doc, { fonts: deps.fonts, ...(deps.pictures ? { pictures: deps.pictures } : {}), ...(deps.reducedJpeg === undefined ? {} : { reducedJpeg: deps.reducedJpeg }) });
}
