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
/** Tiles kept at once (about 520,000 cells): scrolling through a huge sheet must not end with the whole sheet in memory. */
export const MAX_CACHED_TILES = 256;

/** The tiles one fetched window filled: their position and the cell keys they added (to remove them again). */
interface TileCells { readonly tr: number; readonly tc: number; readonly keys: readonly number[] }

/** Holds everything the painter needs for one sheet of one document revision. */
export class SheetController {
  private readonly cells = new Map<number, CellView>();
  private readonly loaded = new Set<string>();
  /** Fetched tiles in least-recently-used order (a Map keeps insertion order; touching a tile re-inserts it). */
  private readonly tiles = new Map<string, TileCells>();
  /** The tiles the painter is looking at now: never evicted. */
  private visibleTiles: { readonly tr0: number; readonly tr1: number; readonly tc0: number; readonly tc1: number } | undefined;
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
  /** Tiles held now (bounded by `MAX_CACHED_TILES` plus the visible ones). */
  get tileCount(): number { return this.tiles.size; }
  /** Cells held now. */
  get cellCount(): number { return this.cells.size; }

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
    // 2. Remember which tiles are on screen (they are never evicted) and walk them (a screenful is a handful of tiles)
    const tr0 = Math.floor(range.firstRow / TILE_ROWS), tr1 = Math.floor(lastRow / TILE_ROWS), tc0 = Math.floor(range.firstCol / TILE_COLS), tc1 = Math.floor(lastCol / TILE_COLS);
    this.visibleTiles = { tr0, tr1, tc0, tc1 };
    for (let tr = tr0; tr <= tr1; tr++) {
      for (let tc = tc0; tc <= tc1; tc++) {
        // A tile already held is the most recently used now; a missing one is fetched
        const held = this.tiles.get(`${tr}:${tc}`);
        if (held) { this.tiles.delete(`${tr}:${tc}`); this.tiles.set(`${tr}:${tc}`, held); }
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
        // Store the cells by position so the painter reads them in O(1), and remember which ones this tile added
        const keys: number[] = [];
        for (const v of views) { const k = v.row * MAX_COLS + v.col; this.cells.set(k, v); keys.push(k); }
        this.loaded.add(key);
        this.tiles.set(key, { tr, tc, keys });
        this.inflight.delete(key);
        // Past the cap, the oldest tiles that are not on screen go (they are fetched again if the sheet scrolls back to them)
        this.evict();
        this.touch();
      },
      (err: unknown) => {
        // A cancelled tile is simply requested again the next time it is needed
        this.inflight.delete(key);
        if (!isCancelled(err)) this.loaded.add(key);
      },
    );
  }

  /** Drops the least recently used tiles above the cap, never one that is on screen. */
  private evict(): void {
    if (this.tiles.size <= MAX_CACHED_TILES) return;
    const v = this.visibleTiles;
    // A Map iterator tolerates deleting the entry it is on: the oldest tiles come first
    for (const [key, tile] of this.tiles) {
      if (this.tiles.size <= MAX_CACHED_TILES) return;
      // The visible tiles stay, however old
      if (v && tile.tr >= v.tr0 && tile.tr <= v.tr1 && tile.tc >= v.tc0 && tile.tc <= v.tc1) continue;
      for (const k of tile.keys) this.cells.delete(k);
      this.loaded.delete(key);
      this.tiles.delete(key);
    }
  }

  /** Marks new data and tells listeners. */
  private touch(): void {
    this.version += 1;
    for (const l of [...this.listeners]) l();
  }
}
