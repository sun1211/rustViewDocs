// [F-SHEET-11] Formula parser, printer and function library (used only by on-request recalculation).
import { describe, expect, it } from "vitest";
import { parseFormula, printNode, shiftNode } from "../src/sheet/formula/ast.js";
import { evaluate, rawToScalar, type EvalCtx } from "../src/sheet/formula/eval.js";
import { FErr } from "../src/sheet/formula/value.js";
import { FUNCTIONS } from "../src/sheet/formula/functions.js";
import { emptySheet, setCell, BASE_STYLE, type WorkbookModel } from "../src/sheet/model.js";
import { recalcWorkbook } from "../src/sheet/formula/recalc.js";

// A small workbook: A1:A5 = 1..5, B1:B5 = names, C1 = "2024-01-31" as a serial
const sheet = emptySheet("S");
[1, 2, 3, 4, 5].forEach((v, i) => { setCell(sheet, i, 0, { raw: { t: "n", v }, style: 0 }); setCell(sheet, i, 1, { raw: { t: "s", v: ["apple", "banana", "cherry", "date", "elder"][i]! }, style: 0 }); });
const wb: WorkbookModel = { sheets: [{ meta: { name: "S", visibility: "visible" }, model: sheet }], styles: [BASE_STYLE], names: new Map([["fruit", "S!$B$1:$B$5"]]), date1904: false, warnings: new Map(), sourceFormat: "xlsx" };
const ctx: EvalCtx = { wb, sheet: "S", row: 9, col: 9, fns: FUNCTIONS, now: () => Date.UTC(2026, 10, 1, 12), cell: (_s, r, c) => { const x = sheet.rows.get(r)?.get(c); return x ? rawToScalar(x.raw) : undefined; } };
const ev = (f: string): unknown => { const v = evaluate(parseFormula(f), ctx); return v instanceof FErr ? v.code : v; };

describe("[F-SHEET-11] formulas", () => {
  it.each([
    // Operators, aggregates, criteria, lookups, logic, rounding, text, dates, finance and names
    ["1+2*3", 7], ["-2^2", 4], ["(1+2)*3", 9], ["10%", 0.1], ['"a"&"b"', "ab"], ["1/0", "#DIV/0!"], ["NOPE(1)", "#NAME?"],
    ["SUM(A1:A5)", 15], ["AVERAGE(A1:A5)", 3], ["MAX(A1:A5,10)", 10], ["COUNTIF(A1:A5,\">2\")", 3], ["SUMIF(B1:B5,\"*e*\",A1:A5)", 1 + 4 + 5 + 3],
    ["SUMPRODUCT((A1:A5>2)*A1:A5)", 12], ["VLOOKUP(\"cherry\",{1,\"x\";2,\"y\"},2,FALSE)", "#N/A"], ["INDEX(B1:B5,MATCH(4,A1:A5,0))", "date"],
    ["XLOOKUP(\"date\",B1:B5,A1:A5)", 4], ["IF(A1>0,\"pos\",\"neg\")", "pos"], ["IFERROR(1/0,\"oops\")", "oops"], ["AND(TRUE,A1=1)", true],
    ["ROUND(2.345,2)", 2.35], ["ROUND(1.005,2)", 1.01], ["ROUNDDOWN(-2.7,0)", -2], ["MOD(-7,3)", 2], ["LEFT(\"Hello\",2)&MID(\"Hello\",3,2)", "Hell"],
    ["SUBSTITUTE(\"a-b-c\",\"-\",\"+\",2)", "a-b+c"], ["PROPER(\"hello WORLD\")", "Hello World"], ["TEXT(1234.5,\"#,##0.00\")", "1,234.50"],
    ["DATE(2024,2,29)-DATE(2024,1,31)", 29], ["YEAR(DATE(2023,13,1))", 2024], ["EOMONTH(DATE(2024,1,15),1)-DATE(2024,1,1)", 59], ["WEEKDAY(DATE(2024,1,1))", 2],
    ["DATEDIF(DATE(2020,5,10),DATE(2024,3,1),\"Y\")", 3], ["PMT(0,10,1000)", -100], ["SUM(fruit)", 0], ["COUNTA(fruit)", 5], ["ROWS(A1:A5)", 5],
    ["STDEV.S(A1:A5)", Math.sqrt(2.5)], ["MEDIAN(A1:A5)", 3], ["LARGE(A1:A5,2)", 4], ["TODAY()", 46327],
  ])("%s → %s", (f, want) => {
    // Numbers compare with a tolerance; everything else exactly
    const got = ev(f);
    if (typeof want === "number" && typeof got === "number") expect(got).toBeCloseTo(want, 9); else expect(got).toBe(want);
  });

  it("shifts relative references (shared formulas) and prints them back", () => {
    // Relative parts move, absolute parts stay; sheet names keep their quoting
    expect(printNode(shiftNode(parseFormula("A1*2+$B$1+SUM(A1:C3)"), 2, 1))).toBe("B3*2+$B$1+SUM(B3:D5)");
    expect(printNode(parseFormula("(1+2)*3"))).toBe("(1+2)*3");
    expect(printNode(parseFormula("'My Sheet'!A1+Sheet2!$B$2"))).toBe("'My Sheet'!A1+Sheet2!$B$2");
  });

  it("rejects hostile formulas without crashing", () => {
    // Deep nesting and absurd lengths throw instead of overflowing
    expect(() => parseFormula("(".repeat(10_000))).toThrow();
    expect(() => parseFormula("x".repeat(10_000))).toThrow();
    // A whole-column reference over an empty area stays bounded
    expect(ev("SUM(A:A)")).toBe(15);
  });
});

describe("[F-SHEET-11] dynamic arrays", () => {
  /** A one-sheet workbook from (row, col, raw or formula) entries. */
  const book = (cellsIn: [number, number, number | string][]): WorkbookModel => {
    const m = emptySheet("T");
    for (const [r, c, v] of cellsIn) setCell(m, r, c, typeof v === "string" && v.startsWith("=") ? { raw: { t: "n", v: 0 }, style: 0, formula: v.slice(1) } : { raw: typeof v === "number" ? { t: "n", v } : { t: "s", v }, style: 0 });
    return { sheets: [{ meta: { name: "T", visibility: "visible" }, model: m }], styles: [BASE_STYLE], names: new Map(), date1904: false, warnings: new Map(), sourceFormat: "xlsx" };
  };
  /** Raw value of a cell after recalculation. */
  const at = (w: WorkbookModel, r: number, c: number): unknown => { const x = w.sheets[0]!.model.rows.get(r)?.get(c)?.raw; return x && "v" in x ? x.v : undefined; };

  it("spills an array result into the cells below and to the right", () => {
    // A1:A3 = 1..3; C1 = A1:A3*10 spills down; E1 = an array constant spills across and down
    const w = book([[0, 0, 1], [1, 0, 2], [2, 0, 3], [0, 2, "=A1:A3*10"], [0, 4, "={1,2;3,4}"]]);
    recalcWorkbook(w, undefined, () => 0, () => false);
    expect([at(w, 0, 2), at(w, 1, 2), at(w, 2, 2)]).toEqual([10, 20, 30]);
    expect([at(w, 0, 4), at(w, 0, 5), at(w, 1, 4), at(w, 1, 5)]).toEqual([1, 2, 3, 4]);
    // Formulas below can read spilled values
    const w2 = book([[0, 0, 1], [1, 0, 2], [0, 1, "=A1:A2+1"], [5, 1, "=SUM(B1:B2)"]]);
    recalcWorkbook(w2, undefined, () => 0, () => false);
    expect(at(w2, 5, 1)).toBe(5);
  });

  it("shows #SPILL! when the spill range is occupied, and clears old spills on the next pass", () => {
    // C1 = A1:A2 would spill into C2, which holds text
    const w = book([[0, 0, 1], [1, 0, 2], [0, 2, "=A1:A2"], [1, 2, "in the way"]]);
    recalcWorkbook(w, undefined, () => 0, () => false);
    expect(at(w, 0, 2)).toBe("#SPILL!");
    expect(at(w, 1, 2)).toBe("in the way");
    // Without the blocker the result spills; a second pass does not see its own spill as a blocker
    // Remove the blocker; two passes prove the old spill is cleared first
    w.sheets[0]!.model.rows.get(1)!.delete(2);
    recalcWorkbook(w, undefined, () => 0, () => false);
    recalcWorkbook(w, undefined, () => 0, () => false);
    expect([at(w, 0, 2), at(w, 1, 2)]).toEqual([1, 2]);
  });
});
