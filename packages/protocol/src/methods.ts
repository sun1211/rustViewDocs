// The method table: for every `ViewerApi` method, the zod schema of its arguments and how the host runs it.
// The UI process is untrusted (convention §11.2): nothing it sends reaches core before it passes these schemas.
import { z } from "zod";
import type { Pos, SearchRequest, ViewerFindOptions, ViewSettings } from "@viewdocs/core/domain";
import type { WordView } from "@viewdocs/core/domain";
import type { ViewerApi } from "@viewdocs/core/services";
import { METHOD_NAMES, type RemoteMethodName } from "./method-names.js";

/** Upper bound for any page, slide, row or column index (the grid's own limits are enforced again in core). */
const MAX_INDEX = 2_000_000;
/** Longest document id or query string accepted. */
const MAX_TEXT = 4096;

const docId = z.string().min(1).max(64);
const index = z.number().int().min(0).max(MAX_INDEX);
const scale = z.number().positive().max(64);
const finite = z.number().finite();
const rectPt = z.object({ x: finite, y: finite, w: finite, h: finite });
const pointPt = z.object({ x: finite, y: finite });
const pos = z.object({ page: index, run: index, offset: index });
const cellRange = z.object({ firstRow: index, firstCol: index, lastRow: index, lastCol: index });
const openedFile = z.object({ id: z.string().min(1).max(512), name: z.string().min(1).max(1024), size: z.number().int().min(0) });
const chunkLocation = z.discriminatedUnion("kind", [
  z.object({ kind: z.literal("page"), index }),
  z.object({ kind: z.literal("slide"), index }),
  z.object({ kind: z.literal("cell"), sheet: index, row: index, col: index }),
]);
const findOptions = z.object({ matchCase: z.boolean().optional(), wholeWord: z.boolean().optional(), maxResults: z.number().int().min(1).max(100_000).optional(), anchor: chunkLocation.optional() });
const searchRequest = z.object({
  query: z.string().max(MAX_TEXT),
  scope: z.discriminatedUnion("kind", [z.object({ kind: z.literal("all") }), z.object({ kind: z.literal("document"), docId })]),
  limit: z.number().int().min(1).max(1000).optional(),
  offset: z.number().int().min(0).max(1_000_000).optional(),
  candidateLimit: z.number().int().min(1).max(10_000).optional(),
});
const wordViewPatch = z.object({
  mode: z.enum(["print", "web", "read"]).optional(), markup: z.boolean().optional(), fieldCodes: z.boolean().optional(),
  paper: z.enum(["light", "dark", "sepia"]).optional(), webWidthPt: z.number().min(100).max(10_000).optional(),
});
const viewPatch = z.object({
  zoom: z.number().min(0.1).max(8).optional(), layout: z.enum(["continuous", "single", "facing"]).optional(),
  paper: z.enum(["light", "dark", "sepia"]).optional(), appTheme: z.enum(["system", "light", "dark"]).optional(),
  showMarkup: z.boolean().optional(), showFieldCodes: z.boolean().optional(), showGridlines: z.boolean().optional(),
  showFormulas: z.boolean().optional(), showSidebar: z.boolean().optional(), showStatusBar: z.boolean().optional(),
});
const linkTarget = z.discriminatedUnion("kind", [
  z.object({ kind: z.literal("url"), url: z.string().max(MAX_TEXT) }),
  z.object({ kind: z.literal("page"), page: index }),
  z.object({ kind: z.literal("slide"), slide: index }),
  z.object({ kind: z.literal("bookmark"), name: z.string().max(MAX_TEXT) }),
  z.object({ kind: z.literal("action"), action: z.enum(["next", "previous", "first", "last", "end-show"]) }),
  z.object({ kind: z.literal("cell"), sheet: z.string().max(MAX_TEXT), ref: z.string().max(MAX_TEXT) }),
]);
const showOptions = z.object({ fromSlide: index.optional(), customShow: z.string().max(MAX_TEXT).optional(), showHidden: z.boolean().optional(), loop: z.boolean().optional() });

/** Drops `undefined` members so a zod result satisfies `exactOptionalPropertyTypes` targets such as `FindOptions`. */
function defined<T extends object>(value: T): { [K in keyof T]?: Exclude<T[K], undefined> } {
  // Zod marks optional keys as `T | undefined`; core's types forbid explicit undefined, so only set keys are copied
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(value)) if (v !== undefined) out[k] = v;
  // Boundary cast: the object was built from the validated value above and only lost its undefined members
  return out as { [K in keyof T]?: Exclude<T[K], undefined> };
}

/** One method: its argument schema and the call into the viewer. */
export interface MethodEntry {
  readonly schema: z.ZodType<readonly unknown[]>;
  readonly run: (viewer: ViewerApi, args: readonly unknown[], signal: AbortSignal) => Promise<unknown>;
}

/** Builds a typed entry: the callback receives the arguments exactly as the schema validated them. */
function method<S extends z.ZodType<readonly unknown[]>>(schema: S, run: (viewer: ViewerApi, args: z.output<S>, signal: AbortSignal) => Promise<unknown>): MethodEntry {
  // Boundary cast: the host passes the value that `schema` parsed, so its type is `z.output<S>`
  return { schema, run: (viewer, args, signal) => run(viewer, args as z.output<S>, signal) };
}

/** Every `ViewerApi` method except `onChange` (events travel as frames). The `satisfies` clause keeps the table complete. */
export const METHODS = {
  snapshot: method(z.tuple([]), (v) => v.snapshot()),
  pickAndOpen: method(z.tuple([]), (v, _a, s) => v.pickAndOpen(s)),
  openFiles: method(z.tuple([z.array(openedFile).max(64)]), (v, [files], s) => v.openFiles(files, s)),
  openRecent: method(z.tuple([z.string().min(1).max(512)]), (v, [id], s) => v.openRecent(id, s)),
  activate: method(z.tuple([docId]), (v, [d]) => v.activate(d)),
  close: method(z.tuple([docId]), (v, [d]) => v.close(d)),
  reload: method(z.tuple([docId]), (v, [d], s) => v.reload(d, s)),
  dismissFailure: method(z.tuple([]), (v) => v.dismissFailure()),
  dismissChange: method(z.tuple([docId]), (v, [d]) => v.dismissChange(d)),
  answerDialog: method(z.tuple([z.string().min(1).max(64), z.union([z.string().max(MAX_TEXT), z.boolean(), z.undefined()])]), (v, [id, a]) => v.answerDialog(id, a)),
  pageSizes: method(z.tuple([docId]), (v, [d]) => v.pageSizes(d)),
  renderPage: method(z.tuple([docId, index, scale]), (v, [d, i, sc], s) => v.renderPage(d, i, sc, s)),
  renderTile: method(z.tuple([docId, index, scale, rectPt]), (v, [d, p, sc, a], s) => v.renderTile(d, p, sc, a, s)),
  thumbnail: method(z.tuple([docId, index, scale.optional()]), (v, [d, i, sc], s) => v.thumbnail(d, i, sc, s)),
  pageContent: method(z.tuple([docId, index]), (v, [d, i]) => v.pageContent(d, i)),
  slideInfos: method(z.tuple([docId]), (v, [d]) => v.slideInfos(d)),
  media: method(z.tuple([docId, index]), (v, [d, i]) => v.media(d, i)),
  positionAt: method(z.tuple([docId, index, pointPt]), (v, [d, i, p]) => v.positionAt(d, i, p)),
  selectText: method(z.tuple([docId, pos, pos]), (v, [d, a, f]) => v.selectText(d, a as Pos, f as Pos)),
  selectCells: method(z.tuple([docId, index, cellRange]), (v, [d, sh, r]) => v.selectCells(d, sh, r)),
  clearSelection: method(z.tuple([docId]), (v, [d]) => v.clearSelection(d)),
  copySelection: method(z.tuple([docId]), (v, [d]) => v.copySelection(d)),
  search: method(z.tuple([docId, z.string().max(MAX_TEXT), findOptions]), (v, [d, q, o], s) => v.search(d, q, defined(o) as ViewerFindOptions, s)),
  searchStep: method(z.tuple([docId, z.enum(["next", "previous"])]), (v, [d, dir]) => v.searchStep(d, dir)),
  clearSearch: method(z.tuple([docId]), (v, [d]) => v.clearSearch(d)),
  prepareSearch: method(z.tuple([]), (v) => v.prepareSearch()),
  searchAll: method(z.tuple([searchRequest]), (v, [r], s) => v.searchAll(defined(r) as SearchRequest, s)),
  suggest: method(z.tuple([docId, z.string().max(MAX_TEXT)]), (v, [d, q]) => v.suggest(d, q)),
  outline: method(z.tuple([docId]), (v, [d]) => v.outline(d)),
  activateLink: method(z.tuple([docId, linkTarget]), (v, [d, t]) => v.activateLink(d, t)),
  sheetStyles: method(z.tuple([docId]), (v, [d]) => v.sheetStyles(d)),
  sheetGeometry: method(z.tuple([docId, index]), (v, [d, sh]) => v.sheetGeometry(d, sh)),
  sheetWindow: method(z.tuple([docId, index, cellRange]), (v, [d, sh, r]) => v.sheetWindow(d, sh, r)),
  sheetObjects: method(z.tuple([docId, index]), (v, [d, sh]) => v.sheetObjects(d, sh)),
  cellInfo: method(z.tuple([docId, index, index, index]), (v, [d, sh, r, c]) => v.cellInfo(d, sh, r, c)),
  recalc: method(z.tuple([docId, index.optional()]), (v, [d, sh], s) => v.recalc(d, sh, s)),
  startShow: method(z.tuple([docId, showOptions]), (v, [d, o]) => v.startShow(d, defined(o) as Parameters<ViewerApi["startShow"]>[1])),
  showNext: method(z.tuple([docId]), (v, [d]) => v.showNext(d)),
  showPrevious: method(z.tuple([docId]), (v, [d]) => v.showPrevious(d)),
  showGoto: method(z.tuple([docId, index]), (v, [d, sl]) => v.showGoto(d, sl)),
  showFrame: method(z.tuple([docId, scale]), (v, [d, sc], s) => v.showFrame(d, sc, s)),
  showPresenter: method(z.tuple([docId]), (v, [d]) => v.showPresenter(d)),
  stopShow: method(z.tuple([docId]), (v, [d]) => v.stopShow(d)),
  setWordView: method(z.tuple([docId, wordViewPatch]), (v, [d, p]) => v.setWordView(d, defined(p) as Partial<WordView>)),
  updateView: method(z.tuple([viewPatch]), (v, [p]) => v.updateView(defined(p) as Partial<ViewSettings>)),
  clearRecents: method(z.tuple([]), (v) => v.clearRecents()),
  // The only argument is one of two fixed words: anything else is a validation error and never reaches core
  releaseMemory: method(z.tuple([z.enum(["background", "suspend"])]), (v, [level]) => v.releaseMemory(level)),
} satisfies Record<Exclude<keyof ViewerApi, "onChange">, MethodEntry>;

// Compile-time proof that the name list and the table agree in both directions (a missing or extra name fails the build)
const _namesCoverTable: Record<RemoteMethodName, MethodEntry> = METHODS;
const _tableCoversNames: readonly (keyof typeof METHODS)[] = METHOD_NAMES;
void _namesCoverTable;
void _tableCoversNames;

/** Names of the remotely callable methods. */
export type MethodName = keyof typeof METHODS;

/** True when `name` is a method of the table (own keys only: `constructor` and friends are not methods). */
export function isMethodName(name: string): name is MethodName {
  return Object.prototype.hasOwnProperty.call(METHODS, name);
}
