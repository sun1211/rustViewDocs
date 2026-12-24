//! Helpers for the sheet tests: the recorded workbooks, opening them and comparing with what v1.0 showed.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use vd_contracts::{CellRange, CivilDateTime, EngineError, SheetHandle};
use vd_engine_base::image::PictureCache;
use vd_engine_base::scene::DEFAULT_PICTURE_BYTES;
use vd_engine_office::sheet::open::{SheetOpen, open_sheet};
use vd_formats::{LimitsProfile, limits_for};

use super::docx::{X, rels, zip};

/// One workbook of `data/sheets.json`.
pub struct Recorded {
    pub file: String,
    pub bytes: Vec<u8>,
    pub password: Option<String>,
    pub v1: Value,
}

#[must_use]
pub fn base64(text: &str) -> Vec<u8> {
    // The standard alphabet; padding and line breaks are skipped
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    // Six bits come in, whole bytes go out
    let (mut held, mut bits, mut out) = (0_u32, 0_u32, Vec::new());
    // The oldest bits leave first
    for six in text.bytes().filter_map(value) {
        held = (held << 6) | u32::from(six);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    out
}

#[must_use]
pub fn recorded(name: &str) -> Recorded {
    // One file holds every case
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/sheets.json");
    let all: Vec<Value> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let v1 = all.into_iter().find(|c| c["name"] == name).unwrap_or_else(|| panic!("no case {name}"));
    let text = |key: &str| v1[key].as_str().map(str::to_owned);
    Recorded { file: text("file").unwrap(), bytes: base64(&text("bytes").unwrap()), password: text("password"), v1 }
}

/// Opens by the file's extension with the desktop limits.
pub fn open_with(file: &str, bytes: Vec<u8>, password: Option<&str>) -> Result<Box<dyn SheetHandle>, EngineError> {
    let format = file.rsplit('.').next().unwrap();
    let limits = limits_for(LimitsProfile::Desktop);
    // The day the oracle was recorded
    let now = CivilDateTime { year: 2026, month: 1, day: 15, hour: 12, minute: 0, second: 0 };
    // No fonts: these tests look at cells and shapes, not at letters
    let (fonts, pictures) = (Arc::default(), Arc::new(Mutex::new(PictureCache::new(DEFAULT_PICTURE_BYTES))));
    let open = SheetOpen { limits, password, encrypted: false, now, fonts, pictures };
    open_sheet(format, bytes, open).map(|(book, _)| book)
}

pub fn open(case: &Recorded) -> Result<Box<dyn SheetHandle>, EngineError> {
    open_with(&case.file, case.bytes.clone(), case.password.as_deref())
}

/// A list of sizes as the recorder wrote it: long ones by their length and the entries off the default.
fn sizes(list: &[f32], usual: f64) -> Value {
    // The same shape the recorder writes
    if list.len() <= 1000 {
        return json!(list);
    }
    // Compared bit for bit with the default
    let other: Vec<_> = list
        .iter()
        .enumerate()
        .filter(|(_, v)| f64::from(**v).to_bits() != usual.to_bits())
        .map(|(i, v)| json!([i, v]))
        .collect();
    json!({ "length": list.len(), "other": other })
}

/// Every difference from what v1.0 showed; drawn objects have recordings of their own (`data/objects.json`).
#[must_use]
pub fn compare(case: &Recorded, book: &dyn SheetHandle) -> Vec<String> {
    let mut found = Vec::new();
    let mut check = |what: String, want: &Value, got: Value| {
        if let Some(first) = vd_test_support::oracle::differences(want, &got).into_iter().next() {
            found.push(format!("{what}: {first}"));
        }
    };
    // What the handle says about the workbook
    let v1 = &case.v1;
    check("info".into(), &v1["info"], json!(book.info()));
    check("tabs".into(), &v1["tabs"], json!(book.sheets()));
    check("styles".into(), &v1["styles"], json!(book.styles()));
    check("outline".into(), &v1["outline"], json!(book.outline()));
    // Then each sheet: sizes, cells, details, notes and links
    for (index, want) in (0_u32..).zip(v1["sheets"].as_array().unwrap()) {
        let geometry = book.geometry(index).unwrap();
        let mut got = json!(geometry);
        got["colWidthsCss"] = sizes(&geometry.col_widths_css, geometry.default_col_width_css);
        got["rowHeightsCss"] = sizes(&geometry.row_heights_css, geometry.default_row_height_css);
        check(format!("geometry/{index}"), &want["geometry"], got);
        let range = CellRange { first_row: 0, first_col: 0, last_row: 140, last_col: 30 };
        // The window the recorder took
        let cells = book.window(index, range).unwrap();
        check(format!("window/{index}"), &want["window"], json!(cells));
        let infos: Vec<_> = cells.iter().map(|c| book.cell_info(index, c.row, c.col).unwrap()).collect();
        check(format!("cells/{index}"), &want["cells"], json!(infos));
        let objects = book.objects(index).unwrap();
        check(format!("comments/{index}"), &want["comments"], json!(objects.comments));
        check(format!("links/{index}"), &want["links"], json!(objects.links));
    }
    // Sheets read on demand have added theirs by now, as v1.0's had
    check("warnings".into(), &v1["warnings"], json!(book.warnings()));
    found
}

/// An `.xlsx` of the given sheet names and the bodies of their `worksheet` elements.
#[must_use]
pub fn xlsx_of(sheets: &[(&str, &str)]) -> Vec<u8> {
    const NS: &str = "xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
        xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
    // The workbook lists the sheets in order
    let entries: String = (1..)
        .zip(sheets)
        .map(|(i, (name, _))| format!("<sheet name=\"{name}\" sheetId=\"{i}\" r:id=\"rId{i}\"/>"))
        .collect();
    // Each with a relationship to its own part
    let targets: Vec<(String, String)> =
        (1..=sheets.len()).map(|i| (format!("rId{i}"), format!("worksheets/sheet{i}.xml"))).collect();
    let listed: Vec<(&str, &str, &str, bool)> =
        targets.iter().map(|(id, target)| (id.as_str(), "worksheet", target.as_str(), false)).collect();
    let mut parts = vec![
        ("xl/workbook.xml".to_owned(), format!("{X}<workbook {NS}><sheets>{entries}</sheets></workbook>")),
        ("xl/_rels/workbook.xml.rels".to_owned(), rels(&listed)),
    ];
    // The parts hold the given bodies
    for (i, (_, body)) in (1..).zip(sheets) {
        parts.push((format!("xl/worksheets/sheet{i}.xml"), format!("{X}<worksheet {NS}>{body}</worksheet>")));
    }
    let files: Vec<(&str, Vec<u8>)> =
        parts.iter().map(|(name, xml)| (name.as_str(), xml.clone().into_bytes())).collect();
    zip(&files)
}
