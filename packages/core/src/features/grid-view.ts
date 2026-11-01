// Sheet viewport maths: prefix sums, visible window, frozen panes, hit tests, labels, copy.

import { MAX_COLS, MAX_ROWS } from "../domain/models.js";
import type { CellRange, CellView, SheetGeometry } from "../interfaces/engine.js";

export function colLabel(c: number): string {
  let n = c + 1, s = "";
  while (n > 0) { const m = (n - 1) % 26; s = String.fromCharCode(65 + m) + s; n = Math.floor((n - 1) / 26); }
  return s;
}

export function parseColLabel(s: string): number | undefined {
  if (!/^[A-Za-z]{1,3}$/.test(s)) return undefined;
  let n = 0;
  for (const ch of s.toUpperCase()) n = n * 26 + (ch.charCodeAt(0) - 64);
  return n - 1 < MAX_COLS ? n - 1 : undefined;
}

export function a1(r: number, c: number): string { return `${colLabel(c)}${r + 1}`; }

export function parseA1(ref: string): { r: number; c: number } | undefined {
  const m = /^\$?([A-Za-z]{1,3})\$?(\d{1,7})$/.exec(ref.trim());
  if (!m) return undefined;
  const c = parseColLabel(m[1]!);
  const r = Number(m[2]) - 1;
  if (c === undefined || r < 0 || r >= MAX_ROWS) return undefined;
  return { r, c };
}

class Axis {
  private readonly prefix: Float64Array;
  constructor(private readonly sizes: ArrayLike<number>, private readonly dflt: number, private readonly hidden: Set<number>) {
    const n = sizes.length;
    this.prefix = new Float64Array(n + 1);
    for (let i = 0; i < n; i++) this.prefix[i + 1] = this.prefix[i]! + this.size(i);
  }
  size(i: number): number {
    if (this.hidden.has(i)) return 0;
    return i < this.sizes.length ? this.sizes[i]! : this.dflt;
  }
  offset(i: number): number {
    const n = this.sizes.length;
    if (i <= n) return this.prefix[i]!;
    return this.prefix[n]! + (i - n) * this.dflt;
  }
  /** Index whose span contains `pos`; hidden (zero-size) lines are skipped. */
  at(pos: number, max: number): number {
    if (pos <= 0) return 0;
    const n = this.sizes.length;
    if (pos >= this.prefix[n]!) return Math.min(max - 1, n + Math.floor((pos - this.prefix[n]!) / this.dflt));
    let lo = 0, hi = n - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (this.prefix[mid + 1]! > pos) hi = mid; else lo = mid + 1;
    }
    return lo;
  }
}

export interface Viewport { scrollX: number; scrollY: number; width: number; height: number }

export class GridMetrics {
  private readonly cols: Axis;
  private readonly rows: Axis;
  readonly freezeRows: number;
  readonly freezeCols: number;
  private readonly mergeIndex = new Map<number, CellRange>();

  constructor(readonly geo: SheetGeometry, readonly rowHeaderWidth = 46, readonly colHeaderHeight = 20) {
    this.cols = new Axis(geo.colWidths, geo.defaultColW, new Set(geo.hiddenCols));
    this.rows = new Axis(geo.rowHeights, geo.defaultRowH, new Set(geo.hiddenRows));
    this.freezeRows = geo.freeze?.rows ?? 0;
    this.freezeCols = geo.freeze?.cols ?? 0;
    for (const m of geo.merges) {
      // Index only anchor-capable cells for small merges; large ones are resolved by scan in mergeAt.
      if ((m.r1 - m.r0 + 1) * (m.c1 - m.c0 + 1) <= 4096) {
        for (let r = m.r0; r <= m.r1; r++) for (let c = m.c0; c <= m.c1; c++) this.mergeIndex.set(r * MAX_COLS + c, m);
      }
    }
  }

  colX(c: number): number { return this.cols.offset(c); }
  rowY(r: number): number { return this.rows.offset(r); }
  colW(c: number): number { return this.cols.size(c); }
  rowH(r: number): number { return this.rows.size(r); }

  /** Rectangle of a cell, extended over its merge if it is the merge anchor. */
  cellRect(r: number, c: number): { x: number; y: number; w: number; h: number } {
    const m = this.mergeAt(r, c);
    if (m && m.r0 === r && m.c0 === c) {
      return { x: this.colX(c), y: this.rowY(r), w: this.colX(m.c1 + 1) - this.colX(c), h: this.rowY(m.r1 + 1) - this.rowY(r) };
    }
    return { x: this.colX(c), y: this.rowY(r), w: this.colW(c), h: this.rowH(r) };
  }

  mergeAt(r: number, c: number): CellRange | undefined {
    const hit = this.mergeIndex.get(r * MAX_COLS + c);
    if (hit) return hit;
    for (const m of this.geo.merges) {
      if (r >= m.r0 && r <= m.r1 && c >= m.c0 && c <= m.c1) return m;
    }
    return undefined;
  }

  /** Cells to fetch for a viewport (scrollable region only; frozen ranges come from `frozenRanges`). */
  visibleWindow(v: Viewport): CellRange {
    const bodyW = v.width - this.rowHeaderWidth - this.colX(this.freezeCols);
    const bodyH = v.height - this.colHeaderHeight - this.rowY(this.freezeRows);
    const x0 = this.colX(this.freezeCols) + v.scrollX, y0 = this.rowY(this.freezeRows) + v.scrollY;
    const c0 = this.cols.at(x0, MAX_COLS), r0 = this.rows.at(y0, MAX_ROWS);
    const c1 = this.cols.at(x0 + Math.max(0, bodyW), MAX_COLS), r1 = this.rows.at(y0 + Math.max(0, bodyH), MAX_ROWS);
    return { r0, c0, r1, c1 };
  }

  frozenRanges(v: Viewport): CellRange[] {
    const w = this.visibleWindow(v);
    const out: CellRange[] = [];
    if (this.freezeRows > 0) out.push({ r0: 0, c0: w.c0, r1: this.freezeRows - 1, c1: w.c1 });
    if (this.freezeCols > 0) out.push({ r0: w.r0, c0: 0, r1: w.r1, c1: this.freezeCols - 1 });
    if (this.freezeRows > 0 && this.freezeCols > 0) out.push({ r0: 0, c0: 0, r1: this.freezeRows - 1, c1: this.freezeCols - 1 });
    return out;
  }

  /** Cell under a point in viewport coordinates, or undefined over headers. */
  hitTest(v: Viewport, px: number, py: number): { r: number; c: number } | undefined {
    if (px < this.rowHeaderWidth || py < this.colHeaderHeight) return undefined;
    const bx = px - this.rowHeaderWidth, by = py - this.colHeaderHeight;
    const fx = this.colX(this.freezeCols), fy = this.rowY(this.freezeRows);
    const x = bx < fx ? bx : bx + v.scrollX;
    const y = by < fy ? by : by + v.scrollY;
    let r = this.rows.at(y, MAX_ROWS), c = this.cols.at(x, MAX_COLS);
    const m = this.mergeAt(r, c);
    if (m) { r = m.r0; c = m.c0; }
    return { r, c };
  }

  totalSize(used: { rows: number; cols: number }, extraRows = 20, extraCols = 5): { w: number; h: number } {
    return { w: this.colX(used.cols + extraCols), h: this.rowY(used.rows + extraRows) };
  }
}

/**
 * Whether a text cell may spill into empty neighbours: left-aligned text, no wrap, not numeric.
 * Returns how many empty columns to the right it may cover given its measured width.
 */
export function overflowColumns(m: GridMetrics, r: number, c: number, textWidth: number, isEmpty: (r: number, c: number) => boolean): number {
  let avail = m.colW(c), n = 0;
  while (avail < textWidth && c + n + 1 < MAX_COLS && isEmpty(r, c + n + 1)) { n++; avail += m.colW(c + n); }
  return n;
}

/** Excel shows #### when a number does not fit its column. */
export function shouldShowHashes(numeric: boolean, textWidth: number, colWidth: number): boolean {
  return numeric && textWidth > colWidth;
}

export function toTsv(cells: CellView[], range: CellRange): string {
  const rows = range.r1 - range.r0 + 1, cols = range.c1 - range.c0 + 1;
  if (rows <= 0 || cols <= 0 || rows * cols > 5_000_000) return "";
  const grid: string[][] = Array.from({ length: rows }, () => new Array<string>(cols).fill(""));
  for (const cell of cells) {
    if (cell.r < range.r0 || cell.r > range.r1 || cell.c < range.c0 || cell.c > range.c1) continue;
    grid[cell.r - range.r0]![cell.c - range.c0] = cell.text.replace(/[\t\r\n]+/g, " ");
  }
  return grid.map((row) => row.join("\t")).join("\n");
}
