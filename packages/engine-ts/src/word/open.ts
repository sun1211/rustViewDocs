// Word-kind open dispatch: every reader produces a WordModel, rendered by one layout (WordCraft `formats` crate idea).

import { UnsupportedFormatError, type OpenLimits, type WordHandle } from "@viewdocs/core";
import type { FontDb } from "../fonts/font-db.js";
import type { CompoundFile } from "../package/cfb.js";
import type { OpcPackage } from "../package/opc.js";
import type { ImageCache } from "../scene/render-scene.js";
import { readDocx } from "./docx.js";
import { createWordHandle } from "./handle.js";
import type { WordModel } from "./model.js";
import { readDoc } from "../formats/doc.js";
import { readHtml } from "../formats/html.js";
import { readMarkdown } from "../formats/markdown.js";
import { readOdt } from "../formats/odt.js";
import { readRtf } from "../formats/rtf.js";
import { readText } from "../formats/text.js";

/** Shared dependencies of the open path. */
export interface OpenDeps {
  readonly fonts: FontDb; readonly images: ImageCache; readonly limits: OpenLimits; readonly encrypted: boolean;
  /** Password for legacy formats that decrypt inside their reader (.doc, .xls); memory only. */
  readonly password?: string | undefined;
}

/** Reads a Word-kind format and returns its handle. */
export function openWordFormat(format: string, bytes: Uint8Array, deps: OpenDeps, cf?: CompoundFile, pkg?: OpcPackage): WordHandle {
  // Package formats need the OPC package, .doc the compound file, text formats only bytes
  let model: WordModel;
  switch (format) {
    case "docx": if (!pkg) throw new UnsupportedFormatError(format); model = readDocx(pkg, deps.limits); break;
    case "odt": if (!pkg) throw new UnsupportedFormatError(format); model = readOdt(pkg); break;
    case "doc": if (!cf) throw new UnsupportedFormatError(format, true); model = readDoc(cf, deps.password); break;
    case "rtf": model = readRtf(bytes); break;
    case "html": model = readHtml(bytes); break;
    case "md": model = readMarkdown(bytes); break;
    case "txt": model = readText(bytes); break;
    default: throw new UnsupportedFormatError(format);
  }
  // The handle lays out lazily on first use
  // Embedded fonts are visible to this document only
  const fonts = model.embeddedFonts?.length ? deps.fonts.withDocumentFonts(model.embeddedFonts) : deps.fonts;
  return createWordHandle(model, { fonts, images: deps.images, maxPages: deps.limits.maxPages, encrypted: deps.encrypted });
}
