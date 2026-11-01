// Sheet viewport maths: prefix sums, visible window, frozen panes, hit tests, labels, copy.

import { MAX_COLS, MAX_ROWS } from "../domain/models.js";
import type { CellRange, CellView, SheetGeometry } from "../interfaces/engine.js";

export function colLabel(c: number): string {
  // Bijective base-26: A..Z, then AA..ZZ, so there is no "zero" digit; subtract 1 before each division
  let n = c + 1, s = "";
  // Peel the least significant letter off the end of the label
  while (n > 0) { const m = (n - 1) % 26; s = String.fromCharCode(65 + m) + s; n = Math.floor((n - 1) / 26); }
  return s;
}

export function parseColLabel(s: string): number | undefined {
  // Excel columns have at most three letters (XFD is the last), anything else is not a column
  if (!/^[A-Za-z]{1,3}$/.test(s)) return undefined;
  let n = 0;
  // Accumulate base-26 digits where A=1 ... Z=26
  for (const ch of s.toUpperCase()) n = n * 26 + (ch.charCodeAt(0) - 64);
  // Reject labels past XFD (16,384 columns); convert to a 0-based index otherwise
  return n - 1 < MAX_COLS ? n - 1 : undefined;
}

export function a1(r: number, c: number): string { return `${colLabel(c)}${r + 1}`; }

export function parseA1(ref: string): { r: number; c: number } | undefined {
  // Matches "B3", "$B$3": optional absolute markers, 1-3 column letters, then the row digits
  const m = /^\$?([A-Za-z]{1,3})\$?(\d{1,7})$/.exec(ref.trim());
  if (!m) return undefined;
  // Column letters -> 0-based index; the row is converted to 0-based just below
  const c = parseColLabel(m[1]!);
  const r = Number(m[2]) - 1;
  // Refuse addresses outside the 1,048,576 x 16,384 grid so callers never index out of range
  if (c === undefined || r < 0 || r >= MAX_ROWS) return undefined;
  return { r, c };
}

class Axis {
  private readonly prefix: Float64Array;
  constructor(private readonly sizes: ArrayLike<number>, private readonly dflt: number, private readonly hidden: Set<number>) {
    const n = sizes.length;
    this.prefix = new Float64Array(n + 1);
    // Prefix sums let us binary-search offsets instead of scanning every line
    for (let i = 0; i < n; i++) this.prefix[i + 1] = this.prefix[i]! + this.size(i);
  }
  size(i: number): number {
    // Hidden lines occupy no space, so offsets skip them automatically
    if (this.hidden.has(i)) return 0;
    return i < this.sizes.length ? this.sizes[i]! : this.dflt;
  }
  offset(i: number): number {
    const n = this.sizes.length;
    // Inside the explicit data: a direct lookup; beyond it every line has the default size
    if (i <= n) return this.prefix[i]!;
    return this.prefix[n]! + (i - n) * this.dflt;
  }
  /** Index whose span contains `pos`; hidden (zero-size) lines are skipped. */
  at(pos: number, max: number): number {
    // Scrolled before the origin: clamp to the first line
    if (pos <= 0) return 0;
    const n = this.sizes.length;
    // Past the explicit data: lines are all default-sized, so divide to find the index
    if (pos >= this.prefix[n]!) return Math.min(max - 1, n + Math.floor((pos - this.prefix[n]!) / this.dflt));
    // Binary search for the first line whose end offset is beyond pos (hidden lines have zero width and are skipped)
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
    // Build one axis per dimension from the engine geometry (px at 96 dpi)
    this.cols = new Axis(geo.colWidths, geo.defaultColW, new Set(geo.hiddenCols));
    this.rows = new Axis(geo.rowHeights, geo.defaultRowH, new Set(geo.hiddenRows));
    this.freezeRows = geo.freeze?.rows ?? 0;
    this.freezeCols = geo.freeze?.cols ?? 0;
    // Index small merges per cell for O(1) lookup; huge merges are found by scanning in mergeAt
    for (const m of geo.merges) {
      // Index only anchor-capable cells for small merges; large ones are resolved by scan in mergeAt.
      // Bound the index size so a hostile merge such as A1:XFD1048576 cannot allocate millions of entries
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
    // A merge anchor draws over the whole merged area, every other cell of the merge draws nothing
    const m = this.mergeAt(r, c);
    // Anchor cell: its rectangle spans from its own corner to the end of the merge
    if (m && m.r0 === r && m.c0 === c) {
      return { x: this.colX(c), y: this.rowY(r), w: this.colX(m.c1 + 1) - this.colX(c), h: this.rowY(m.r1 + 1) - this.rowY(r) };
    }
    // Plain cell: just its own column width and row height
    return { x: this.colX(c), y: this.rowY(r), w: this.colW(c), h: this.rowH(r) };
  }

  mergeAt(r: number, c: number): CellRange | undefined {
    // Fast path: the per-cell index built in the constructor
    const hit = this.mergeIndex.get(r * MAX_COLS + c);
    if (hit) return hit;
    // Slow path for merges too large to index: linear scan
    for (const m of this.geo.merges) {
      if (r >= m.r0 && r <= m.r1 && c >= m.c0 && c <= m.c1) return m;
    }
    return undefined;
  }

  /** Cells to fetch for a viewport (scrollable region only; frozen ranges come from `frozenRanges`). */
  visibleWindow(v: Viewport): CellRange {
    // Space left for the scrollable body once headers and frozen columns are removed
    const bodyW = v.width - this.rowHeaderWidth - this.colX(this.freezeCols);
    const bodyH = v.height - this.colHeaderHeight - this.rowY(this.freezeRows);
    // Scrolling moves only the unfrozen area, so the scroll offset starts after the frozen block
    const x0 = this.colX(this.freezeCols) + v.scrollX, y0 = this.rowY(this.freezeRows) + v.scrollY;
    // First and last visible line found by binary search (never scans the sheet)
    const c0 = this.cols.at(x0, MAX_COLS), r0 = this.rows.at(y0, MAX_ROWS);
    const c1 = this.cols.at(x0 + Math.max(0, bodyW), MAX_COLS), r1 = this.rows.at(y0 + Math.max(0, bodyH), MAX_ROWS);
    return { r0, c0, r1, c1 };
  }

  frozenRanges(v: Viewport): CellRange[] {
    // Frozen strips follow the horizontal/vertical scroll of the body, but stay pinned in the other axis
    const w = this.visibleWindow(v);
    const out: CellRange[] = [];
    // Top strip: frozen rows across the visible columns
    if (this.freezeRows > 0) out.push({ r0: 0, c0: w.c0, r1: this.freezeRows - 1, c1: w.c1 });
    // Left strip: frozen columns down the visible rows
    if (this.freezeCols > 0) out.push({ r0: w.r0, c0: 0, r1: w.r1, c1: this.freezeCols - 1 });
    // Corner: frozen rows AND columns, never scrolls
    if (this.freezeRows > 0 && this.freezeCols > 0) out.push({ r0: 0, c0: 0, r1: this.freezeRows - 1, c1: this.freezeCols - 1 });
    return out;
  }

  /** Cell under a point in viewport coordinates, or undefined over headers. */
  hitTest(v: Viewport, px: number, py: number): { r: number; c: number } | undefined {
    // Clicks on the row/column headers do not hit a cell
    if (px < this.rowHeaderWidth || py < this.colHeaderHeight) return undefined;
    const bx = px - this.rowHeaderWidth, by = py - this.colHeaderHeight;
    const fx = this.colX(this.freezeCols), fy = this.rowY(this.freezeRows);
    // Inside the frozen block the scroll offset does not apply
    const x = bx < fx ? bx : bx + v.scrollX;
    const y = by < fy ? by : by + v.scrollY;
    let r = this.rows.at(y, MAX_ROWS), c = this.cols.at(x, MAX_COLS);
    const m = this.mergeAt(r, c);
    // Clicking anywhere in a merge selects its anchor cell (top-left)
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
  // Guard: empty or absurdly large selections would allocate too much memory when copied
  if (rows <= 0 || cols <= 0 || rows * cols > 5_000_000) return "";
  // Dense grid of empty strings; sparse cells are dropped in afterwards
  const grid: string[][] = Array.from({ length: rows }, () => new Array<string>(cols).fill(""));
  for (const cell of cells) {
    // The window may contain cells outside the copied range; skip those
    if (cell.r < range.r0 || cell.r > range.r1 || cell.c < range.c0 || cell.c > range.c1) continue;
    // Tabs and newlines inside a cell would break the TSV structure, so they become spaces
    grid[cell.r - range.r0]![cell.c - range.c0] = cell.text.replace(/[\t\r\n]+/g, " ");
  }
  return grid.map((row) => row.join("\t")).join("\n");
}
