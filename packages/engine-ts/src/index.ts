// Public entry of the TypeScript engine adapter (ADR 0016). Apps import it only in their composition root.
export { TsDocumentEngine, createTsEngine, TS_CAPABILITIES } from "./engine.js";
export { formatValue, isDateFormat, generalNumber, builtinFormat, type Formatted } from "./sheet/numfmt.js";
