//! The contract of `DocumentEngine`, one test for each case of `$SRC`; the suite is `vd_test_support::contract`. The engine
//! process runs the same suite in `apps/viewdocs/tests/engine_host.rs`.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use vd_engine::RustEngine;
use vd_test_support::contract::{Case, ContractFile, FILES, cases, file_named};

/// The case for the file of this name.
fn of(case: fn(&'static ContractFile) -> Case, name: &str) -> Case {
    case(file_named(name).unwrap())
}

/// One `#[test]` for each line, on a new engine.
macro_rules! contract {
    ($($(#[$note:meta])* $name:ident: $case:expr;)*) => {$(
        $(#[$note])*
        #[test]
        fn $name() {
            $case.run(&RustEngine::new()).unwrap();
        }
    )*};
}

contract! {
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > [F-CORE-16] reports the contract version and capabilities"
    f_core_16_reports_the_contract_version_and_capabilities: Case::VersionAndCapabilities;
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > [F-CORE-01] rejects non-documents with UnsupportedFormatError"
    f_core_01_rejects_non_documents: Case::NotADocument;
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.docx > [F-CORE-01] detects the kind and format"
    f_core_01_a_docx_detects_the_kind_and_format: of(Case::Detects, "a.docx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.docx > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_docx_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.docx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.docx > [F-CORE-17] honours an aborted signal"
    f_core_17_a_docx_honours_a_cancelled_request: of(Case::Cancelled, "a.docx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.docx > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_docx_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.docx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.xlsx > [F-CORE-01] detects the kind and format"
    f_core_01_a_xlsx_detects_the_kind_and_format: of(Case::Detects, "a.xlsx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.xlsx > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_xlsx_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.xlsx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.xlsx > [F-CORE-17] honours an aborted signal"
    f_core_17_a_xlsx_honours_a_cancelled_request: of(Case::Cancelled, "a.xlsx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.xlsx > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_xlsx_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.xlsx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > slides a.pptx > [F-CORE-01] detects the kind and format"
    f_core_01_a_pptx_detects_the_kind_and_format: of(Case::Detects, "a.pptx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > slides a.pptx > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_pptx_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.pptx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > slides a.pptx > [F-CORE-17] honours an aborted signal"
    f_core_17_a_pptx_honours_a_cancelled_request: of(Case::Cancelled, "a.pptx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > slides a.pptx > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_pptx_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.pptx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.odt > [F-CORE-01] detects the kind and format"
    f_core_01_a_odt_detects_the_kind_and_format: of(Case::Detects, "a.odt");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.odt > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_odt_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.odt");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.odt > [F-CORE-17] honours an aborted signal"
    f_core_17_a_odt_honours_a_cancelled_request: of(Case::Cancelled, "a.odt");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.odt > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_odt_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.odt");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.ods > [F-CORE-01] detects the kind and format"
    f_core_01_a_ods_detects_the_kind_and_format: of(Case::Detects, "a.ods");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.ods > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_ods_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.ods");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.ods > [F-CORE-17] honours an aborted signal"
    f_core_17_a_ods_honours_a_cancelled_request: of(Case::Cancelled, "a.ods");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.ods > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_ods_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.ods");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.rtf > [F-CORE-01] detects the kind and format"
    f_core_01_a_rtf_detects_the_kind_and_format: of(Case::Detects, "a.rtf");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.rtf > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_rtf_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.rtf");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.rtf > [F-CORE-17] honours an aborted signal"
    f_core_17_a_rtf_honours_a_cancelled_request: of(Case::Cancelled, "a.rtf");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.rtf > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_rtf_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.rtf");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.html > [F-CORE-01] detects the kind and format"
    f_core_01_a_html_detects_the_kind_and_format: of(Case::Detects, "a.html");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.html > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_html_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.html");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.html > [F-CORE-17] honours an aborted signal"
    f_core_17_a_html_honours_a_cancelled_request: of(Case::Cancelled, "a.html");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.html > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_html_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.html");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.md > [F-CORE-01] detects the kind and format"
    f_core_01_a_md_detects_the_kind_and_format: of(Case::Detects, "a.md");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.md > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_md_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.md");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.md > [F-CORE-17] honours an aborted signal"
    f_core_17_a_md_honours_a_cancelled_request: of(Case::Cancelled, "a.md");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.md > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_md_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.md");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.txt > [F-CORE-01] detects the kind and format"
    f_core_01_a_txt_detects_the_kind_and_format: of(Case::Detects, "a.txt");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.txt > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_txt_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.txt");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.txt > [F-CORE-17] honours an aborted signal"
    f_core_17_a_txt_honours_a_cancelled_request: of(Case::Cancelled, "a.txt");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.txt > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_txt_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.txt");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.csv > [F-CORE-01] detects the kind and format"
    f_core_01_a_csv_detects_the_kind_and_format: of(Case::Detects, "a.csv");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.csv > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_csv_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.csv");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.csv > [F-CORE-17] honours an aborted signal"
    f_core_17_a_csv_honours_a_cancelled_request: of(Case::Cancelled, "a.csv");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.csv > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_csv_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.csv");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.doc > [F-CORE-01] detects the kind and format"
    f_core_01_a_doc_detects_the_kind_and_format: of(Case::Detects, "a.doc");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.doc > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_doc_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.doc");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.doc > [F-CORE-17] honours an aborted signal"
    f_core_17_a_doc_honours_a_cancelled_request: of(Case::Cancelled, "a.doc");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word a.doc > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_doc_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.doc");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.xls > [F-CORE-01] detects the kind and format"
    f_core_01_a_xls_detects_the_kind_and_format: of(Case::Detects, "a.xls");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.xls > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_xls_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.xls");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.xls > [F-CORE-17] honours an aborted signal"
    f_core_17_a_xls_honours_a_cancelled_request: of(Case::Cancelled, "a.xls");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.xls > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_xls_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.xls");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.xlsb > [F-CORE-01] detects the kind and format"
    f_core_01_a_xlsb_detects_the_kind_and_format: of(Case::Detects, "a.xlsb");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.xlsb > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_xlsb_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.xlsb");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.xlsb > [F-CORE-17] honours an aborted signal"
    f_core_17_a_xlsb_honours_a_cancelled_request: of(Case::Cancelled, "a.xlsb");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > sheet a.xlsb > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_xlsb_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.xlsb");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word secret.docx > [F-CORE-01] detects the kind and format"
    f_core_01_secret_docx_detects_the_kind_and_format: of(Case::Detects, "secret.docx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word secret.docx > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_secret_docx_opens_with_text_and_counts_and_draws: of(Case::Opens, "secret.docx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word secret.docx > [F-CORE-17] honours an aborted signal"
    f_core_17_secret_docx_honours_a_cancelled_request: of(Case::Cancelled, "secret.docx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word secret.docx > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_secret_docx_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "secret.docx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > word secret.docx > [F-WORD-22] asks for the password and rejects a wrong one"
    f_word_22_secret_docx_asks_for_the_password_and_rejects_a_wrong_one: of(Case::AsksForPassword, "secret.docx");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > pdf a.pdf > [F-CORE-01] detects the kind and format"
    f_core_01_a_pdf_detects_the_kind_and_format: of(Case::Detects, "a.pdf");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > pdf a.pdf > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_pdf_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.pdf");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > pdf a.pdf > [F-CORE-17] honours an aborted signal"
    f_core_17_a_pdf_honours_a_cancelled_request: of(Case::Cancelled, "a.pdf");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > pdf a.pdf > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_pdf_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.pdf");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > vector a.vectorcraft > [F-CORE-01] detects the kind and format"
    f_core_01_a_vectorcraft_detects_the_kind_and_format: of(Case::Detects, "a.vectorcraft");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > vector a.vectorcraft > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_vectorcraft_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.vectorcraft");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > vector a.vectorcraft > [F-CORE-17] honours an aborted signal"
    f_core_17_a_vectorcraft_honours_a_cancelled_request: of(Case::Cancelled, "a.vectorcraft");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > vector a.vectorcraft > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_vectorcraft_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.vectorcraft");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > design a.figcraft > [F-CORE-01] detects the kind and format"
    f_core_01_a_figcraft_detects_the_kind_and_format: of(Case::Detects, "a.figcraft");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > design a.figcraft > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_a_figcraft_opens_with_text_and_counts_and_draws: of(Case::Opens, "a.figcraft");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > design a.figcraft > [F-CORE-17] honours an aborted signal"
    f_core_17_a_figcraft_honours_a_cancelled_request: of(Case::Cancelled, "a.figcraft");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > design a.figcraft > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_a_figcraft_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "a.figcraft");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > pdf secret.pdf > [F-CORE-01] detects the kind and format"
    f_core_01_secret_pdf_detects_the_kind_and_format: of(Case::Detects, "secret.pdf");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > pdf secret.pdf > [F-CORE-16] opens, reports text and counts, renders at the requested scale"
    f_core_16_secret_pdf_opens_with_text_and_counts_and_draws: of(Case::Opens, "secret.pdf");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > pdf secret.pdf > [F-CORE-17] honours an aborted signal"
    f_core_17_secret_pdf_honours_a_cancelled_request: of(Case::Cancelled, "secret.pdf");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > pdf secret.pdf > [F-CORE-16] fails truncated copies with typed errors only"
    f_core_16_secret_pdf_fails_cut_off_with_typed_errors_only: of(Case::Truncated, "secret.pdf");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > pdf secret.pdf > [F-WORD-22] asks for the password and rejects a wrong one"
    f_word_22_secret_pdf_asks_for_the_password_and_rejects_a_wrong_one: of(Case::AsksForPassword, "secret.pdf");
    // Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > [F-CORE-16] rejects damaged packages with CorruptDocumentError or UnsupportedFormatError"
    f_core_16_rejects_damaged_packages: Case::DamagedPackage;
}

/// The words `$SRC` looks for at the start of a method name.
const WRITES: [&str; 8] = ["save", "write", "export", "set_cell", "insert", "delete", "edit", "lock"];

// Ported: $SRC packages/engine-ts/test/document-engine.contract.test.ts "DocumentEngine contract > [F-CORE-16] exposes no write API"
#[test]
fn f_core_16_exposes_no_write_api() {
    // The contract itself is checked in `crates/contracts/tests/view_only.rs`; here what the engine adds to it
    let source = include_str!("../src/lib.rs");
    let functions: Vec<&str> = source.split("fn ").skip(1).filter_map(|rest| rest.split(['(', '<']).next()).collect();
    assert!(functions.contains(&"open") && functions.contains(&"register_fonts"), "{functions:?}");
    let writing: Vec<_> = functions.iter().filter(|name| WRITES.iter().any(|word| name.starts_with(word))).collect();
    assert!(writing.is_empty(), "{writing:?}");
}

#[test]
fn the_suite_has_every_case_of_v1() {
    // 78 with the one above; two files have a password
    assert_eq!((FILES.len(), cases().len()), (18, 77));
}
