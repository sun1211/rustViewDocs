//! [F-SHEET-11] The formula parser, the function library and recalculation.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use std::cell::Cell as Counter;

use vd_contracts::{CivilDateTime, EngineError, SheetSummary, SheetVisibility};
use vd_engine_office::sheet::formula::ast::{parse_formula, print_node, shift_node};
use vd_engine_office::sheet::formula::eval::{Ctx, Grid, evaluate, raw_to_scalar, scalar};
use vd_engine_office::sheet::formula::recalc::{MAX_CHAIN, recalc_workbook};
use vd_engine_office::sheet::formula::value::{Scalar, Stop, Value};
use vd_engine_office::sheet::model::{Cell, Raw, Sheet, SheetModel, Workbook};

const NOON: CivilDateTime = CivilDateTime { year: 2026, month: 11, day: 1, hour: 12, minute: 0, second: 0 };

fn sheet(name: &str, model: SheetModel) -> Sheet {
    Sheet::read(SheetSummary { name: name.into(), visibility: SheetVisibility::Visible, tab_color: None }, model)
}

/// A workbook as the evaluator sees it: stored values only.
struct Fixed(Workbook);

impl Grid for Fixed {
    fn sheet(&self, name: &str) -> Option<usize> {
        self.0.sheets.iter().position(|s| s.summary.name.eq_ignore_ascii_case(name))
    }
    fn used(&self, sheet: usize) -> (i64, i64) {
        let m = self.0.model(sheet).unwrap();
        (i64::from(m.used_rows) - 1, i64::from(m.used_cols) - 1)
    }
    fn cell(&self, sheet: usize, row: i64, col: i64, _depth: u32) -> Result<Scalar, Stop> {
        // Blank outside the stored cells
        let at = u32::try_from(row).ok().zip(u32::try_from(col).ok());
        let cell = at.and_then(|(r, c)| self.0.model(sheet)?.rows.get(&r)?.get(&c));
        Ok(cell.map_or(Scalar::Blank, |cell| raw_to_scalar(&cell.raw)))
    }
    fn name(&self, sheet: usize, name: &str) -> Option<String> {
        self.0.defined_name(sheet, name)
    }
    fn date1904(&self) -> bool {
        self.0.date1904
    }
    fn poll(&self) -> Result<(), Stop> {
        Ok(())
    }
}

fn cell(raw: Raw) -> Cell {
    Cell { raw, ..Cell::default() }
}

/// A1:A5 = 1 to 5 and B1:B5 = names; `fruit` names the second column.
fn sample() -> Fixed {
    let mut m = SheetModel::default();
    // Numbers in the first column, fruit in the second
    for (row, name) in (0..).zip(["apple", "banana", "cherry", "date", "elder"]) {
        m.set(row, 0, cell(Raw::Number(f64::from(row) + 1.0)));
        m.set(row, 1, cell(Raw::Text(name.into())));
    }
    let mut book = Workbook::new("xlsx", vec![sheet("S", m)], Vec::new());
    // Names that lead nowhere or to themselves are for the hostile cases
    let names = [("fruit", "S!$B$1:$B$5"), ("loop", "loop+1"), ("broken", "1+")];
    book.names = names.map(|(k, v)| (k.to_owned(), v.to_owned())).into();
    Fixed(book)
}

/// The value of a formula in J10 as text: numbers as they are, errors by their code.
fn ev(formula: &str) -> Scalar {
    let book = sample();
    let ctx = Ctx::new(&book, 0, (9, 9), 0, NOON);
    match evaluate(&parse_formula(formula).unwrap(), &ctx).unwrap() {
        Value::One(v) => v,
        // An array or reference stands for one value, as in a cell
        many => scalar(&ctx, many).unwrap(),
    }
}

/// Compares numbers with `$SRC`'s tolerance and everything else exactly.
fn check(formula: &str, want: impl Into<Want>) {
    // The kinds have to match as well
    match (ev(formula), want.into()) {
        (Scalar::Num(got), Want::Num(want)) => assert!((got - want).abs() < 5e-10, "{formula}: {got}, not {want}"),
        (Scalar::Bool(got), Want::Bool(want)) => assert_eq!(got, want, "{formula}"),
        (Scalar::Text(got), Want::Text(want)) => assert_eq!(&*got, want, "{formula}"),
        // Errors are written as their text
        (Scalar::Err(got), Want::Text(want)) => assert_eq!(got.0, want, "{formula}"),
        (got, want) => panic!("{formula}: {got:?}, not {want:?}"),
    }
}

#[derive(Debug)]
enum Want {
    Num(f64),
    Bool(bool),
    Text(&'static str),
}

impl From<f64> for Want {
    fn from(v: f64) -> Self {
        Self::Num(v)
    }
}
impl From<bool> for Want {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}
impl From<&'static str> for Want {
    fn from(v: &'static str) -> Self {
        Self::Text(v)
    }
}

#[test]
fn f_sheet_11_operators_aggregates_lookups_text_dates_finance_and_names() {
    // Operators and unknown functions
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > 1+2*3 → 7"
    check("1+2*3", 7.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > -2^2 → 4"
    check("-2^2", 4.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > (1+2)*3 → 9"
    check("(1+2)*3", 9.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > 10% → 0.1"
    check("10%", 0.1);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > "a"&"b" → ab"
    check("\"a\"&\"b\"", "ab");
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > 1/0 → #DIV/0!"
    check("1/0", "#DIV/0!");
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > NOPE(1) → #NAME?"
    check("NOPE(1)", "#NAME?");
    // Aggregates and criteria
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > SUM(A1:A5) → 15"
    check("SUM(A1:A5)", 15.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > AVERAGE(A1:A5) → 3"
    check("AVERAGE(A1:A5)", 3.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > MAX(A1:A5,10) → 10"
    check("MAX(A1:A5,10)", 10.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > COUNTIF(A1:A5,">2") → 3"
    check("COUNTIF(A1:A5,\">2\")", 3.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > SUMIF(B1:B5,"*e*",A1:A5) → 13"
    check("SUMIF(B1:B5,\"*e*\",A1:A5)", 13.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > SUMPRODUCT((A1:A5>2)*A1:A5) → 12"
    check("SUMPRODUCT((A1:A5>2)*A1:A5)", 12.0);
    // Lookups
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > VLOOKUP("cherry",{1,"x";2,"y"},2,FALSE) → #N/A"
    check("VLOOKUP(\"cherry\",{1,\"x\";2,\"y\"},2,FALSE)", "#N/A");
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > INDEX(B1:B5,MATCH(4,A1:A5,0)) → date"
    check("INDEX(B1:B5,MATCH(4,A1:A5,0))", "date");
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > XLOOKUP("date",B1:B5,A1:A5) → 4"
    check("XLOOKUP(\"date\",B1:B5,A1:A5)", 4.0);
    // Logic
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > IF(A1>0,"pos","neg") → pos"
    check("IF(A1>0,\"pos\",\"neg\")", "pos");
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > IFERROR(1/0,"oops") → oops"
    check("IFERROR(1/0,\"oops\")", "oops");
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > AND(TRUE,A1=1) → true"
    check("AND(TRUE,A1=1)", true);
    // Rounding
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > ROUND(2.345,2) → 2.35"
    check("ROUND(2.345,2)", 2.35);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > ROUND(1.005,2) → 1.01"
    check("ROUND(1.005,2)", 1.01);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > ROUNDDOWN(-2.7,0) → -2"
    check("ROUNDDOWN(-2.7,0)", -2.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > MOD(-7,3) → 2"
    check("MOD(-7,3)", 2.0);
    // Text
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > LEFT("Hello",2)&MID("Hello",3,2) → Hell"
    check("LEFT(\"Hello\",2)&MID(\"Hello\",3,2)", "Hell");
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > SUBSTITUTE("a-b-c","-","+",2) → a-b+c"
    check("SUBSTITUTE(\"a-b-c\",\"-\",\"+\",2)", "a-b+c");
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > PROPER("hello WORLD") → Hello World"
    check("PROPER(\"hello WORLD\")", "Hello World");
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > TEXT(1234.5,"#,##0.00") → 1,234.50"
    check("TEXT(1234.5,\"#,##0.00\")", "1,234.50");
    // Dates
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > DATE(2024,2,29)-DATE(2024,1,31) → 29"
    check("DATE(2024,2,29)-DATE(2024,1,31)", 29.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > YEAR(DATE(2023,13,1)) → 2024"
    check("YEAR(DATE(2023,13,1))", 2024.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > EOMONTH(DATE(2024,1,15),1)-DATE(2024,1,1) → 59"
    check("EOMONTH(DATE(2024,1,15),1)-DATE(2024,1,1)", 59.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > WEEKDAY(DATE(2024,1,1)) → 2"
    check("WEEKDAY(DATE(2024,1,1))", 2.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > DATEDIF(DATE(2020,5,10),DATE(2024,3,1),"Y") → 3"
    check("DATEDIF(DATE(2020,5,10),DATE(2024,3,1),\"Y\")", 3.0);
    // Finance and names
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > PMT(0,10,1000) → -100"
    check("PMT(0,10,1000)", -100.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > SUM(fruit) → 0"
    check("SUM(fruit)", 0.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > COUNTA(fruit) → 5"
    check("COUNTA(fruit)", 5.0);
    // Statistics and today
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > ROWS(A1:A5) → 5"
    check("ROWS(A1:A5)", 5.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > STDEV.S(A1:A5) → 1.5811388300841898"
    check("STDEV.S(A1:A5)", 2.5_f64.sqrt());
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > MEDIAN(A1:A5) → 3"
    check("MEDIAN(A1:A5)", 3.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > LARGE(A1:A5,2) → 4"
    check("LARGE(A1:A5,2)", 4.0);
    // Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > TODAY() → 46327"
    check("TODAY()", 46327.0);
}

// Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > shifts relative references (shared formulas) and prints them back"
#[test]
fn f_sheet_11_shifts_relative_references_and_prints_them_back() {
    // Relative parts move, absolute parts stay; sheet names keep their quoting
    let printed = |f: &str| print_node(&parse_formula(f).unwrap());
    let shifted = shift_node(&parse_formula("A1*2+$B$1+SUM(A1:C3)").unwrap(), 2, 1);
    assert_eq!(print_node(&shifted), "B3*2+$B$1+SUM(B3:D5)");
    assert_eq!(printed("(1+2)*3"), "(1+2)*3");
    assert_eq!(printed("'My Sheet'!A1+Sheet2!$B$2"), "'My Sheet'!A1+Sheet2!$B$2");
}

// Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] formulas > rejects hostile formulas without crashing"
#[test]
fn f_sheet_11_rejects_hostile_formulas_without_crashing() {
    // Deep nesting and absurd lengths are errors instead of a full stack
    assert!(parse_formula(&"(".repeat(10_000)).is_err());
    assert!(parse_formula(&"x".repeat(10_000)).is_err());
    // A whole column over an empty area stays bounded
    check("SUM(A:A)", 15.0);
}

/// A one-sheet workbook; text starting with "=" is a formula whose cached value is 0.
fn book(cells: &[(u32, u32, &str)]) -> Workbook {
    let mut m = SheetModel::default();
    for (row, col, text) in cells {
        // A number where it reads as one
        let raw = |t: &str| t.parse().map_or_else(|_| Raw::Text(t.into()), Raw::Number);
        // A leading = makes a formula, with 0 as its stored value
        let stored = match text.strip_prefix('=') {
            Some(f) => Cell { raw: Raw::Number(0.0), formula: Some(f.into()), ..Cell::default() },
            None => cell(raw(text)),
        };
        m.set(*row, *col, stored);
    }
    Workbook::new("xlsx", vec![sheet("T", m)], Vec::new())
}

fn recalc(book: &mut Workbook) {
    recalc_workbook(book, None, NOON, &|| false).unwrap();
}

/// The value of a cell of the first sheet; blank where there is none.
fn at(book: &Workbook, row: u32, col: u32) -> Raw {
    book.model(0).unwrap().rows.get(&row).and_then(|r| r.get(&col)).map_or(Raw::Blank, |c| c.raw.clone())
}

fn numbers(book: &Workbook, cells: &[(u32, u32)]) -> Vec<Raw> {
    cells.iter().map(|(r, c)| at(book, *r, *c)).collect()
}

// Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] dynamic arrays > spills an array result into the cells below and to the right"
#[test]
fn f_sheet_11_spills_an_array_result_into_the_cells_below_and_to_the_right() {
    // C1 = A1:A3*10 spills down; E1 = an array constant spills across and down
    let mut w = book(&[(0, 0, "1"), (1, 0, "2"), (2, 0, "3"), (0, 2, "=A1:A3*10"), (0, 4, "={1,2;3,4}")]);
    recalc(&mut w);
    assert_eq!(numbers(&w, &[(0, 2), (1, 2), (2, 2)]), [10.0, 20.0, 30.0].map(Raw::Number));
    assert_eq!(numbers(&w, &[(0, 4), (0, 5), (1, 4), (1, 5)]), [1.0, 2.0, 3.0, 4.0].map(Raw::Number));
    // Formulas below can read spilled values
    let mut w = book(&[(0, 0, "1"), (1, 0, "2"), (0, 1, "=A1:A2+1"), (5, 1, "=SUM(B1:B2)")]);
    recalc(&mut w);
    assert_eq!(at(&w, 5, 1), Raw::Number(5.0));
}

// Ported: packages/engine-ts/test/formula.test.ts "[F-SHEET-11] dynamic arrays > shows #SPILL! when the spill range is occupied, and clears old spills on the next pass"
#[test]
fn f_sheet_11_shows_spill_when_the_range_is_occupied_and_clears_old_spills() {
    // C1 = A1:A2 would spill into C2, which holds text
    let mut w = book(&[(0, 0, "1"), (1, 0, "2"), (0, 2, "=A1:A2"), (1, 2, "in the way")]);
    recalc(&mut w);
    assert_eq!(numbers(&w, &[(0, 2), (1, 2)]), [Raw::Error("#SPILL!".into()), Raw::Text("in the way".into())]);
    // Without it the result spills; two passes prove the old spill does not block the next
    let mut models = w.take_models();
    models[0].as_mut().unwrap().rows.get_mut(&1).unwrap().remove(&2);
    w.put_models(models);
    recalc(&mut w);
    recalc(&mut w);
    assert_eq!(numbers(&w, &[(0, 2), (1, 2)]), [1.0, 2.0].map(Raw::Number));
}

/// Every function and operator against the values `$SRC` computed (`data/generate-formulas.ts`).
#[test]
fn f_sheet_11_the_function_library_gives_the_values_of_v1() {
    let recorded: Vec<(String, serde_json::Value)> = serde_json::from_str(include_str!("data/formulas.json")).unwrap();
    // An empty recording would prove nothing
    assert!(recorded.len() > 400);
    let mut wrong = Vec::new();
    for (formula, want) in &recorded {
        // Numbers within 1e-9 relative; everything else exactly
        let got = match ev(formula) {
            Scalar::Num(n) if n.is_finite() => serde_json::json!({ "n": n }),
            Scalar::Num(_) => serde_json::json!({ "e": "#NUM!" }),
            Scalar::Text(t) => serde_json::json!({ "s": &*t }),
            Scalar::Bool(b) => serde_json::json!({ "b": b }),
            Scalar::Err(e) => serde_json::json!({ "e": e.0 }),
            Scalar::Blank => serde_json::json!({}),
        };
        // The remaining kinds are compared as they are
        let close =
            got["n"].as_f64().zip(want["n"].as_f64()).is_some_and(|(a, b)| (a - b).abs() <= 1e-9 * b.abs().max(1.0));
        if !close && got != *want {
            wrong.push(format!("{formula}: {got}, not {want}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), recorded.len(), wrong.join("\n"));
}

#[test]
fn a_circular_reference_keeps_its_cached_value() {
    // As `$SRC`: B1 reads A1 while A1 waits, so it sees the cached 0
    let mut w = book(&[(0, 0, "=B1+1"), (0, 1, "=A1+1"), (0, 2, "=C1+5")]);
    recalc(&mut w);
    assert_eq!(numbers(&w, &[(0, 0), (0, 1), (0, 2)]), [2.0, 1.0, 5.0].map(Raw::Number));
}

#[test]
fn a_chain_longer_than_the_limit_uses_the_cached_value_past_it() {
    // A1 needs A2 needs A3 …: the last one is 1, and every step adds 1
    let chain = |links: u32| {
        let mut m = SheetModel::default();
        for row in 0..links {
            let formula = Some(format!("A{}+1", row + 2));
            m.set(row, 0, Cell { raw: Raw::Number(0.0), formula, ..Cell::default() });
        }
        m.set(links, 0, cell(Raw::Number(1.0)));
        let mut w = Workbook::new("xlsx", vec![sheet("T", m)], Vec::new());
        recalc(&mut w);
        at(&w, 0, 0)
    };
    // At the limit every formula is calculated; one more link reads a cached 0 at the end
    assert_eq!(chain(MAX_CHAIN + 1), Raw::Number(f64::from(MAX_CHAIN) + 2.0));
    assert_eq!(chain(MAX_CHAIN + 2), Raw::Number(f64::from(MAX_CHAIN) + 1.0));
}

#[test]
fn recalculation_stops_when_asked_between_and_inside_formulas() {
    // Between formulas: 2,500 of them, stopped at the first question
    let mut m = SheetModel::default();
    for row in 0..2500 {
        m.set(row, 0, Cell { raw: Raw::Number(7.0), formula: Some("1+1".into()), ..Cell::default() });
    }
    let mut w = Workbook::new("xlsx", vec![sheet("T", m)], Vec::new());
    let asked = Counter::new(0);
    let stop = || {
        asked.set(asked.get() + 1);
        true
    };
    assert_eq!(recalc_workbook(&mut w, None, NOON, &stop), Err(EngineError::Cancelled));
    assert_eq!(asked.get(), 1);
    // What was done stays, the rest keeps its cached value, and nothing is lost
    assert_eq!((at(&w, 0, 0), at(&w, 2499, 0)), (Raw::Number(2.0), Raw::Number(7.0)));
    // Inside one formula: it alone reads far more than a thousand cells
    let mut w = book(&[(1999, 0, "1"), (0, 1, "=SUM(A1:A2000)")]);
    assert_eq!(recalc_workbook(&mut w, None, NOON, &|| true), Err(EngineError::Cancelled));
    assert_eq!(at(&w, 0, 1), Raw::Number(0.0));
}

#[test]
fn hostile_formulas_end_in_an_error_value() {
    // A name that refers to itself, and one whose text is no formula
    check("loop", "#NAME?");
    check("broken", "#NAME?");
    // Repeated doubling of a text stops at a limit; nesting at the parser's limit still works
    let mut w = book(&[(0, 0, "=REPT(\"x\",32767)")]);
    let mut models = w.take_models();
    for row in 1..40 {
        let formula = Some(format!("A{row}&A{row}"));
        models[0].as_mut().unwrap().set(row, 0, Cell { formula, ..Cell::default() });
    }
    w.put_models(models);
    recalc(&mut w);
    assert_eq!(at(&w, 39, 0), Raw::Error("#VALUE!".into()));
    check(&format!("{}1{}", "ABS(".repeat(127), ")".repeat(127)), 1.0);
    // The whole grid of a sheet with one cell in its far corner is refused, not built
    let mut w = book(&[(1_048_575, 16_383, "1"), (0, 0, "=SUM(A2:XFD1048576)")]);
    recalc(&mut w);
    assert_eq!(at(&w, 0, 0), Raw::Error("#NUM!".into()));
    // An array one cell past the spill limit does not spill, one at the limit does
    for (last, want) in [(100_000, Raw::Number(1.0)), (100_001, Raw::Error("#SPILL!".into()))] {
        let formula = format!("=A1:A{last}+1");
        let mut w = book(&[(100_000, 0, "5"), (0, 1, formula.as_str())]);
        recalc(&mut w);
        assert_eq!(at(&w, 0, 1), want, "{last}");
    }
    // So does one that would leave the grid
    let mut w = book(&[(0, 0, "1"), (1, 0, "2"), (1_048_575, 1, "=A1:A2")]);
    recalc(&mut w);
    assert_eq!(at(&w, 1_048_575, 1), Raw::Error("#SPILL!".into()));
}

#[test]
fn recalculating_twice_gives_the_same_as_once() {
    // A1 is calculated before C1 has spilled into C2, so it reads a blank, on every pass
    let mut w = book(&[(0, 0, "=C2+1"), (0, 2, "={5;6}")]);
    for _ in 0..2 {
        recalc(&mut w);
        assert_eq!(numbers(&w, &[(0, 0), (0, 2), (1, 2)]), [1.0, 5.0, 6.0].map(Raw::Number));
    }
}
