//! Ported from `$SRC` detect-kind.test.ts and the kind tests of pdf, vector and design (detection parts).

// Helpers outside #[test] functions unwrap too: a failing unwrap is a failing test
#![allow(clippy::unwrap_used)]

mod common;

use common::{ole, parts, zip};
use vd_contracts::DocumentKind::{Design, Pdf, Sheet, Slides, Vector, Word};
use vd_formats::{Container, Detection, SUPPORTED_FORMATS, detect_kind, extensions_for, format_for_extension};

const PDF: &[u8] = b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\n%%EOF\n";
const VECTOR: &[u8] = b"{\n  \"format\": \"vectorcraft\",\n  \"version\": 4\n}\n";
const DESIGN: &[u8] = b"{\n  \"format\": \"figcraft\",\n  \"version\": 1\n}\n";

fn found(bytes: &[u8], name: &str) -> (Container, Option<vd_contracts::DocumentKind>, Option<&'static str>) {
    let d: Detection = detect_kind(bytes, name);
    (d.container, d.kind, d.format)
}

#[test]
fn figma_zips_and_bare_canvases_are_designs() {
    // [F-FIG-18]
    assert_eq!(found(&parts(&["canvas.fig", "meta.json"]), "x.bin"), (Container::Zip, Some(Design), Some("fig")));
    // The clipboard carries a canvas without a zip around it
    let mut bare = b"fig-kiwi".to_vec();
    bare.resize(32, 0);
    assert_eq!(found(&bare, "x.fig"), (Container::Fig, Some(Design), Some("fig")));
    assert!(!detect_kind(&bare, "x.fig").extension_mismatch);
    assert_eq!(found(&parts(&["document.json"]), "x.figcraft").2, Some("figcraft"));
    let fig = format_for_extension("x.fig").unwrap();
    assert_eq!((fig.kind, fig.format, fig.openable), (Design, "fig", true));
}

#[test]
fn ooxml_main_parts_route_under_a_neutral_name() {
    // [F-CORE-01] the four packaged cases
    let cases = [
        ("word/document.xml", Word, "docx"),
        ("xl/workbook.xml", Sheet, "xlsx"),
        ("xl/workbook.bin", Sheet, "xlsb"),
        ("ppt/presentation.xml", Slides, "pptx"),
    ];
    // The name says nothing, so the content decides
    for (part, kind, format) in cases {
        assert_eq!(found(&parts(&[part]), "x.bin"), (Container::Zip, Some(kind), Some(format)), "{part}");
    }
}

#[test]
fn reads_the_odf_mimetype() {
    // [F-CORE-01] stored as the first entry
    let package = zip(&[("mimetype", b"application/vnd.oasis.opendocument.spreadsheet"), ("content.xml", b"<x/>")]);
    assert_eq!(found(&package, "a.ods"), (Container::Zip, Some(Sheet), Some("ods")));
}

#[test]
fn tells_legacy_binaries_from_encrypted_ooxml() {
    // [F-CORE-01]
    let doc = detect_kind(&ole("WordDocument"), "a.doc");
    assert_eq!((doc.container, doc.kind, doc.format, doc.encrypted), (Container::Ole, Some(Word), Some("doc"), false));
    assert_eq!(found(&ole("Workbook"), "a.xls"), (Container::Ole, Some(Sheet), Some("xls")));
    assert_eq!(found(&ole("PowerPoint Document"), "a.ppt"), (Container::Ole, Some(Slides), Some("ppt")));
    let secret = detect_kind(&ole("EncryptedPackage"), "a.xlsx");
    assert_eq!((secret.encrypted, secret.kind), (true, Some(Sheet)));
}

#[test]
fn recognises_text_formats_by_content_and_extension() {
    // [F-CORE-01]
    let rtf = detect_kind(b"{\\rtf1 hi}", "a.doc");
    assert_eq!((rtf.kind, rtf.format, rtf.extension_mismatch), (Some(Word), Some("rtf"), false));
    assert_eq!(found(b"<!DOCTYPE html><p>x", "a.html").2, Some("html"));
    assert_eq!(found(b"a,b\n1,2", "a.csv"), (Container::Text, Some(Sheet), Some("csv")));
    assert_eq!(found(b"# Title", "a.md"), (Container::Text, Some(Word), Some("md")));
}

#[test]
fn flags_renamed_files_and_refuses_binary_noise() {
    // [F-CORE-01] a renamed file routes by its content
    let renamed = detect_kind(&parts(&["xl/workbook.xml"]), "report.docx");
    assert_eq!((renamed.kind, renamed.extension_mismatch), (Some(Sheet), true));
    assert_eq!(found(&[0, 1, 2, 3, 0, 0], "a.txt").0, Container::Unknown);
    assert_eq!(found(&[], "empty.docx").0, Container::Unknown);
}

#[test]
fn lists_every_openable_extension_per_kind() {
    // [F-CORE-02]
    assert_eq!(format_for_extension("A.DOCX").map(|f| f.kind), Some(Word));
    assert_eq!(format_for_extension("deck.ppt").map(|f| f.openable), Some(false));
    assert_eq!(extensions_for(&[Sheet]), ["xlsx", "xlsm", "xltx", "xlsb", "xls", "ods", "csv", "tsv"]);
}

#[test]
fn knows_the_pdf_kind() {
    // [F-PDF-01]
    let row = format_for_extension("Report.PDF").unwrap();
    assert_eq!((row.kind, row.format, row.openable, row.legacy, row.password), (Pdf, "pdf", true, false, true));
    assert_eq!(extensions_for(&[Pdf]), ["pdf"]);
    assert_eq!(found(PDF, "x.bin"), (Container::Pdf, Some(Pdf), Some("pdf")));
    assert!(detect_kind(PDF, "x.docx").extension_mismatch);
    // Junk before the header counts only with the pdf extension
    let junk = [b"junk\n".as_slice(), PDF].concat();
    assert_eq!(found(&junk, "a.pdf").1, Some(Pdf));
    assert_ne!(found(&junk, "a.txt").1, Some(Pdf));
    assert_eq!(found(b"see %PDF-1.4 inside a note", "a.md").1, Some(Word));
    assert_eq!(found(b"%PDF", "a.pdf").1, None);
}

#[test]
fn knows_the_vector_kind() {
    // [F-VEC-02]
    let row = format_for_extension("Poster.VectorCraft").unwrap();
    assert_eq!(
        (row.kind, row.format, row.openable, row.legacy, row.password),
        (Vector, "vectorcraft", true, false, false)
    );
    assert_eq!(format_for_extension("old.drawcraft").map(|f| f.format), Some("vectorcraft"));
    assert_eq!(extensions_for(&[Vector]), ["vectorcraft", "drawcraft"]);
    assert_eq!(found(VECTOR, "x.bin"), (Container::Json, Some(Vector), Some("vectorcraft")));
    assert!(detect_kind(VECTOR, "x.docx").extension_mismatch);
    // The old format name and a byte-order mark are accepted
    // Past the header window the name is not looked for
    let old = "\u{feff}{ \"format\": \"drawcraft\", \"version\": 1 }".as_bytes();
    assert_eq!(found(old, "a.json").1, Some(Vector));
    assert_eq!(found(b"{ \"format\": \"geojson\" }", "a.json").1, None);
    let late = format!("{{ \"pad\": \"{}\", \"format\": \"vectorcraft\" }}", "x".repeat(5000));
    assert_eq!(found(late.as_bytes(), "a.json").1, None);
}

#[test]
fn sends_gzip_to_the_vector_kind_only_by_extension() {
    // [F-VEC-02]
    let gzip = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255, 1, 2, 3];
    assert_eq!(found(&gzip, "a.vectorcraft"), (Container::Gzip, Some(Vector), Some("vectorcraft")));
    assert_eq!(found(&gzip, "a.drawcraft").1, Some(Vector));
    // The JSON is inside the gzip, so any other name leaves it unknown
    assert_eq!(found(&gzip, "a.bin").1, None);
    assert_eq!(found(b"{ truncated", "a.vectorcraft"), (Container::Json, Some(Vector), Some("vectorcraft")));
    assert_eq!(found(b"{ truncated", "a.bin").1, None);
    assert_eq!(found(&[1, 2, 3, 4], "a.vectorcraft").1, None);
}

#[test]
fn knows_the_design_kind() {
    // [F-FIG-02]
    let row = format_for_extension("App.FigCraft").unwrap();
    assert_eq!(
        (row.kind, row.format, row.openable, row.legacy, row.password),
        (Design, "figcraft", true, false, false)
    );
    assert_eq!(extensions_for(&[Design]), ["figcraft", "fig"]);
    let package = zip(&[("document.json", b"{}"), ("thumbnail.png", &[1, 2, 3])]);
    assert_eq!(found(&package, "x.bin"), (Container::Zip, Some(Design), Some("figcraft")));
    assert_eq!(found(DESIGN, "x.bin"), (Container::Json, Some(Design), Some("figcraft")));
    assert!(detect_kind(DESIGN, "x.docx").extension_mismatch);
    // Other zips and damaged files under other names are not designs
    assert_eq!(found(&parts(&["other.txt"]), "a.bin").1, None);
    assert_eq!(found(b"{ truncated", "a.figcraft"), (Container::Json, Some(Design), Some("figcraft")));
    assert_eq!(found(&[0x50, 0x4b, 3, 4, 1, 2], "a.figcraft"), (Container::Zip, Some(Design), Some("figcraft")));
}

/// Bytes a file of this format starts with, enough for the router.
fn sample(format: &str) -> Vec<u8> {
    // One builder per format id of the table
    // Text formats are told apart by the name alone
    // Legacy and ODF formats by their stream or mimetype
    match format {
        "docx" => parts(&["word/document.xml"]),
        "doc" => ole("WordDocument"),
        "rtf" => b"{\\rtf1}".to_vec(),
        "odt" => zip(&[("mimetype", b"application/vnd.oasis.opendocument.text")]),
        "html" => b"<html>".to_vec(),
        "xlsx" => parts(&["xl/workbook.xml"]),
        "xlsb" => parts(&["xl/workbook.bin"]),
        "xls" => ole("Workbook"),
        "ods" => zip(&[("mimetype", b"application/vnd.oasis.opendocument.spreadsheet")]),
        "pdf" => PDF.to_vec(),
        "vectorcraft" => VECTOR.to_vec(),
        "figcraft" => DESIGN.to_vec(),
        "fig" => parts(&["canvas.fig"]),
        "pptx" => parts(&["ppt/presentation.xml"]),
        "ppt" => ole("PowerPoint Document"),
        "odp" => zip(&[("mimetype", b"application/vnd.oasis.opendocument.presentation")]),
        _ => b"plain text".to_vec(),
    }
}

#[test]
fn every_extension_of_the_table_routes_right() {
    assert_eq!(SUPPORTED_FORMATS.len(), 30);
    // A row added without a sample falls to plain text and fails here
    for row in SUPPORTED_FORMATS {
        let d = detect_kind(&sample(row.format), &format!("file.{}", row.ext));
        assert_eq!((d.kind, d.format, d.extension_mismatch), (Some(row.kind), Some(row.format), false), "{}", row.ext);
    }
}
