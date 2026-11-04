// Client-side window cache for one sheet: geometry, styles and tiles of cells, fetched on demand and read
// synchronously by the painter (architect §7.3). Never loads whole sheets: only tiles that intersect the used area.
import type { CellView, SheetGeometry, SheetObjects, StyleRecord } from "@viewdocs/core/domain";
import type { CellRange } from "@viewdocs/core/domain";
import { MAX_COLS, GridMetrics } from "@viewdocs/core/features";
import type { Unsubscribe } from "@viewdocs/core/interfaces";
import type { ViewerApi } from "@viewdocs/core/services";
import { isCancelled } from "@viewdocs/core/errors";
import { isGone } from "./is-gone.js";
import type { LoadQueue } from "./load-queue.js";

/** Rows per fetched tile (matches the host's 64-row bands). */
export const TILE_ROWS = 64;
/** Columns per fetched tile. */
export const TILE_COLS = 32;

/** Holds everything the painter needs for one sheet of one document revision. */
export class SheetController {
  private readonly cells = new Map<number, CellView>();
  private readonly loaded = new Set<string>();
  private readonly inflight = new Map<string, AbortController>();
  private readonly listeners = new Set<() => void>();
  private readonly lifetime = new AbortController();
  private version = 0;
  private geo: SheetGeometry | undefined;
  private gridMetrics: GridMetrics | undefined;
  private styleList: readonly StyleRecord[] = [];
  private sheetObjects: SheetObjects | undefined;

  constructor(private readonly viewer: ViewerApi, private readonly queue: LoadQueue, readonly docId: string, readonly sheet: number) {}

  /** Loads geometry, styles and objects; the painter shows nothing until this has finished. */
  async init(): Promise<void> {
    const signal = this.lifetime.signal;
    // The three requests are independent: ask for them together
    let loaded: readonly [SheetGeometry, readonly StyleRecord[], SheetObjects];
    try {
      loaded = await Promise.all([
        this.queue.enqueue(0, signal, () => this.viewer.sheetGeometry(this.docId, this.sheet)),
        this.queue.enqueue(0, signal, () => this.viewer.sheetStyles(this.docId)),
        this.queue.enqueue(0, signal, () => this.viewer.sheetObjects(this.docId, this.sheet)),
      ]);
    } catch (err) {
      // The document was closed (or the sheet replaced) while loading: nothing to show, nothing to report
      if (isGone(err)) return;
      throw err;
    }
    const [geometry, styles, objects] = loaded;
    // The controller may have been disposed while waiting
    if (signal.aborted) return;
    this.geo = geometry;
    this.gridMetrics = new GridMetrics(geometry);
    this.styleList = styles;
    this.sheetObjects = objects;
    this.touch();
  }

  /** Geometry, once loaded. */
  get geometry(): SheetGeometry | undefined { return this.geo; }
  /** Prefix-sum metrics over the geometry, once loaded. */
  get metrics(): GridMetrics | undefined { return this.gridMetrics; }
  /** Deduplicated cell styles. */
  get styles(): readonly StyleRecord[] { return this.styleList; }
  /** Charts, images, links and other objects. */
  get objects(): SheetObjects | undefined { return this.sheetObjects; }
  /** Changes whenever new data arrived (the painter's cue to redraw). */
  getVersion(): number { return this.version; }

  /** The cell at a position, if its tile has been fetched and the cell has content or style. */
  cellAt(row: number, col: number): CellView | undefined { return this.cells.get(row * MAX_COLS + col); }

  /** Subscribes to data arrival. */
  subscribe(listener: () => void): Unsubscribe {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  }

  /** Requests every missing tile that intersects `range` and the used area. */
  ensure(range: CellRange): void {
    const geo = this.geo;
    if (!geo) return;
    // 1. Clip to the used area: the empty rest of the sheet needs no requests
    const lastRow = Math.min(range.lastRow, geo.usedRows - 1);
    const lastCol = Math.min(range.lastCol, geo.usedCols - 1);
    // 2. Walk the tiles the range touches (a screenful is a handful of tiles)
    for (let tr = Math.floor(range.firstRow / TILE_ROWS); tr <= Math.floor(lastRow / TILE_ROWS); tr++) {
      for (let tc = Math.floor(range.firstCol / TILE_COLS); tc <= Math.floor(lastCol / TILE_COLS); tc++) {
        this.fetchTile(tr, tc);
      }
    }
  }

  /** Cancels everything in flight and drops listeners (the sheet or the document revision changed). */
  dispose(): void {
    // Disposal is idempotent: aborting twice is harmless
    this.lifetime.abort();
    for (const c of this.inflight.values()) c.abort();
    this.inflight.clear();
    this.listeners.clear();
  }

  /** Fetches one tile unless it is loaded or on its way. */
  private fetchTile(tr: number, tc: number): void {
    // Only one request per tile is ever in flight
    const key = `${tr}:${tc}`;
    if (this.loaded.has(key) || this.inflight.has(key) || this.lifetime.signal.aborted) return;
    const controller = new AbortController();
    this.inflight.set(key, controller);
    const range: CellRange = { firstRow: tr * TILE_ROWS, lastRow: tr * TILE_ROWS + TILE_ROWS - 1, firstCol: tc * TILE_COLS, lastCol: tc * TILE_COLS + TILE_COLS - 1 };
    this.queue.enqueue(0, controller.signal, () => this.viewer.sheetWindow(this.docId, this.sheet, range)).then(
      (views) => {
        // Store the cells by position so the painter reads them in O(1)
        for (const v of views) this.cells.set(v.row * MAX_COLS + v.col, v);
        this.loaded.add(key);
        this.inflight.delete(key);
        this.touch();
      },
      (err: unknown) => {
        // A cancelled tile is simply requested again the next time it is needed
        this.inflight.delete(key);
        if (!isCancelled(err)) this.loaded.add(key);
      },
    );
  }

  /** Marks new data and tells listeners. */
  private touch(): void {
    this.version += 1;
    for (const l of [...this.listeners]) l();
  }
}
