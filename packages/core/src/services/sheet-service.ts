// Windowed sheet access (architect §7.3): band cache, geometry cache, objects, cell info, copy, optional recalc.
// Engine: $GRIDCRAFT engine/display.rs (display data), engine/cf.rs (conditional look) through SheetHandle.

import type { OpenLimits } from "../domain/models.js";
import type { CellInfo, CellRange, CellView, SheetObjects } from "../domain/sheet.js";
import { LimitError, UnsupportedOnPlatformError, ValidationError } from "../errors/index.js";
import { toTsv } from "../features/grid-view/copy.js";
import { MAX_COLS, MAX_ROWS } from "../features/grid-view/labels.js";
import { GridMetrics } from "../features/grid-view/metrics.js";
import type { SheetHandle } from "../interfaces/document-engine.js";
import { systemScheduler, withDeadline, type Scheduler } from "./deadline.js";

/** Rows per cached band (GridCraft stores sheets in 64-row copy-on-write bands). */
export const BAND_ROWS = 64;
/** Bands kept per service. */
const MAX_BANDS = 1024;

/** Sheet data access with caching; the painter reads synchronously from here. */
export class SheetService {
  private readonly metricsCache = new Map<string, GridMetrics>();
  private readonly bands = new Map<string, readonly CellView[]>();
  private readonly objectsCache = new Map<string, SheetObjects>();

  constructor(private readonly limits: OpenLimits, private readonly scheduler: Scheduler = systemScheduler) {}

  /** Validates a sheet index from outside core. */
  private check(h: SheetHandle, sheet: number): void {
    if (!Number.isInteger(sheet) || sheet < 0 || sheet >= h.sheets.length) throw new ValidationError("sheet");
  }

  /** Geometry helper for a sheet (built once). */
  metrics(docId: string, h: SheetHandle, sheet: number): GridMetrics {
    // Metrics are built once per document and sheet
    this.check(h, sheet);
    const k = `${docId}:${sheet}`;
    let m = this.metricsCache.get(k);
    if (!m) { m = new GridMetrics(h.geometry(sheet)); this.metricsCache.set(k, m); }
    return m;
  }

  /** Cells inside `range`, assembled from 64-row bands so small scrolls reuse cached data. */
  window(docId: string, h: SheetHandle, sheet: number, range: CellRange): readonly CellView[] {
    this.check(h, sheet);
    // Clamp to the grid and refuse windows above the cell cap (never load whole sheets)
    const r: CellRange = { firstRow: Math.max(0, range.firstRow), firstCol: Math.max(0, range.firstCol), lastRow: Math.min(MAX_ROWS - 1, range.lastRow), lastCol: Math.min(MAX_COLS - 1, range.lastCol) };
    const cells = (r.lastRow - r.firstRow + 1) * (r.lastCol - r.firstCol + 1);
    if (cells > this.limits.maxCellWindow) throw new LimitError("maxCellWindow", cells, this.limits.maxCellWindow);
    const geo = this.metrics(docId, h, sheet).geo;
    // Bands cover every used column so horizontal scrolling inside a band needs no refetch
    const bandLastCol = Math.min(MAX_COLS - 1, Math.max(r.lastCol, geo.usedCols - 1));
    const out: CellView[] = [];
    for (let b = Math.floor(r.firstRow / BAND_ROWS); b <= Math.floor(r.lastRow / BAND_ROWS); b++) {
      const key = `${docId}:${sheet}:${b}:${bandLastCol}`;
      let band = this.bands.get(key);
      // Hit: re-insert below to mark as recent; miss: fetch the whole band once (capped by the engine as well)
      if (band) this.bands.delete(key);
      else band = h.window(sheet, { firstRow: b * BAND_ROWS, lastRow: b * BAND_ROWS + BAND_ROWS - 1, firstCol: 0, lastCol: bandLastCol });
      this.bands.set(key, band);
      // Keep only the cells inside the requested window
      for (const c of band) if (c.row >= r.firstRow && c.row <= r.lastRow && c.col >= r.firstCol && c.col <= r.lastCol) out.push(c);
    }
    // Evict least recently used bands over the cap
    while (this.bands.size > MAX_BANDS) this.bands.delete(this.bands.keys().next().value ?? "");
    return out;
  }

  /** Charts, images, comments, links, sparklines, tables, filters and outline of a sheet (cached). */
  objects(docId: string, h: SheetHandle, sheet: number): SheetObjects {
    // Objects (charts, images, links, ...) are fetched once per document and sheet
    this.check(h, sheet);
    const k = `${docId}:${sheet}`;
    let o = this.objectsCache.get(k);
    if (!o) { o = h.objects(sheet); this.objectsCache.set(k, o); }
    return o;
  }

  /** Read-only details for the formula bar. */
  cellInfo(h: SheetHandle, sheet: number, row: number, col: number): CellInfo {
    this.check(h, sheet);
    // Row/column indices from the UI are validated against the grid
    if (!Number.isInteger(row) || !Number.isInteger(col) || row < 0 || col < 0 || row >= MAX_ROWS || col >= MAX_COLS) throw new ValidationError("cell");
    return h.cellInfo(sheet, row, col);
  }

  /** Copies a range as TSV using display text. */
  copyRange(docId: string, h: SheetHandle, sheet: number, range: CellRange): string {
    return toTsv(this.window(docId, h, sheet, range), range);
  }

  /** On-request recalculation (off by default, convention §11.4) under the open deadline; drops cached cells. */
  async recalc(docId: string, h: SheetHandle, sheet: number | undefined, signal?: AbortSignal): Promise<void> {
    const run = h.recalc;
    // The capability gate: engines without recalc do not have the method
    if (!run) throw new UnsupportedOnPlatformError("sheet.recalc");
    await withDeadline((s) => run.call(h, sheet, s), this.limits.maxOpenMillis, "recalc", signal, this.scheduler);
    this.drop(docId);
  }

  /** Forgets the cached cell bands of every document (they are fetched again from the engine when a sheet scrolls into view). */
  releaseBands(): void {
    // Metrics and objects are small and are kept; the bands are the cells themselves
    this.bands.clear();
  }

  /** Forgets every cache entry of a document. */
  drop(docId: string): void {
    for (const m of [this.metricsCache, this.bands, this.objectsCache]) for (const k of [...m.keys()]) if (k.startsWith(`${docId}:`)) m.delete(k);
  }
}
