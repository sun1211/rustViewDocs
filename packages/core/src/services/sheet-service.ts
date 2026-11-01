// Windowed sheet access with a band cache (the grid can have 17 billion addresses; never ship whole sheets).

import type { CellRange, CellView, SheetData, SheetHandle } from "../interfaces/engine.js";
import { GridMetrics, toTsv } from "../features/grid-view.js";
import { outOfRange } from "../errors/index.js";

const BAND = 64;

export class SheetService {
  private readonly geometry = new Map<string, GridMetrics>();
  private readonly bands = new Map<string, CellView[]>();
  private static readonly MAX_BANDS = 512;

  private sheetOf(h: SheetHandle, i: number): SheetData {
    if (!Number.isInteger(i) || i < 0 || i >= h.sheets.length) throw outOfRange("Sheet", i);
    return h.sheet(i);
  }

  metrics(docId: string, h: SheetHandle, sheet: number): GridMetrics {
    const k = `${docId}:${sheet}`;
    // Geometry is computed once per sheet and cached
    let m = this.geometry.get(k);
    if (!m) { m = new GridMetrics(this.sheetOf(h, sheet).geometry()); this.geometry.set(k, m); }
    return m;
  }

  /** Cells in a rectangular window, served from row bands of 64 rows each. */
  window(docId: string, h: SheetHandle, sheet: number, range: CellRange): CellView[] {
    const data = this.sheetOf(h, sheet);
    const out: CellView[] = [];
    // A window is assembled from fixed 64-row bands so scrolling by a few rows reuses cached bands
    for (let b = Math.floor(range.r0 / BAND); b <= Math.floor(range.r1 / BAND); b++) {
      const key = `${docId}:${sheet}:${b}`;
      let band = this.bands.get(key);
      // Cache hit: re-insert below to mark as most recently used
      // Cache miss: fetch the whole band once (all columns the sheet uses)
      if (band) { this.bands.delete(key); } else { band = data.window(b * BAND, b * BAND + BAND - 1, 0, Math.max(range.c1, data.used.cols)); }
      this.bands.set(key, band);
      // The band is larger than the request, so keep only cells inside the window
      for (const c of band) if (c.r >= range.r0 && c.r <= range.r1 && c.c >= range.c0 && c.c <= range.c1) out.push(c);
    }
    // Evict the least recently used band when over the cap
    while (this.bands.size > SheetService.MAX_BANDS) this.bands.delete(this.bands.keys().next().value!);
    return out;
  }

  copyRange(docId: string, h: SheetHandle, sheet: number, range: CellRange): string {
    return toTsv(this.window(docId, h, sheet, range), range);
  }

  drop(docId: string): void {
    for (const k of [...this.geometry.keys()]) if (k.startsWith(`${docId}:`)) this.geometry.delete(k);
    for (const k of [...this.bands.keys()]) if (k.startsWith(`${docId}:`)) this.bands.delete(k);
  }
}
