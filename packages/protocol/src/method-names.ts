// The names of the remotely callable methods, kept apart from the zod schemas so a UI that only calls methods does not
// bundle the schemas (they are needed by the host only). `methods.ts` checks at compile time that this list is complete.
import type { ViewerApi } from "@viewdocs/core/services";

/** Every `ViewerApi` method that crosses the wire (`onChange` travels as pushed frames instead). */
export const METHOD_NAMES = [
  "snapshot", "pickAndOpen", "openFiles", "openRecent", "activate", "close", "reload", "dismissFailure", "dismissChange", "answerDialog",
  "pageSizes", "renderPage", "renderTile", "thumbnail", "pageContent", "slideInfos", "media",
  "positionAt", "selectText", "selectCells", "clearSelection", "copySelection",
  "search", "searchStep", "clearSearch", "prepareSearch", "searchAll", "suggest", "outline", "activateLink",
  "sheetStyles", "sheetGeometry", "sheetWindow", "sheetObjects", "cellInfo", "recalc",
  "startShow", "showNext", "showPrevious", "showGoto", "showFrame", "showPresenter", "stopShow",
  "setWordView", "updateView", "clearRecents", "releaseMemory",
] as const satisfies readonly Exclude<keyof ViewerApi, "onChange">[];

/** Name of a remote method. */
export type RemoteMethodName = (typeof METHOD_NAMES)[number];
