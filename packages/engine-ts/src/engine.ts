// TypeScript engine (Path B): implements DocumentEngine for docx, xlsx/csv and pptx.

import {
  DEFAULT_LIMITS, ViewDocsError, corrupt, detect, legacyFormat, needsPassword, resolveLimits, unsupportedFormat,
  type DocumentEngine, type DocumentHandle, type EngineCapabilities, type OpenRequest, type TextMeasurer,
} from "@viewdocs/core";
import { OpcPackage } from "./opc.js";
import { readCsv } from "./sheet/csv.js";
import { sheetHandle } from "./sheet/handle.js";
import { readXlsx } from "./sheet/xlsx.js";
import { slidesHandle } from "./slides/handle.js";
import { readPptx } from "./slides/pptx.js";
import { readDocx } from "./word/docx.js";
import { wordHandle } from "./word/handle.js";

export interface TsEngineOptions { measurer?: TextMeasurer }

export class TsDocumentEngine implements DocumentEngine {
  readonly capabilities: EngineCapabilities = { kinds: { word: true, sheet: true, slides: true }, bitmap: false, password: false, legacy: false };
  constructor(private readonly options: TsEngineOptions = {}) {}

  async open(req: OpenRequest): Promise<DocumentHandle> {
    const limits = resolveLimits(req.limits);
    if (req.bytes.length > limits.maxFileBytes) throw new ViewDocsError("TOO_LARGE", `The file is larger than the ${limits.maxFileBytes} byte limit.`);
    const d = detect(req.bytes, req.name);
    if (d.encrypted) throw needsPassword();
    if (d.legacy) throw legacyFormat(req.name.split(".").pop()?.toUpperCase() ?? "This file");
    try {
      if (d.container === "text") return sheetHandle(readCsv(req.name, req.bytes));
      if (d.container !== "zip" || !d.kind) throw unsupportedFormat(d.container === "zip" ? "unrecognised Office package" : "not an Office file");
      const pkg = new OpcPackage(req.bytes, { ...DEFAULT_LIMITS, ...limits });
      switch (d.kind) {
        case "word": return wordHandle(readDocx(pkg, limits), { measurer: this.options.measurer, maxPages: limits.maxPages });
        case "sheet": return sheetHandle(readXlsx(pkg));
        case "slides": return slidesHandle(readPptx(pkg), { measurer: this.options.measurer });
      }
    } catch (e) {
      if (e instanceof ViewDocsError) throw e;
      // Anything unexpected from hostile input becomes a typed, user-presentable error.
      throw corrupt("unexpected structure", e);
    }
  }
}

export const createEngine = (options?: TsEngineOptions): DocumentEngine => new TsDocumentEngine(options);
