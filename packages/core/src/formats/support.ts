// Supported-format matrix as data (architect §9.1). View-only for every row.

import type { DocumentKind } from "../domain/models.js";

export interface FormatSupport { ext: string; kind: DocumentKind; openable: boolean; note: string }

export const SUPPORTED_FORMATS: readonly FormatSupport[] = [
  { ext: "docx", kind: "word", openable: true, note: "Word document" },
  { ext: "docm", kind: "word", openable: true, note: "Macros are ignored" },
  { ext: "dotx", kind: "word", openable: true, note: "Template" },
  { ext: "xlsx", kind: "sheet", openable: true, note: "Cached values are shown" },
  { ext: "xlsm", kind: "sheet", openable: true, note: "Macros are ignored" },
  { ext: "pptx", kind: "slides", openable: true, note: "Presentation" },
  { ext: "ppsx", kind: "slides", openable: true, note: "Slide show" },
  { ext: "doc", kind: "word", openable: false, note: "Legacy binary" },
  { ext: "xls", kind: "sheet", openable: false, note: "Legacy binary" },
  { ext: "ppt", kind: "slides", openable: false, note: "Legacy binary" },
];

export function supportFor(name: string): FormatSupport | undefined {
  // The extension is whatever follows the last dot; names without one are unsupported
  const dot = name.lastIndexOf(".");
  if (dot < 0) return undefined;
  const ext = name.slice(dot + 1).toLowerCase();
  return SUPPORTED_FORMATS.find((f) => f.ext === ext);
}
