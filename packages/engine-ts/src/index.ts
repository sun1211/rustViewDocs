// Public entry of the document engine (ADR 0018). Apps import it only in their composition root.
export { TsDocumentEngine, createTsEngine, TS_CAPABILITIES, type TsEngineOptions } from "./engine.js";
export { formatValue, isDateFormat, generalNumber, builtinFormat, type Formatted } from "./sheet/numfmt.js";
