// Sheet viewport maths (GridCraft ui-egui grid rules, reference only): prefix sums, visible window, frozen panes,
// merges and hit testing. All positions are CSS px from the sheet origin.

import type { CellRange, SheetGeometry } from "../../domain/sheet.js";
import type { RectCss } from "../../domain/units.js";
import { MAX_COLS, MAX_ROWS } from "./labels.js";

/** One axis (rows or columns) with prefix sums over its explicit sizes. */
class Axis {
  private readonly prefix: Float64Array;
  constructor(private readonly sizes: ArrayLike<number>, private readonly dflt: number, private readonly hidden: ReadonlySet<number>) {
    const n = sizes.length;
    // Prefix sums let offsets and lookups use binary search instead of scanning
    this.prefix = new Float64Array(n + 1);
    for (let i = 0; i < n; i++) this.prefix[i + 1] = this.prefix[i]! + this.size(i);
  }
  /** Size of one line; hidden lines are zero so offsets skip them. */
  size(i: number): number {
    if (this.hidden.has(i)) return 0;
    return i < this.sizes.length ? this.sizes[i]! : this.dflt;
  }
  /** Start offset of a line. */
  offset(i: number): number {
    const n = this.sizes.length;
    // Inside the explicit data: direct lookup; beyond it every line has the default size
    if (i <= n) return this.prefix[i]!;
    return this.prefix[n]! + (i - n) * this.dflt;
  }
  /** Index whose span contains `pos` (hidden lines are skipped). */
  at(pos: number, max: number): number {
    if (pos <= 0) return 0;
    const n = this.sizes.length;
    // Past the explicit data: default-sized lines, so divide
    if (pos >= this.prefix[n]!) return Math.min(max - 1, n + Math.floor((pos - this.prefix[n]!) / this.dflt));
    // Binary search for the first line whose end is beyond pos
    let lo = 0, hi = n - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (this.prefix[mid + 1]! > pos) hi = mid; else lo = mid + 1;
    }
    return lo;
  }
}

/** Scroll position and viewport size in CSS px. */
export interface GridViewport { readonly scrollXCss: number; readonly scrollYCss: number; readonly widthCss: number; readonly heightCss: number }

/** Geometry helper built once per sheet geometry. */
export class GridMetrics {
  private readonly cols: Axis;
  private readonly rows: Axis;
  /** Frozen rows/columns (0 when not frozen). */
  readonly freezeRows: number;
  readonly freezeCols: number;
  private readonly mergeIndex = new Map<number, CellRange>();

  constructor(readonly geo: SheetGeometry, readonly rowHeaderWidthCss = 46, readonly colHeaderHeightCss = 20) {
    // Headings take no space when the sheet hides them
    if (!geo.showHeadings) { this.rowHeaderWidthCss = 0; this.colHeaderHeightCss = 0; }
    this.cols = new Axis(geo.colWidthsCss, geo.defaultColWidthCss, new Set(geo.hiddenCols));
    this.rows = new Axis(geo.rowHeightsCss, geo.defaultRowHeightCss, new Set(geo.hiddenRows));
    this.freezeRows = geo.freeze?.rows ?? 0;
    this.freezeCols = geo.freeze?.cols ?? 0;
    // Index small merges per cell; a hostile merge like A1:XFD1048576 must not allocate millions of entries
    for (const m of geo.merges) {
      if ((m.lastRow - m.firstRow + 1) * (m.lastCol - m.firstCol + 1) > 4096) continue;
      for (let r = m.firstRow; r <= m.lastRow; r++) for (let c = m.firstCol; c <= m.lastCol; c++) this.mergeIndex.set(r * MAX_COLS + c, m);
    }
  }

  /** Column start in CSS px. */
  colX(c: number): number { return this.cols.offset(c); }
  /** Row start in CSS px. */
  rowY(r: number): number { return this.rows.offset(r); }
  /** Column width (0 when hidden). */
  colW(c: number): number { return this.cols.size(c); }
  /** Row height (0 when hidden). */
  rowH(r: number): number { return this.rows.size(r); }

  /** The merge containing a cell, if any. */
  mergeAt(r: number, c: number): CellRange | undefined {
    // Fast path: the per-cell index
    const hit = this.mergeIndex.get(r * MAX_COLS + c);
    if (hit) return hit;
    // Slow path for merges too large to index
    for (const m of this.geo.merges) if (r >= m.firstRow && r <= m.lastRow && c >= m.firstCol && c <= m.lastCol) return m;
    return undefined;
  }

  /** A cell's rectangle; a merge anchor spans the whole merge, other cells of a merge are empty (w = h = 0). */
  cellRect(r: number, c: number): RectCss {
    const m = this.mergeAt(r, c);
    // Anchor: from its own corner to the end of the merge
    if (m && m.firstRow === r && m.firstCol === c) return { x: this.colX(c), y: this.rowY(r), w: this.colX(m.lastCol + 1) - this.colX(c), h: this.rowY(m.lastRow + 1) - this.rowY(r) };
    // Covered cell: drawn by the anchor
    if (m) return { x: this.colX(c), y: this.rowY(r), w: 0, h: 0 };
    return { x: this.colX(c), y: this.rowY(r), w: this.colW(c), h: this.rowH(r) };
  }

  /** Cells of the scrollable body visible in the viewport (frozen strips come from `frozenRanges`). */
  visibleRange(v: GridViewport): CellRange {
    // The scroll offset starts after the frozen block: only the unfrozen area scrolls
    const bodyW = v.widthCss - this.rowHeaderWidthCss - this.colX(this.freezeCols);
    const bodyH = v.heightCss - this.colHeaderHeightCss - this.rowY(this.freezeRows);
    const x0 = this.colX(this.freezeCols) + v.scrollXCss, y0 = this.rowY(this.freezeRows) + v.scrollYCss;
    // First and last visible lines by binary search
    return {
      firstRow: this.rows.at(y0, MAX_ROWS), firstCol: this.cols.at(x0, MAX_COLS),
      lastRow: this.rows.at(y0 + Math.max(0, bodyH), MAX_ROWS), lastCol: this.cols.at(x0 + Math.max(0, bodyW), MAX_COLS),
    };
  }

  /** Frozen strips for the viewport: top rows, left columns and the fixed corner. */
  frozenRanges(v: GridViewport): readonly CellRange[] {
    const w = this.visibleRange(v);
    const out: CellRange[] = [];
    // Top strip follows horizontal scroll; left strip follows vertical scroll; the corner never scrolls
    if (this.freezeRows > 0) out.push({ firstRow: 0, firstCol: w.firstCol, lastRow: this.freezeRows - 1, lastCol: w.lastCol });
    if (this.freezeCols > 0) out.push({ firstRow: w.firstRow, firstCol: 0, lastRow: w.lastRow, lastCol: this.freezeCols - 1 });
    if (this.freezeRows > 0 && this.freezeCols > 0) out.push({ firstRow: 0, firstCol: 0, lastRow: this.freezeRows - 1, lastCol: this.freezeCols - 1 });
    return out;
  }

  /** Cell under a viewport point, or undefined over the headings. Merged cells resolve to their anchor. */
  hitTest(v: GridViewport, xCss: number, yCss: number): { readonly row: number; readonly col: number } | undefined {
    if (xCss < this.rowHeaderWidthCss || yCss < this.colHeaderHeightCss) return undefined;
    const bx = xCss - this.rowHeaderWidthCss, by = yCss - this.colHeaderHeightCss;
    // Inside the frozen block the scroll offset does not apply
    const x = bx < this.colX(this.freezeCols) ? bx : bx + v.scrollXCss;
    const y = by < this.rowY(this.freezeRows) ? by : by + v.scrollYCss;
    let row = this.rows.at(y, MAX_ROWS), col = this.cols.at(x, MAX_COLS);
    // A click anywhere inside a merge selects its anchor
    const m = this.mergeAt(row, col);
    if (m) { row = m.firstRow; col = m.firstCol; }
    return { row, col };
  }

  /** Scrollable content size: the used area plus a margin of empty rows and columns. */
  contentSize(extraRows = 20, extraCols = 5): { readonly w: number; readonly h: number } {
    return { w: this.colX(this.geo.usedCols + extraCols), h: this.rowY(this.geo.usedRows + extraRows) };
  }
}
