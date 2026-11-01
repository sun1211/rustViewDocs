// Plain text → Word model: one paragraph per line (WordCraft `formats` TXT import).

import { DEFAULT_RUN, DEFAULT_SECTION, para, type WordModel } from "../word/model.js";
import { decodeText } from "./decode-text.js";

/** Reads a .txt file. */
export function readText(bytes: Uint8Array): WordModel {
  // Normalise line endings, then each line becomes a paragraph (tabs are kept as tab stops)
  const lines = decodeText(bytes).replace(/\r\n?/g, "\n").split("\n");
  const blocks = lines.map((l) => para(l.split("\t").flatMap((part, i) => [...(i ? [{ t: "tab" as const, style: DEFAULT_RUN }] : []), { t: "text" as const, text: part, style: DEFAULT_RUN }]), { after: 0 }));
  return { blocks, finalSection: { ...DEFAULT_SECTION }, footnotes: new Map(), endnotes: new Map(), comments: new Map(), warnings: new Map(), fonts: new Set(["Calibri"]), sourceFormat: "txt" };
}
