//! P2-07: `$SRC`'s number-format cases (`numfmt.test.ts`), checked against Excel's documented behaviour.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use vd_engine_office::sheet::numfmt::{NumFormat, Value, general_number};

fn number(value: f64, code: &str, date1904: bool) -> String {
    NumFormat::parse(code).format(Value::Number(value), date1904).text
}

fn text(value: &str, code: &str) -> String {
    NumFormat::parse(code).format(Value::Text(value), false).text
}

fn table(cases: &[(f64, &str, &str)]) {
    // Every mismatch is listed, not only the first
    let wrong: Vec<String> = cases
        .iter()
        .filter(|(value, code, want)| number(*value, code, false) != *want)
        .map(|(value, code, want)| format!("{value} with {code}: {:?}, not {want:?}", number(*value, code, false)))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 1234.5 with General"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 0.30000000000000004 with General"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 12345678901234 with General"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 1234.567 with 0.00"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 1.005 with 0.00"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 1234567.891 with #,##0"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 1234567.891 with #,##0.00"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 0.5 with #.00"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 0.256 with 0%"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 0.256 with 0.0%"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 5 with 0.00"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 5 with 000"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 1234567 with #,##0,"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 1234567 with 0.0,,"M""
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > -5 with 0"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > -5 with 0;(0)"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > -1234.5 with #,##0.00;[Red]-#,##0.00"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 0 with 0;-0;"zero""
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 12345.6789 with 0.00E+00"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 0.000123 with 0.00E+00"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 5551234 with 000-0000"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 3.75 with # ?/?"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 0.5 with ?/?"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 1.5 with 0.00" units""
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 1.25 with $#,##0.00"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 1.5 with 0.0#"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > 1.25 with 0.0#"
#[test]
fn numfmt_numbers() {
    // Cases 1 to 27
    table(&[
        // General, fixed decimals, thousands and percent
        (1234.5, "General", "1234.5"),
        (0.1 + 0.2, "General", "0.3"),
        (12_345_678_901_234.0, "General", "1.23457E+13"),
        (1234.567, "0.00", "1234.57"),
        (1.005, "0.00", "1.01"),
        (1_234_567.891, "#,##0", "1,234,568"),
        (1_234_567.891, "#,##0.00", "1,234,567.89"),
        (0.5, "#.00", ".50"),
        (0.256, "0%", "26%"),
        (0.256, "0.0%", "25.6%"),
        (5.0, "0.00", "5.00"),
        (5.0, "000", "005"),
        // Trailing commas scale; sections handle negatives and zero
        (1_234_567.0, "#,##0,", "1,235"),
        (1_234_567.0, "0.0,,\"M\"", "1.2M"),
        (-5.0, "0", "-5"),
        (-5.0, "0;(0)", "(5)"),
        (-1234.5, "#,##0.00;[Red]-#,##0.00", "-1,234.50"),
        (0.0, "0;-0;\"zero\"", "zero"),
        // Exponents, digit templates and fractions
        (12_345.678_9, "0.00E+00", "1.23E+04"),
        (0.000_123, "0.00E+00", "1.23E-04"),
        (5_551_234.0, "000-0000", "555-1234"),
        (3.75, "# ?/?", "3 3/4"),
        (0.5, "?/?", "1/2"),
        (1.5, "0.00\" units\"", "1.50 units"),
        (1.25, "$#,##0.00", "$1.25"),
        (1.5, "0.0#", "1.5"),
        (1.25, "0.0#", "1.25"),
    ]);
}

// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > colours"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > conditions"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > text section"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt numbers > generalNumber"
#[test]
fn numfmt_colours_conditions_text_and_general() {
    // Cases 28 to 31: a colour tag is reported beside the text
    assert_eq!(NumFormat::parse("0;[Red]-0").format(Value::Number(-3.0), false).color, Some("#ff0000"));
    let conditional = "[>=100]\"big\";\"small\"";
    assert_eq!((number(150.0, conditional, false), number(5.0, conditional, false)), ("big".into(), "small".into()));
    // Text takes the "@" section and is unchanged without one
    assert_eq!(text("hi", "@"), "hi");
    assert_eq!(text("hi", "0;0;0;\"t:\"@"), "t:hi");
    assert_eq!(text("hi", "0.00"), "hi");
    assert_eq!(general_number(100.0), "100");
    assert_eq!(general_number(1e-10), "1E-10");
}

// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt dates > 45000 with m/d/yyyy"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt dates > 45000 with yyyy-mm-dd"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt dates > 45000 with d-mmm-yy"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt dates > 45000 with dddd, mmmm d, yyyy"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt dates > 45000.75 with h:mm AM/PM"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt dates > 45000.75 with m/d/yyyy h:mm"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt dates > 0.5 with hh:mm:ss"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt dates > 1.5 with [h]:mm"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt dates > 1 with yyyy-mm-dd"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt dates > 60 with yyyy-mm-dd"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt dates > 61 with yyyy-mm-dd"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt dates > 0.000011574 with mm:ss.0"
#[test]
fn numfmt_dates() {
    // Cases 32 to 43; serial 60 is the leap day that never existed
    table(&[
        // Date codes, times of day and elapsed hours
        (45_000.0, "m/d/yyyy", "3/15/2023"),
        (45_000.0, "yyyy-mm-dd", "2023-03-15"),
        (45_000.0, "d-mmm-yy", "15-Mar-23"),
        (45_000.0, "dddd, mmmm d, yyyy", "Wednesday, March 15, 2023"),
        (45_000.75, "h:mm AM/PM", "6:00 PM"),
        (45_000.75, "m/d/yyyy h:mm", "3/15/2023 18:00"),
        (0.5, "hh:mm:ss", "12:00:00"),
        (1.5, "[h]:mm", "36:00"),
        (1.0, "yyyy-mm-dd", "1900-01-01"),
        (60.0, "yyyy-mm-dd", "1900-02-29"),
        (61.0, "yyyy-mm-dd", "1900-03-01"),
        (0.000_011_574, "mm:ss.0", "00:01.0"),
    ]);
}

// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt dates > 1904 system"
// Ported: packages/engine-ts/test/numfmt.test.ts "[F-SHEET-02] numfmt dates > detects date formats"
#[test]
fn numfmt_1904_system_and_date_detection() {
    // Cases 44 and 45
    assert_eq!(number(0.0, "yyyy-mm-dd", true), "1904-01-01");
    let is_date = |code: &str| NumFormat::parse(code).is_date();
    assert!(is_date("yyyy-mm-dd"));
    assert!(!is_date("0.00"));
    assert!(!is_date("\"day\" 0"));
}
