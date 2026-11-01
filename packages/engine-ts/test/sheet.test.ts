// Sheet engine features (F-SHEET-*).
import { describe, expect, it } from "vitest";
import type { CellView, SheetHandle } from "@viewdocs/core";
import { xlsx, xlsxFeatures } from "./fixtures/ooxml.js";
import { csv, ods } from "./fixtures/text-formats.js";
import { xls, xlsb } from "./fixtures/binary.js";
import { openBytes } from "./helpers.js";

const book = async (name: string, bytes: Uint8Array): Promise<SheetHandle> => (await openBytes(name, bytes)) as SheetHandle;
const all = { firstRow: 0, firstCol: 0, lastRow: 50, lastCol: 20 };
const at = (cells: readonly CellView[], r: number, c: number): CellView | undefined => cells.find((x) => x.row === r && x.col === c);

describe("sheets", () => {
  it("[F-SHEET-01] [F-SHEET-02] [F-SHEET-04] values through number formats and styles", async () => {
    const h = await book("a.xlsx", xlsx());
    // Sheet names and visibility come from the workbook part
    expect(h.sheets.map((s) => [s.name, s.visibility])).toEqual([["Data", "visible"], ["Hidden", "hidden"]]);
    const c = h.window(0, all);
    // Currency, date and percent formats, and error values
    expect(at(c, 1, 1)?.text).toBe("$1,234.50");
    expect(at(c, 1, 2)?.text).toBe("3/15/2023");
    expect(at(c, 2, 2)?.text).toBe("25.60%");
    expect(at(c, 4, 0)?.error).toBe("#DIV/0!");
    // Cell style records carry the font
    expect(h.styles()[at(c, 0, 0)!.styleId]?.font.bold).toBe(true);
  });

  it("[F-SHEET-03] geometry: widths, heights, freeze, merges, gridlines", async () => {
    const g = (await book("a.xlsx", xlsx())).geometry(0);
    // Custom width/height, frozen panes, merged range and gridlines off
    expect(g.colWidthsCss[0]).toBe(140);
    expect(g.rowHeightsCss[1]).toBe(40);
    expect(g.freeze).toEqual({ rows: 1, cols: 1 });
    expect(g.merges).toEqual([{ firstRow: 5, firstCol: 0, lastRow: 6, lastCol: 1 }]);
    expect(g.showGridlines).toBe(false);
  });

  it("[F-SHEET-05] conditional formats: cell value, colour scale, icon sets, expressions", async () => {
    const c1 = (await book("a.xlsx", xlsx())).window(0, all);
    // Cell-value rule fill and colour-scale fill
    expect(at(c1, 1, 1)?.cf?.fill).toBe("#ffc7ce");
    expect(at(c1, 1, 2)?.cf?.scaleFill).toBe("#00ff00");
    const c2 = (await book("f.xlsx", xlsxFeatures())).window(0, all);
    // 10 → lowest icon, 50 → highest; expression MOD(A,20)=0 is bold for 20 and 40
    expect(at(c2, 1, 0)?.cf?.icon).toEqual({ set: "3Arrows", index: 0 });
    expect(at(c2, 5, 0)?.cf?.icon).toEqual({ set: "3Arrows", index: 2 });
    expect(at(c2, 2, 0)?.cf?.bold).toBe(true);
    expect(at(c2, 1, 0)?.cf?.bold).toBeUndefined();
  });

  it("[F-SHEET-06] [F-SHEET-07] [F-SHEET-08] [F-SHEET-09] objects: links, comments-free sheet, charts, images, sparklines, tables, filters, outline", async () => {
    // External and internal links, one picture, a titled chart and a sparkline
    const o = (await book("a.xlsx", xlsx())).objects(0);
    expect(o.links.map((l) => l.target)).toEqual(["https://example.com/x", "Hidden!A1"]);
    expect(o.images).toHaveLength(1);
    expect(o.charts[0]?.title).toBe("Sales");
    expect(o.charts[0]!.drawing.items.length).toBeGreaterThan(5);
    expect(o.sparklines[0]).toMatchObject({ row: 1, col: 3, kind: "column", values: [1234.5, 10] });
    // Tables, autofilter and row outline from the feature workbook
    const f = (await book("f.xlsx", xlsxFeatures())).objects(0);
    expect(f.tables).toEqual([{ name: "Quantities", range: { firstRow: 0, firstCol: 0, lastRow: 5, lastCol: 1 }, headerRow: true, style: "TableStyleMedium2" }]);
    expect(f.autoFilters).toHaveLength(1);
    expect(f.outline.rows.map((r) => r.index)).toEqual([4, 5]);
  });

  it("[F-SHEET-10] [F-SHEET-11] recalculation is on request: shared formulas, names, lookups and text functions", async () => {
    const h = await book("f.xlsx", xlsxFeatures());
    // Before recalc: the file's cached (stale) values; shared formulas still show their own text
    expect(h.cellInfo(0, 3, 1)).toMatchObject({ formula: "=A4*2", text: "0" });
    // Recalculation evaluates shared formulas, defined names, lookups and dates
    await h.recalc!();
    const c = h.window(0, all);
    expect(at(c, 3, 1)?.text).toBe("60");
    expect(at(c, 0, 2)?.text).toBe("150");
    expect(at(c, 0, 3)?.text).toBe("60");
    expect(at(c, 0, 4)?.text).toBe("2024-02-29");
  });

  it("[F-SHEET-13] reads .ods, .xls and .xlsb", async () => {
    // ODS repeated rows stretch to row 1,000,001; the window reaches it
    const o = await book("a.ods", ods());
    // A million repeated empty rows only advance the row counter (no cells are materialised)
    const oc = [...o.window(0, all), ...o.window(0, { firstRow: 999_990, firstCol: 0, lastRow: 1_000_010, lastCol: 5 })];
    expect(at(oc, 0, 1)?.text).toBe("12.50");
    expect(oc.find((x) => x.text === "25%")?.row).toBe(1_000_001);
    expect(o.cellInfo(0, 1_000_001, 1).formula).toBe("=B1*2");
    // BIFF8 .xls and binary .xlsb cells
    const x = (await book("a.xls", xls())).window(0, all);
    expect([at(x, 0, 0)?.text, at(x, 0, 1)?.text, at(x, 1, 0)?.text, at(x, 1, 1)?.text, at(x, 2, 0)?.text]).toEqual(["Hello", "World", "3.25", "42", "TRUE"]);
    const b = (await book("a.xlsb", xlsb())).window(0, all);
    expect([at(b, 0, 0)?.text, at(b, 0, 1)?.text]).toEqual(["Bin text", "7.5"]);
  });

  it("[F-SHEET-14] find and cell info; CSV values", async () => {
    const h = await book("a.xlsx", xlsx());
    // Find matches the display text case-insensitively; CSV quoted commas and numbers survive
    expect(await h.find("beta", {})).toEqual([{ kind: "cell", sheet: 0, row: 2, col: 0, text: "Beta" }]);
    expect(h.cellInfo(0, 3, 1).formula).toBe("=SUM(B2:B3)");
    const c = (await book("a.csv", csv())).window(0, all);
    expect(at(c, 1, 0)?.text).toBe("Smith, J");
    expect(at(c, 1, 1)?.numeric).toBe(true);
  });
});
