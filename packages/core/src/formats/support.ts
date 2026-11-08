// Supported-format matrix as data (architect §9.1). View-only for every row.

import type { DocumentKind } from "../domain/models.js";

/** One row of the format matrix. */
export interface FormatSupport {
  readonly ext: string;
  readonly kind: DocumentKind;
  /** Format id used by engines and logs. */
  readonly format: string;
  readonly openable: boolean;
  readonly legacy: boolean;
  readonly password: boolean;
}

/** Every extension the viewer knows about, including the ones it refuses (with the reason in `openable`). */
export const SUPPORTED_FORMATS: readonly FormatSupport[] = [
  { ext: "docx", kind: "word", format: "docx", openable: true, legacy: false, password: true },
  { ext: "docm", kind: "word", format: "docx", openable: true, legacy: false, password: true },
  { ext: "dotx", kind: "word", format: "docx", openable: true, legacy: false, password: true },
  { ext: "dotm", kind: "word", format: "docx", openable: true, legacy: false, password: true },
  { ext: "doc", kind: "word", format: "doc", openable: true, legacy: true, password: true },
  { ext: "dot", kind: "word", format: "doc", openable: true, legacy: true, password: true },
  { ext: "rtf", kind: "word", format: "rtf", openable: true, legacy: false, password: false },
  { ext: "odt", kind: "word", format: "odt", openable: true, legacy: false, password: false },
  { ext: "html", kind: "word", format: "html", openable: true, legacy: false, password: false },
  { ext: "htm", kind: "word", format: "html", openable: true, legacy: false, password: false },
  { ext: "md", kind: "word", format: "md", openable: true, legacy: false, password: false },
  { ext: "txt", kind: "word", format: "txt", openable: true, legacy: false, password: false },
  { ext: "xlsx", kind: "sheet", format: "xlsx", openable: true, legacy: false, password: true },
  { ext: "xlsm", kind: "sheet", format: "xlsx", openable: true, legacy: false, password: true },
  { ext: "xltx", kind: "sheet", format: "xlsx", openable: true, legacy: false, password: true },
  { ext: "xlsb", kind: "sheet", format: "xlsb", openable: true, legacy: false, password: false },
  { ext: "xls", kind: "sheet", format: "xls", openable: true, legacy: true, password: true },
  { ext: "ods", kind: "sheet", format: "ods", openable: true, legacy: false, password: false },
  { ext: "csv", kind: "sheet", format: "csv", openable: true, legacy: false, password: false },
  { ext: "tsv", kind: "sheet", format: "tsv", openable: true, legacy: false, password: false },
  { ext: "pdf", kind: "pdf", format: "pdf", openable: true, legacy: false, password: true },
  { ext: "vectorcraft", kind: "vector", format: "vectorcraft", openable: true, legacy: false, password: false },
  { ext: "drawcraft", kind: "vector", format: "vectorcraft", openable: true, legacy: false, password: false },
  { ext: "figcraft", kind: "design", format: "figcraft", openable: true, legacy: false, password: false },
  { ext: "fig", kind: "design", format: "fig", openable: true, legacy: false, password: false },
  { ext: "pptx", kind: "slides", format: "pptx", openable: true, legacy: false, password: false },
  { ext: "ppsx", kind: "slides", format: "pptx", openable: true, legacy: false, password: false },
  { ext: "potx", kind: "slides", format: "pptx", openable: true, legacy: false, password: false },
  { ext: "ppt", kind: "slides", format: "ppt", openable: false, legacy: true, password: false },
  { ext: "odp", kind: "slides", format: "odp", openable: false, legacy: false, password: false },
];

/** The matrix row for a file name's extension, if known. */
export function formatForExtension(name: string): FormatSupport | undefined {
  // The extension is whatever follows the last dot; names without one are unknown
  const dot = name.lastIndexOf(".");
  if (dot < 0) return undefined;
  const ext = name.slice(dot + 1).toLowerCase();
  return SUPPORTED_FORMATS.find((f) => f.ext === ext);
}

/** Extensions offered by the file picker for the given kinds. */
export function extensionsFor(kinds: readonly DocumentKind[]): readonly string[] {
  return SUPPORTED_FORMATS.filter((f) => f.openable && kinds.includes(f.kind)).map((f) => f.ext);
}
