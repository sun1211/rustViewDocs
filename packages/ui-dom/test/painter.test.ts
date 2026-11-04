import { describe, expect, it } from "vitest";
import type { CellView, SheetGeometry, StyleRecord } from "@viewdocs/core/domain";
import { GridMetrics, MAX_COLS } from "@viewdocs/core/features";
import { paintSheet, type SheetPalette } from "../src/viewers/sheet-painter.js";

const palette: SheetPalette = { page: "#ffffff", ink: "#111111", header: "#f8f9fa", headerInk: "#5f6368", border: "#dadce0", gridline: "#e0e0e0", accent: "#1a73e8", accentTint: "#e8f0fe", hit: "#fff475", hitCurrent: "#ff9632", font: "sans-serif" };
const style: StyleRecord = { font: { name: "Carlito", size: 11, bold: false, italic: false, underline: "none", strike: false, color: "#000000" }, borders: {}, align: { h: "general", v: "center", wrap: false, shrink: false, indent: 0, rotation: 0 }, numFmt: "General" };

/** A canvas context that records what was drawn (text with positions, fills by colour, strokes). */
function recorder() {
  // Every drawing call is recorded with the fill and stroke colour in effect when it happened
  const calls: { op: string; args: unknown[]; fill: string; stroke: string }[] = [];
  const state: Record<string, unknown> = { fillStyle: "", strokeStyle: "", font: "12px sans-serif", textAlign: "left", textBaseline: "alphabetic", globalAlpha: 1, lineWidth: 1 };
  const ctx = new Proxy({} as Record<string, unknown>, {
    get(_t, prop: string) {
      if (prop in state) return state[prop];
      if (prop === "measureText") return (text: string) => ({ width: text.length * 7 });
      // Every other member is a drawing method: record it with the colours in effect
      return (...args: unknown[]) => { calls.push({ op: prop, args, fill: String(state.fillStyle), stroke: String(state.strokeStyle) }); };
    },
    set(_t, prop: string, value: unknown) { state[prop] = value; return true; },
  }) as unknown as CanvasRenderingContext2D;
  return { ctx, calls, texts: () => calls.filter((c) => c.op === "fillText").map((c) => ({ text: String(c.args[0]), x: Number(c.args[1]), y: Number(c.args[2]) })) };
}

/** A geometry with 1,000 rows and 12 columns, the first row frozen. */
function geometry(over: Partial<SheetGeometry> = {}): SheetGeometry {
  return { colWidthsCss: new Float32Array(0), rowHeightsCss: new Float32Array(0), defaultColWidthCss: 80, defaultRowHeightCss: 20, hiddenCols: [], hiddenRows: [], freeze: { rows: 1, cols: 0 }, merges: [], showGridlines: true, showHeadings: true, rightToLeft: false, zoom: 1, usedRows: 1000, usedCols: 12, ...over };
}

/** Cells are generated on demand: "r{row}c{col}" text, numbers in column 2. */
const cellAt = (row: number, col: number): CellView | undefined => (row < 1000 && col < 12 ? { row, col, text: col === 2 ? String(row * 1000) : `r${row}c${col}`, numeric: col === 2, styleId: 0 } : undefined);

function paint(over: Partial<Parameters<typeof paintSheet>[0]> & { geo?: SheetGeometry } = {}) {
  // Defaults describe a 400 x 220 viewport on the first rows with one selected cell
  const rec = recorder();
  paintSheet({
    ctx: rec.ctx, width: 400, height: 220, scrollX: 0, scrollY: 0, metrics: new GridMetrics(over.geo ?? geometry()), styles: [style], cellAt, objects: undefined, images: new Map(), palette,
    showGridlines: true, active: { row: 3, col: 1 }, range: { firstRow: 3, firstCol: 1, lastRow: 3, lastCol: 1 }, hits: new Set(), currentHit: undefined, ...over,
  });
  return rec;
}

describe("sheet painter", () => {
  // Scenario: sheet painter
  // Arrange the inputs, act, then assert on what a user or caller can observe
  it("[F-UI-13] draws only the cells in the viewport, however large the sheet is", () => {
    const { texts } = paint({ scrollY: 5000 });
    const drawn = texts().filter((t) => /^r\d+c\d+$/.test(t.text));
    // A 220 px viewport shows about ten 20 px rows, so far fewer than the 1,000 rows of the sheet
    const rows = new Set(drawn.map((t) => t.text.match(/^r(\d+)/)?.[1]));
    expect(rows.size).toBeGreaterThan(5);
    expect(rows.size).toBeLessThan(16);
    // They are the rows around the scroll offset, not the first rows
    expect(Number([...rows][1])).toBeGreaterThan(240);
  });

  it("[F-UI-13] keeps the frozen header row on screen while the body scrolls", () => {
    const { texts } = paint({ scrollY: 5000 });
    // Row 0 text sits at the top (below the 20 px column headings) although the body is scrolled far down
    const header = texts().find((t) => t.text === "r0c0");
    expect(header).toBeDefined();
    expect(header?.y).toBeLessThan(45);
  });

  it("[F-UI-13] draws column letters and row numbers as headings", () => {
    const labels = paint().texts().map((t) => t.text);
    for (const l of ["A", "B", "C", "1", "2"]) expect(labels).toContain(l);
    // Sheets that hide their headings get none
    const hidden = paint({ geo: geometry({ showHeadings: false }) }).texts().map((t) => t.text);
    expect(hidden).not.toContain("A");
  });

  it("[F-UI-13] numbers that do not fit their column show hashes, like Excel", () => {
    // Scenario: numbers that do not fit their column show hashes, like Excel
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const narrow = geometry({ colWidthsCss: new Float32Array([80, 80, 30]), rowHeightsCss: new Float32Array(0) });
    const text = paint({ geo: narrow }).texts().map((t) => t.text);
    expect(text.some((t) => /^#+$/.test(t))).toBe(true);
    expect(text).not.toContain("1000");
  });

  it("[F-UI-13] marks search hits yellow and the current hit orange, and outlines the active cell in the accent colour", () => {
    // Scenario: marks search hits yellow and the current hit orange, and outlines the active cell in the accent colour
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const { calls } = paint({ hits: new Set([3 * MAX_COLS + 0, 4 * MAX_COLS + 0]), currentHit: 3 * MAX_COLS + 0 });
    const fills = calls.filter((c) => c.op === "fillRect").map((c) => c.fill);
    expect(fills).toContain(palette.hit);
    expect(fills).toContain(palette.hitCurrent);
    expect(calls.some((c) => c.op === "strokeRect" && c.stroke === palette.accent)).toBe(true);
  });

  it("[F-UI-13] gridlines can be turned off, and a selected range is tinted without hiding its text", () => {
    // Scenario: gridlines can be turned off, and a selected range is tinted without hiding its text
    // Arrange the inputs, act, then assert on what a user or caller can observe
    const on = paint().calls.filter((c) => c.op === "fillRect" && c.fill === palette.gridline).length;
    const off = paint({ showGridlines: false }).calls.filter((c) => c.op === "fillRect" && c.fill === palette.gridline).length;
    expect(on).toBeGreaterThan(50);
    expect(off).toBe(0);
    const range = paint({ range: { firstRow: 2, firstCol: 1, lastRow: 5, lastCol: 3 } });
    // The wash is translucent (alpha below 1 while it is drawn), so the cell text stays readable
    expect(range.calls.some((c) => c.op === "fillRect" && c.fill === palette.accent)).toBe(true);
    expect(range.texts().some((t) => t.text === "r3c1")).toBe(true);
  });
});
