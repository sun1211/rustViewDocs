//! The spreadsheet readers and handle: `$SRC`'s sheet tests, held to what v1.0 showed for the same bytes
//! (`data/sheets.json`, written by `data/generate-sheets.ts`), and the limits.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

#[path = "common/sheet.rs"]
mod book;
#[allow(dead_code)]
#[path = "common/docx.rs"]
mod docx;

use book::{Recorded, compare, open, open_with, recorded, xlsx_of};
use vd_contracts::{CancelToken, CellRange, EngineError, FindHit, FindOptions, SheetHandle, WarningCode};

const ALL: CellRange = CellRange { first_row: 0, first_col: 0, last_row: 50, last_col: 20 };

fn text_at(book: &dyn SheetHandle, sheet: u32, row: u32, col: u32) -> Option<String> {
    let range = CellRange { first_row: row, first_col: col, last_row: row, last_col: col };
    book.window(sheet, range).unwrap().first().map(|c| c.text.clone())
}

/// Opens the recorded workbook of that name and compares everything with v1.0.
fn matches_v1(name: &str) -> Box<dyn SheetHandle> {
    let case = recorded(name);
    let book = open(&case).unwrap();
    // Every part of the handle, against the recording
    let found = compare(&case, book.as_ref());
    assert!(found.is_empty(), "{name}: {}", found.join("\n"));
    book
}

// Ported: packages/engine-ts/test/sheet.test.ts "sheets > [F-SHEET-01] [F-SHEET-02] [F-SHEET-04] values through number formats and styles"
#[test]
fn sheet_values_go_through_number_formats_and_styles() {
    let book = matches_v1("xlsx");
    let tabs: Vec<_> = book.sheets().iter().map(|s| (s.name.as_str(), s.visibility)).collect();
    assert_eq!(tabs.len(), 2);
    assert_eq!(tabs.first().unwrap().0, "Data");
    // Currency, date and percent formats, and an error value
    assert_eq!(text_at(book.as_ref(), 0, 1, 1).unwrap(), "$1,234.50");
    assert_eq!(text_at(book.as_ref(), 0, 1, 2).unwrap(), "3/15/2023");
    assert_eq!(text_at(book.as_ref(), 0, 2, 2).unwrap(), "25.60%");
    let cells = book.window(0, ALL).unwrap();
    // The error cell and the bold heading style
    let error = cells.iter().find(|c| c.row == 4 && c.col == 0).unwrap();
    assert_eq!(error.error.as_deref(), Some("#DIV/0!"));
    let first = cells.iter().find(|c| c.row == 0 && c.col == 0).unwrap();
    assert!(book.styles()[usize::try_from(first.style_id).unwrap()].font.bold);
}

// Ported: packages/engine-ts/test/sheet.test.ts "sheets > [F-SHEET-03] geometry: widths, heights, freeze, merges, gridlines"
#[test]
fn sheet_geometry_has_widths_heights_freeze_merges_and_gridlines() {
    let geometry = matches_v1("xlsx").geometry(0).unwrap();
    // A custom width and height, a frozen row and column, one merge, no gridlines
    assert_eq!(geometry.col_widths_css.first(), Some(&140.0));
    assert_eq!(geometry.row_heights_css.get(1), Some(&40.0));
    assert_eq!(geometry.freeze.map(|f| (f.rows, f.cols)), Some((1, 1)));
    // One merged range
    let merge = geometry.merges.first().unwrap();
    assert_eq!((merge.first_row, merge.first_col, merge.last_row, merge.last_col), (5, 0, 6, 1));
    assert!(!geometry.show_gridlines);
}

// Ported: packages/engine-ts/test/sheet.test.ts "sheets > [F-SHEET-13] reads .ods, .xls and .xlsb"
#[test]
fn sheet_reads_ods_xls_and_xlsb() {
    // A million repeated empty rows only move the row on
    let ods = matches_v1("ods");
    assert_eq!(text_at(ods.as_ref(), 0, 0, 1).unwrap(), "12.50");
    assert_eq!(text_at(ods.as_ref(), 0, 1_000_001, 0).unwrap(), "25%");
    assert_eq!(ods.cell_info(0, 1_000_001, 1).unwrap().formula.as_deref(), Some("=B1*2"));
    let xls = matches_v1("xls");
    let got: Vec<_> = [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0)].map(|(r, c)| text_at(xls.as_ref(), 0, r, c)).to_vec();
    assert_eq!(got, ["Hello", "World", "3.25", "42", "TRUE"].map(|t| Some(t.to_owned())));
    let xlsb = matches_v1("xlsb");
    assert_eq!(text_at(xlsb.as_ref(), 0, 0, 0).unwrap(), "Bin text");
    assert_eq!(text_at(xlsb.as_ref(), 0, 0, 1).unwrap(), "7.5");
    // Notes of the binary formats
    matches_v1("xls with a note");
    matches_v1("xlsb with comments");
}

// Ported: packages/engine-ts/test/sheet.test.ts "sheets > [F-SHEET-14] find and cell info; CSV values"
#[test]
fn sheet_find_cell_info_and_csv_values() {
    let book = matches_v1("xlsx");
    // Find matches the shown text without case; quoted commas and numbers survive CSV
    let hits = book.find("beta", &FindOptions::default(), &CancelToken::default()).unwrap();
    assert_eq!(hits, [FindHit::Cell { sheet: 0, row: 2, col: 0, text: "Beta".to_owned() }]);
    assert_eq!(book.cell_info(0, 3, 1).unwrap().formula.as_deref(), Some("=SUM(B2:B3)"));
    // The same checks on delimited text
    let csv = matches_v1("csv");
    assert_eq!(text_at(csv.as_ref(), 0, 1, 0).unwrap(), "Smith, J");
    assert!(csv.window(0, ALL).unwrap().iter().any(|c| c.row == 1 && c.col == 1 && c.numeric));
}

#[test]
fn sheet_delimited_text_matches_v1() {
    // Quoting, the delimiter sniff, CR and CR LF, number shapes, an unclosed quote; tabs for .tsv
    matches_v1("csv quoting");
    matches_v1("tsv");
}

// Ported: packages/engine-ts/test/sheet-lazy.test.ts "lazy sheet reading > [F-PERF-21] opening a workbook parses only its first sheet; each other sheet is parsed once, when it is first asked for"
#[test]
fn sheet_lazy_reading_parses_a_sheet_only_when_it_is_asked_for() {
    // Two damaged sheets behind a good one: a warning appears only as each is first read
    let good = "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData>";
    let bad = "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></row></sheetData>";
    let book = open_with("l.xlsx", xlsx_of(&[("One", good), ("Two", bad), ("Three", bad)]), None).unwrap();
    let skipped = |book: &dyn SheetHandle| book.warnings().iter().map(|w| w.count).sum::<u32>();
    assert_eq!(book.sheets().len(), 3);
    assert_eq!(skipped(book.as_ref()), 0);
    assert_eq!(text_at(book.as_ref(), 0, 0, 0).unwrap(), "1");
    assert_eq!(book.geometry(0).unwrap().used_rows, 1);
    assert_eq!(skipped(book.as_ref()), 0);
    // The third is read on its own, once
    assert_eq!(text_at(book.as_ref(), 2, 0, 0).unwrap(), "This sheet could not be read.");
    assert_eq!(skipped(book.as_ref()), 1);
    assert_eq!(text_at(book.as_ref(), 2, 0, 0).unwrap(), "This sheet could not be read.");
    assert_eq!(skipped(book.as_ref()), 1);
    // Searching reaches every sheet
    book.find("1", &FindOptions::default(), &CancelToken::default()).unwrap();
    assert_eq!(skipped(book.as_ref()), 2);
}

// Ported: packages/engine-ts/test/sheet-lazy.test.ts "lazy sheet reading > [F-PERF-21] the models are exactly the eager ones, and names, visibility and tab colours are known without parsing"
#[test]
fn sheet_lazy_models_names_visibility_and_tab_colours_match_v1() {
    // Colours and visibility come from the workbook and the head of each part; the cells from the lazy read
    let book = matches_v1("tabs");
    let tabs: Vec<_> = book.sheets().iter().map(|s| (s.name.clone(), s.tab_color.clone())).collect();
    let colored = |name: &str, color: Option<&str>| (name.to_owned(), color.map(str::to_owned));
    assert_eq!(tabs, [colored("One", Some("#ff0000")), colored("Two", None), colored("Three", Some("#00ff00"))]);
}

// Ported: packages/engine-ts/test/sheet-lazy.test.ts "lazy sheet reading > [F-PERF-21] the committed workbook fixtures read to the same model lazily and eagerly"
#[test]
fn sheet_lazy_committed_fixtures_match_v1() {
    matches_v1("xlsx");
    matches_v1("features");
}

// Ported: packages/engine-ts/test/sheet-lazy.test.ts "lazy sheet reading > [F-PERF-21] a damaged second sheet opens the workbook, and says so (a placeholder and a warning) when it is shown; the first sheet is untouched"
#[test]
fn sheet_lazy_damaged_second_sheet_says_so_when_shown() {
    // Nothing is reported at open
    let case = recorded("damaged second sheet");
    let book = open(&case).unwrap();
    assert!(book.warnings().is_empty());
    assert_eq!(text_at(book.as_ref(), 0, 0, 0).unwrap(), "1");
    // Showing the damaged sheet adds the warning once
    let found = compare(&case, book.as_ref());
    assert!(found.is_empty(), "{}", found.join("\n"));
    let warnings: Vec<_> = book.warnings().iter().map(|w| (w.code, w.count)).collect();
    assert_eq!(warnings, [(WarningCode::SheetSkipped, 1)]);
}

// Ported: packages/engine-ts/test/sheet-lazy.test.ts "lazy sheet reading > [F-PERF-21] sheets without a grid or without a part are skipped at open with a warning, as before"
#[test]
fn sheet_lazy_sheets_without_a_grid_or_part_are_skipped_at_open() {
    let book = matches_v1("sheets without a grid");
    assert_eq!(book.sheets().len(), 1);
    assert_eq!(book.warnings().first().map(|w| w.count), Some(3));
}

// Ported: packages/engine-ts/test/sheet-streaming.test.ts "streamed sheet reading > [F-PERF-20] the committed workbook fixtures read to the same model streamed and unstreamed"
#[test]
fn sheet_streaming_committed_fixtures_and_shared_formulas_match_v1() {
    matches_v1("shared formulas");
    // Every formula shape: what a shared child shows is what the parser and printer made of the master
    matches_v1("formulas");
}

// Ported: packages/engine-ts/test/sheet-streaming.test.ts "streamed sheet reading > [F-PERF-20] awkward sheets give the same model: rows and cells without addresses, shared formulas, other order of parts, out-of-grid rows, a second sheetData"
#[test]
fn sheet_streaming_awkward_sheets_match_v1() {
    // Missing addresses, odd part order, rows outside the grid, a second sheetData
    for name in ["no addresses", "row attributes", "late format", "out of grid", "second sheetData"] {
        matches_v1(name);
    }
    matches_v1("empty first sheetData");
    matches_v1("row elsewhere");
}

// Ported: packages/engine-ts/test/sheet-streaming.test.ts "streamed sheet reading > [F-PERF-20] shared strings read while parsing equal the tree reader's: plain, rich runs, phonetic runs, entities, empty and odd items"
#[test]
fn sheet_streaming_shared_strings_match_v1() {
    let book = matches_v1("strings");
    // Runs are joined, phonetic text is left out
    let got = [0, 1, 2, 5, 7].map(|c| text_at(book.as_ref(), 0, 0, c));
    let want = ["plain", "rich text", "base", "only"].map(|t| Some(t.to_owned()));
    assert_eq!(&got[..4], &want);
}

// Ported: packages/engine-ts/test/sheet-streaming.test.ts "streamed sheet reading > [F-PERF-20] a generated sheet of 20,000 rows reads to the same model streamed and unstreamed"
#[test]
fn sheet_streaming_twenty_thousand_rows_read_every_cell() {
    // Inline text, a number and a shared formula on every row
    let rows: String = (1..=20_000)
        .map(|r| {
            let master = if r == 1 { "ref=\"C1:C20000\" si=\"0\">B1+1</f>" } else { "si=\"0\"/>" };
            format!(
                "<row r=\"{r}\"><c r=\"A{r}\" t=\"inlineStr\"><is><t>n{r}</t></is></c><c r=\"B{r}\"><v>{}</v></c>\
                 <c r=\"C{r}\"><f t=\"shared\" {master}<v>0</v></c></row>",
                r * 3
            )
        })
        .collect();
    // Parsed row by row, never as one tree
    let body = format!("<sheetData>{rows}</sheetData>");
    let book = open_with("big.xlsx", xlsx_of(&[("Data", &body)]), None).unwrap();
    // The last row is read like the first
    assert_eq!(book.geometry(0).unwrap().used_rows, 20_000);
    assert_eq!(text_at(book.as_ref(), 0, 19_999, 0).unwrap(), "n20000");
    assert_eq!(text_at(book.as_ref(), 0, 19_999, 1).unwrap(), "60000");
    assert_eq!(book.cell_info(0, 19_999, 2).unwrap().formula.as_deref(), Some("=B20000+1"));
}

// Ported: packages/engine-ts/test/sheet-streaming.test.ts "streamed sheet reading > [F-PERF-20] a damaged sheet part fails the same way with or without streaming"
#[test]
fn sheet_streaming_damaged_part_is_a_placeholder_like_v1() {
    let book = matches_v1("truncated first sheet");
    assert_eq!(book.warnings().first().map(|w| w.code), Some(WarningCode::SheetSkipped));
}

#[test]
fn sheet_ods_shapes_match_v1() {
    // Formula spellings, value types, repeats, spans, annotations, hidden rows, columns and sheets
    matches_v1("awkward ods");
}

#[test]
fn sheet_binary_workbooks_match_v1_record_by_record() {
    // Fonts, palette, formats, every cell record, split shared strings, sizes, panes, notes and hidden sheets
    let xls = matches_v1("rich xls");
    assert_eq!(xls.sheets().len(), 3);
    assert_eq!(text_at(xls.as_ref(), 0, 0, 4).unwrap(), "wide!!");
    matches_v1("rich xlsb");
}

#[test]
fn sheet_styles_blanks_delimiters_and_old_dates_match_v1() {
    // Theme, palette and explicit colours; a styled blank outside the used area; a delimiter tie; 1900 dates
    matches_v1("rich styles");
    matches_v1("styled blanks");
    matches_v1("delimiter tie");
    matches_v1("rk and dates");
}

#[test]
fn sheet_damaged_first_sheet_is_reported_at_open() {
    // The first sheet is read while the file opens, so its warning is there before anything is asked for
    let body = "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></row></sheetData>";
    let book = open_with("d.xlsx", xlsx_of(&[("Bad", body)]), None).unwrap();
    assert_eq!(book.warnings().first().map(|w| w.code), Some(WarningCode::SheetSkipped));
}

#[test]
fn sheet_formulas_nested_too_deeply_are_not_expanded() {
    // 300 parentheses are past the depth limit: the master keeps its text, the child gets none
    let deep = format!("{}1{}", "(".repeat(300), ")".repeat(300));
    // A shared master and one child
    let body = format!(
        "<sheetData><row r=\"1\"><c r=\"A1\"><f t=\"shared\" si=\"0\">{deep}</f><v>1</v></c>\
         <c r=\"B1\"><f t=\"shared\" si=\"0\"/><v>1</v></c></row></sheetData>"
    );
    let book = open_with("n.xlsx", xlsx_of(&[("Data", &body)]), None).unwrap();
    assert!(book.cell_info(0, 0, 0).unwrap().formula.is_some());
    assert!(book.cell_info(0, 0, 1).unwrap().formula.is_none());
}

#[test]
fn sheet_formulas_of_hostile_shape_do_not_crash() {
    // Each shape drives the parser and printer as deep as it can go; a child either gets its text or none
    // Calls, signs, chains, percents, unclosed and nested groups
    let shapes = [
        format!("{}1{}", "SUM(".repeat(255), ")".repeat(255)),
        format!("{}1", "-".repeat(8000)),
        format!("1{}", "+1".repeat(4000)),
        format!("1{}", "%".repeat(8000)),
        "(".repeat(8000),
        format!("{}1{}", "{".repeat(4000), "}".repeat(4000)),
        format!("{}1{}", "(1+2*3^".repeat(250), ")".repeat(250)),
        format!("1{}", "+1".repeat(1024)),
    ];
    // Each as a shared master with a child
    for shape in shapes {
        let body = format!(
            "<sheetData><row r=\"1\"><c r=\"A1\"><f t=\"shared\" si=\"0\">{shape}</f><v>1</v></c>\
             <c r=\"B1\"><f t=\"shared\" si=\"0\"/><v>1</v></c></row></sheetData>"
        );
        let book = open_with("h.xlsx", xlsx_of(&[("Data", &body)]), None).unwrap();
        assert!(book.cell_info(0, 0, 0).unwrap().formula.is_some());
        book.cell_info(0, 0, 1).unwrap();
    }
}

#[test]
fn sheet_ods_repeats_past_the_cell_budget_are_refused() {
    // Ten thousand rows of a thousand filled cells would be ten million
    // Repeats on both axes multiply
    let cells = "<table:table-cell office:value-type=\"float\" office:value=\"1\" \
                 table:number-columns-repeated=\"1000\"/>";
    let rows = format!("<table:table-row table:number-rows-repeated=\"10000\">{cells}</table:table-row>");
    let content = format!(
        "{}<office:document-content><office:body><office:spreadsheet><table:table>{rows}</table:table>\
         </office:spreadsheet></office:body></office:document-content>",
        docx::X
    );
    let bytes = docx::zip(&[("content.xml", content.into_bytes())]);
    let got = open_with("b.ods", bytes, None).map(|_| ());
    assert!(matches!(&got, Err(EngineError::Limit { limit, .. }) if limit == "maxSheetCells"), "{got:?}");
}

fn opens_only_with_its_password(name: &str) {
    // No password and a wrong one are told apart, then v1.0's cells
    let case: Recorded = recorded(name);
    let with = |password: Option<&str>| open_with(&case.file, case.bytes.clone(), password).map(|_| ());
    assert!(matches!(with(None), Err(EngineError::NeedsPassword)));
    assert!(matches!(with(Some("x")), Err(EngineError::WrongPassword)));
    // With the right one it reads as v1.0 did
    let book = matches_v1(name);
    assert_eq!(book.sheets().first().map(|s| s.name.as_str()), Some("Data"));
    assert!(book.info().encrypted);
}

// Ported: packages/engine-ts/test/crypto/legacy.test.ts "legacy encryption > [F-SHEET-12] opens a rc4 .xls only with the right password"
#[test]
fn sheet_legacy_rc4_xls_opens_only_with_the_right_password() {
    opens_only_with_its_password("xls rc4");
}

// Ported: packages/engine-ts/test/crypto/legacy.test.ts "legacy encryption > [F-SHEET-12] opens a cryptoapi .xls only with the right password"
#[test]
fn sheet_legacy_cryptoapi_xls_opens_only_with_the_right_password() {
    opens_only_with_its_password("xls cryptoapi");
}

#[test]
fn sheet_window_over_the_cell_limit_is_refused() {
    let book = matches_v1("csv");
    // Desktop allows 200,000 cells a window: the limit is exact
    let window =
        |rows: u32| book.window(0, CellRange { first_row: 0, first_col: 0, last_row: rows - 1, last_col: 999 });
    let max = vd_formats::limits_for(vd_formats::LimitsProfile::Desktop).max_cell_window;
    let rows = u32::try_from(max / 1000).unwrap();
    assert!(window(rows).is_ok());
    let Err(EngineError::Limit { limit, value, max: stated }) = window(rows + 1) else { panic!("accepted") };
    assert_eq!((limit.as_str(), value, stated), ("maxCellWindow", Some((u64::from(rows) + 1) * 1000), Some(max)));
    // An inverted range is empty, and indexes from outside are checked
    let inverted = CellRange { first_row: 5, first_col: 0, last_row: 1, last_col: 3 };
    assert!(book.window(0, inverted).unwrap().is_empty());
    assert!(matches!(book.window(1, ALL), Err(EngineError::Validation { .. })));
    assert!(matches!(book.geometry(1), Err(EngineError::Validation { .. })));
    assert!(matches!(book.cell_info(0, 1_048_576, 0), Err(EngineError::Validation { .. })));
    assert!(matches!(book.cell_info(0, 0, 16_384), Err(EngineError::Validation { .. })));
    assert!(book.cell_info(0, 1_048_575, 16_383).unwrap().raw.is_empty());
}

#[test]
fn sheet_references_past_the_last_cell_are_left_out() {
    // The last column and row, one past each, and a merge past the grid
    let body = "<sheetData><row r=\"1\"><c r=\"XFD1\"><v>1</v></c><c r=\"XFE1\"><v>2</v></c></row>\
                <row r=\"1048576\"><c r=\"A1048576\"><v>3</v></c></row>\
                <row r=\"1048577\"><c r=\"A1048577\"><v>4</v></c></row></sheetData>\
                <mergeCells><mergeCell ref=\"A1:XFE9\"/></mergeCells>";
    let book = open_with("e.xlsx", xlsx_of(&[("Data", body)]), None).unwrap();
    let geometry = book.geometry(0).unwrap();
    assert_eq!((geometry.used_rows, geometry.used_cols), (1_048_576, 16_384));
    assert!(geometry.merges.is_empty());
    // Only the two cells inside the grid are found
    let hits = |text: &str| book.find(text, &FindOptions::default(), &CancelToken::default()).unwrap().len();
    assert_eq!((hits("1"), hits("2"), hits("3"), hits("4")), (1, 0, 1, 0));
}

#[test]
fn sheet_shared_string_index_out_of_range_shows_nothing() {
    // Past the end, negative, fractional and huge
    let body = "<sheetData><row r=\"1\"><c r=\"A1\" t=\"s\"><v>99</v></c><c r=\"B1\" t=\"s\"><v>-1</v></c>\
                <c r=\"C1\" t=\"s\"><v>0.5</v></c><c r=\"D1\" t=\"s\"><v>1e30</v></c></row></sheetData>";
    let book = open_with("e.xlsx", xlsx_of(&[("Data", body)]), None).unwrap();
    let cells = book.window(0, ALL).unwrap();
    assert_eq!(cells.len(), 4);
    assert!(cells.iter().all(|c| c.text.is_empty()));
}

#[test]
fn sheet_csv_of_200_000_rows_reads_within_the_cell_limit() {
    // Two fields a row, well under the desktop limit
    let text: String = (0..200_000).map(|i| format!("{i},row {i}\n")).collect();
    let book = open_with("big.csv", text.into_bytes(), None).unwrap();
    assert_eq!(book.geometry(0).unwrap().used_rows, 200_000);
    assert_eq!(text_at(book.as_ref(), 0, 199_999, 1).unwrap(), "row 199999");
}

#[test]
fn sheet_csv_past_the_field_limit_is_refused() {
    // A hundred windows' worth of fields is the bound, on one line or on many
    let max = vd_formats::limits_for(vd_formats::LimitsProfile::Desktop).max_cell_window * 100;
    let max = usize::try_from(max).unwrap();
    for text in [",".repeat(max + 1), "a\n".repeat(max + 1)] {
        let got = open_with("big.csv", text.into_bytes(), None).map(|_| ());
        assert!(matches!(got, Err(EngineError::CorruptDocument { .. })), "{got:?}");
    }
}

#[test]
fn sheet_search_stops_at_the_engine_cap_without_a_requested_one() {
    // Nobody asks for a maximum, and every cell matches: the engine's own limit cuts the list
    let max = vd_formats::limits_for(vd_formats::LimitsProfile::Desktop).max_search_results;
    let rows = usize::try_from(max).unwrap() + 5;
    let book = open_with("m.csv", "z\n".repeat(rows).into_bytes(), None).unwrap();
    let hits = book.find("z", &FindOptions::default(), &CancelToken::default()).unwrap();
    assert_eq!(hits.len(), usize::try_from(max).unwrap());
}

#[test]
fn sheet_csv_byte_order_mark_is_not_text() {
    // Three marks before a quoted field: decoding drops two, the parser the third, and the field stays quoted
    let book = open_with("b.csv", "\u{feff}\u{feff}\u{feff}\"a,b\",c\n".as_bytes().to_vec(), None).unwrap();
    assert_eq!(text_at(book.as_ref(), 0, 0, 0).unwrap(), "a,b");
}

/// An xlsx whose A1 shares `formula` with the `children` cells below it.
fn shared_book(formula: &str, children: usize) -> Box<dyn SheetHandle> {
    // One master in A1, then a child in each following row
    let mut body = format!("<sheetData><row r=\"1\"><c r=\"A1\"><f t=\"shared\" si=\"0\">{formula}</f></c></row>");
    for row in 2..children + 2 {
        body.push_str(&format!("<row r=\"{row}\"><c r=\"A{row}\"><f t=\"shared\" si=\"0\"/><v>1</v></c></row>"));
    }
    body.push_str("</sheetData>");
    open_with("s.xlsx", xlsx_of(&[("Data", &body)]), None).unwrap()
}

#[test]
fn sheet_shared_formulas_stop_at_the_operator_limit() {
    // 1,024 operators are expanded, one more leaves the child without a formula
    for (operators, expanded) in [(1024, true), (1025, false)] {
        let book = shared_book(&format!("1{}", "+1".repeat(operators)), 1);
        assert_eq!(book.cell_info(0, 1, 0).unwrap().formula.is_some(), expanded, "{operators}");
    }
}

#[test]
fn sheet_shared_formulas_stop_at_the_text_budget() {
    // An 8,000-character formula copied 9,000 times passes the 64 MiB budget near the 8,400th copy
    let book = shared_book(&format!("\"{}\"", "a".repeat(8000)), 9000);
    assert!(book.cell_info(0, 1, 0).unwrap().formula.is_some());
    assert!(book.cell_info(0, 9000, 0).unwrap().formula.is_none());
}

#[test]
fn sheet_find_respects_the_limit_and_the_cancel_token() {
    // A limit of none gives none, of one gives one
    let book = matches_v1("csv");
    let limit = |max| FindOptions { max_results: Some(max), ..FindOptions::default() };
    let all = book.find("e", &FindOptions::default(), &CancelToken::default()).unwrap().len();
    assert!(all > 1);
    for max in [0, 1] {
        let hits = book.find("e", &limit(max), &CancelToken::default()).unwrap();
        assert_eq!(hits.len(), usize::try_from(max).unwrap());
    }
    // A cancelled search stops
    let cancel = CancelToken::default();
    cancel.cancel();
    assert!(matches!(book.find("e", &FindOptions::default(), &cancel), Err(EngineError::Cancelled)));
}

#[test]
fn sheet_every_reader_refuses_empty_and_truncated_files() {
    // One workbook per binary reader, the encrypted one included
    for name in ["xlsx", "xlsb", "ods", "xls", "xls rc4"] {
        let case = recorded(name);
        let password = case.password.as_deref();
        assert!(open_with(&case.file, Vec::new(), password).is_err(), "{name}: empty");
        // Cut anywhere: a typed error or a smaller workbook, never a panic
        for cut in (1..case.bytes.len()).step_by(7) {
            if let Ok(book) = open_with(&case.file, case.bytes[..cut].to_vec(), password) {
                for sheet in 0..u32::try_from(book.sheets().len()).unwrap() {
                    book.window(sheet, ALL).unwrap();
                }
            }
        }
    }
    // Delimited text has no structure to damage: empty is an empty sheet
    for name in ["e.csv", "e.tsv"] {
        let book = open_with(name, Vec::new(), None).unwrap();
        assert_eq!(book.geometry(0).unwrap().used_rows, 0);
    }
}
