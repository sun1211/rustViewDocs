import { describe, expect, it } from "vitest";
import { GridMetrics, MAX_FORMULA_CHARS, a1, clipFormulaText, colLabel, defaultColCss, effectiveAlign, overflowColumns, parseA1, parseRangeRef, planGridWindow, rowPtToCss, shouldShowHashes, toTsv } from "../../src/features/grid-view/index.js";
import type { SheetGeometry } from "../../src/domain/sheet.js";

// Column 1 hidden, A2:C2 merged, one frozen row and column, headings hidden so viewport = sheet coordinates
const geo: SheetGeometry = {
  colWidthsCss: Float32Array.from([50, 0, 60]), rowHeightsCss: Float32Array.from([20, 20]), defaultColWidthCss: 64, defaultRowHeightCss: 20,
  hiddenCols: [1], hiddenRows: [], freeze: { rows: 1, cols: 1 }, merges: [{ firstRow: 1, firstCol: 0, lastRow: 1, lastCol: 2 }],
  showGridlines: true, showHeadings: false, rightToLeft: false, zoom: 1, usedRows: 2, usedCols: 3,
};
const m = new GridMetrics(geo);
const view = { scrollXCss: 0, scrollYCss: 0, widthCss: 500, heightCss: 500 };

describe("grid view", () => {
  it("[F-CORE-06] computes offsets with hidden lines and defaults beyond the data", () => {
    // Column 2 is hidden, so columns 2 and 3 start at the same x; past the data the default width applies
    expect(m.colX(2)).toBe(50);
    expect(m.colX(3)).toBe(110);
    expect(m.colX(10)).toBe(110 + 7 * 64);
    expect(m.rowY(5)).toBe(100);
  });
  it("[F-SHEET-03] spans merges from the anchor and empties covered cells", () => {
    // The merge anchor spans both columns; covered cells have zero width
    expect(m.cellRect(1, 0)).toEqual({ x: 0, y: 20, w: 110, h: 20 });
    expect(m.cellRect(1, 2).w).toBe(0);
    expect(m.hitTest(view, 90, 25)).toEqual({ row: 1, col: 0 });
  });
  it("[F-SHEET-03] keeps frozen strips pinned while the body scrolls", () => {
    // Scroll far: the body range moves but the frozen corner strip stays at A1
    const v = { ...view, scrollXCss: 1000, scrollYCss: 1000 };
    const r = m.visibleRange(v);
    expect(r.firstRow).toBeGreaterThan(1);
    const strips = m.frozenRanges(v);
    expect(strips).toHaveLength(3);
    expect(strips[2]).toEqual({ firstRow: 0, firstCol: 0, lastRow: 0, lastCol: 0 });
    // A click inside the frozen column ignores the horizontal scroll
    expect(m.hitTest(v, 10, 10)).toEqual({ row: 0, col: 0 });
  });
  it("[F-CORE-06] caps fetch windows at maxCellWindow", () => {
    const w = planGridWindow({ firstRow: 0, firstCol: 0, lastRow: 999, lastCol: 99 }, 50, 10, 10_000);
    expect((w.lastRow - w.firstRow + 1) * (w.lastCol - w.firstCol + 1)).toBeLessThanOrEqual(10_000);
  });
  it("[F-CORE-06] labels and references", () => {
    // Column labels to XFD; A1 parsing rejects row 0 and columns past XFD; ranges normalise
    expect([0, 25, 26, 701, 16383].map(colLabel)).toEqual(["A", "Z", "AA", "ZZ", "XFD"]);
    expect(parseA1("$B$3")).toEqual({ row: 2, col: 1 });
    expect(parseA1("A0")).toBeUndefined();
    expect(parseA1("XFE1")).toBeUndefined();
    expect(a1(0, 27)).toBe("AB1");
    expect(parseRangeRef("C5:A1")).toEqual({ firstRow: 0, firstCol: 0, lastRow: 4, lastCol: 2 });
  });
  it("[F-SHEET-03] overflow, hashes and general alignment follow Excel", () => {
    // Text overflows into empty neighbours; numbers too wide show ####; general alignment by type
    const empty = (_r: number, c: number): boolean => c > 0;
    // 50 + 0 (hidden) + 60 = 110 < 150, so the default-width column 3 is borrowed too
    expect(overflowColumns(m, 0, 0, 150, empty)).toBe(3);
    const num = { row: 0, col: 0, text: "123", numeric: true, styleId: 0 };
    expect(shouldShowHashes(num, 80, 50)).toBe(true);
    expect(effectiveAlign(num, "general")).toBe("right");
    expect(effectiveAlign({ ...num, numeric: false, text: "TRUE" }, "general")).toBe("center");
  });
  it("[F-CORE-06] converts units in one place", () => {
    expect(rowPtToCss(15)).toBe(20);
    expect(defaultColCss(8)).toBe(64);
  });
  it("[F-CORE-07] copies ranges as TSV without breaking the structure", () => {
    const cells = [{ row: 0, col: 0, text: "a", numeric: false, styleId: 0 }, { row: 1, col: 1, text: "b\tc", numeric: false, styleId: 0 }];
    expect(toTsv(cells, { firstRow: 0, firstCol: 0, lastRow: 1, lastCol: 1 })).toBe("a\t\n\tb c");
  });
});

describe("formula bar text", () => {
  it("[F-CORE-06] shows a cell's text whole, up to Excel's own per-cell limit", () => {
    // Scenario: a real cell holds at most 32,767 characters, so nothing a workbook can hold is cut
    const longest = "x".repeat(MAX_FORMULA_CHARS);
    expect(clipFormulaText(longest)).toBe(longest);
    // Line breaks (Alt+Enter in Excel) and short text pass through untouched
    expect(clipFormulaText("=SUM(A1:A9)")).toBe("=SUM(A1:A9)");
    expect(clipFormulaText("line 1\nline 2")).toBe("line 1\nline 2");
    expect(clipFormulaText("")).toBe("");
  });

  it("[F-CORE-06] cuts a crafted oversized text at the cap and never inside an emoji", () => {
    // Scenario: a crafted file with a text far over the limit must not reach the field whole
    expect(clipFormulaText("y".repeat(MAX_FORMULA_CHARS + 500))).toHaveLength(MAX_FORMULA_CHARS);
    // Regression guard: an emoji (two UTF-16 units) that straddles the cap would leave a lone high surrogate
    const straddling = "z".repeat(MAX_FORMULA_CHARS - 1) + "😀" + "tail";
    const cut = clipFormulaText(straddling);
    expect(cut).toBe("z".repeat(MAX_FORMULA_CHARS - 1));
  });
});
