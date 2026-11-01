import { describe, expect, it } from "vitest";
import { formatValue, isDateFormat, generalNumber } from "../src/sheet/numfmt.js";

const f = (v: number | string, code: string, date1904 = false) => formatValue(v, code, { date1904 }).text;

describe("[F-SHEET-02] numfmt numbers", () => {
  // Table of [value, format code, expected text] checked against Excel's documented behaviour
  // Table: [value, format code, expected text]
  it.each([
    [1234.5, "General", "1234.5"],
    [0.1 + 0.2, "General", "0.3"],
    [12345678901234, "General", "1.23457E+13"],
    [1234.567, "0.00", "1234.57"],
    [1.005, "0.00", "1.01"],
    [1234567.891, "#,##0", "1,234,568"],
    [1234567.891, "#,##0.00", "1,234,567.89"],
    [0.5, "#.00", ".50"],
    [0.256, "0%", "26%"],
    [0.256, "0.0%", "25.6%"],
    [5, "0.00", "5.00"],
    [5, "000", "005"],
    [1234567, "#,##0,", "1,235"],
    [1234567, '0.0,,"M"', "1.2M"],
    [-5, "0", "-5"],
    [-5, "0;(0)", "(5)"],
    [-1234.5, "#,##0.00;[Red]-#,##0.00", "-1,234.50"],
    [0, "0;-0;\"zero\"", "zero"],
    [12345.6789, "0.00E+00", "1.23E+04"],
    [0.000123, "0.00E+00", "1.23E-04"],
    [5551234, "000-0000", "555-1234"],
    [3.75, "# ?/?", "3 3/4"],
    [0.5, "?/?", "1/2"],
    [1.5, '0.00" units"', "1.50 units"],
    [1.25, "$#,##0.00", "$1.25"],
    [1.5, "0.0#", "1.5"],
    [1.25, "0.0#", "1.25"],
  ])("%s with %s", (v, code, out) => expect(f(v, code)).toBe(out));

  // A colour tag such as [Red] is reported separately from the text
  it("colours", () => expect(formatValue(-3, "0;[Red]-0").color).toBe("#ff0000"));
  // Conditional sections choose by value
  it("conditions", () => {
    expect(f(150, "[>=100]\"big\";\"small\"")).toBe("big");
    expect(f(5, "[>=100]\"big\";\"small\"")).toBe("small");
  });
  // Text values use the @ section; with no text section the string is shown unchanged
  it("text section", () => {
    expect(f("hi", "@")).toBe("hi");
    expect(f("hi", '0;0;0;"t:"@')).toBe("t:hi");
    expect(f("hi", "0.00")).toBe("hi");
  });
  // General format boundaries
  it("generalNumber", () => {
    expect(generalNumber(100)).toBe("100");
    expect(generalNumber(1e-10)).toBe("1E-10");
  });
});

// Dates: serial numbers rendered through date/time codes
describe("[F-SHEET-02] numfmt dates", () => {
  // Table: [serial date, format code, expected text]
  it.each([
    [45000, "m/d/yyyy", "3/15/2023"],
    [45000, "yyyy-mm-dd", "2023-03-15"],
    [45000, "d-mmm-yy", "15-Mar-23"],
    [45000, "dddd, mmmm d, yyyy", "Wednesday, March 15, 2023"],
    [45000.75, "h:mm AM/PM", "6:00 PM"],
    [45000.75, "m/d/yyyy h:mm", "3/15/2023 18:00"],
    [0.5, "hh:mm:ss", "12:00:00"],
    [1.5, "[h]:mm", "36:00"],
    [1, "yyyy-mm-dd", "1900-01-01"],
    // Excel's fake leap day: serial 60 is a date that never existed
    [60, "yyyy-mm-dd", "1900-02-29"],
    [61, "yyyy-mm-dd", "1900-03-01"],
    [0.000011574, "mm:ss.0", "00:01.0"],
  ])("%s with %s", (v, code, out) => expect(f(v, code)).toBe(out));

  // The Mac date system starts at 1904-01-01
  it("1904 system", () => expect(f(0, "yyyy-mm-dd", true)).toBe("1904-01-01"));
  it("detects date formats", () => {
    expect(isDateFormat("yyyy-mm-dd")).toBe(true);
    expect(isDateFormat("0.00")).toBe(false);
    expect(isDateFormat('"day" 0')).toBe(false);
  });
});
