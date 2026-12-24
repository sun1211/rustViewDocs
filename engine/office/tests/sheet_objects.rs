//! Conditional formats, drawn objects and recalculation of workbooks, held to what v1.0 showed for the same bytes
//! (`data/objects.json`, written by `data/generate-objects.ts`), and the limits.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

#[path = "common/sheet.rs"]
#[allow(dead_code)]
mod book;
#[allow(dead_code)]
#[path = "common/docx.rs"]
mod docx;
#[path = "common/objects.rs"]
mod objects;

use std::fmt::Write as _;
use std::sync::LazyLock;

use book::{base64, open_with, xlsx_of};
use docx::{PNG, X, rels, zip};
use objects::exported;
use serde_json::{Value, json};
use vd_contracts::{
    Bitmap, CancelToken, CellRange, CellView, CfIcon, CfLook, DrawItem, EngineError, SheetHandle, SheetObjects,
    SheetPicture, SheetTable,
};
use vd_test_support::corpus::manifest;
use vd_test_support::oracle::differences;

/// What the recorder and the oracle exported.
const EXPORTED: CellRange = CellRange { first_row: 0, first_col: 0, last_row: 199, last_col: 25 };

static RECORDED: LazyLock<Value> = LazyLock::new(|| {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/objects.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
});

/// Opens the recorded workbook of that name and compares its cells and objects with v1.0, sheet by sheet.
fn matches_v1(name: &str) -> Box<dyn SheetHandle> {
    let case = RECORDED["cases"].as_array().unwrap().iter().find(|c| c["name"] == name).unwrap();
    let bytes = base64(case["bytes"].as_str().unwrap());
    let mut book = open_with(case["file"].as_str().unwrap(), bytes, None).unwrap();
    // Some were recorded after a recalculation
    if case["recalc"] == true {
        book.recalc(None, &CancelToken::default()).unwrap();
    }
    // Every sheet was recorded
    let sheets = case["sheets"].as_array().unwrap();
    assert_eq!(book.sheets().len(), sheets.len());
    let mut found = String::new();
    for (index, want) in (0_u32..).zip(sheets) {
        let cells = json!(book.window(index, EXPORTED).unwrap());
        let drawn = exported(json!(book.objects(index).unwrap()));
        // The first few differences of a sheet are enough to point at
        let all = differences(&want["window"], &cells).into_iter().take(5);
        for line in all.chain(differences(&exported(want["objects"].clone()), &drawn).into_iter().take(5)) {
            writeln!(found, "{name}, sheet {index}: {line}").unwrap();
        }
    }
    assert!(found.is_empty(), "{found}");
    book
}

fn at(cells: &[CellView], row: u32, col: u32) -> &CellView {
    cells.iter().find(|c| (c.row, c.col) == (row, col)).unwrap()
}

fn look(cells: &[CellView], row: u32, col: u32) -> CfLook {
    at(cells, row, col).cf.clone().unwrap_or_default()
}

// Ported: packages/engine-ts/test/sheet.test.ts "sheets > [F-SHEET-05] conditional formats: cell value, colour scale, icon sets, expressions"
#[test]
fn sheet_cf_cell_value_colour_scale_icon_sets_and_expressions() {
    let cells = matches_v1("xlsx").window(0, EXPORTED).unwrap();
    // The fill of a cell-value rule and of a colour scale
    assert_eq!(look(&cells, 1, 1).fill.as_deref(), Some("#ffc7ce"));
    assert_eq!(look(&cells, 1, 2).scale_fill.as_deref(), Some("#00ff00"));
    let cells = matches_v1("features").window(0, EXPORTED).unwrap();
    // 10 has the lowest icon and 50 the highest; MOD(A,20)=0 makes 20 and 40 bold
    let icon = |index| Some(CfIcon { set: "3Arrows".to_owned(), index });
    assert_eq!(look(&cells, 1, 0).icon, icon(0));
    assert_eq!(look(&cells, 5, 0).icon, icon(2));
    assert_eq!(look(&cells, 2, 0).bold, Some(true));
    assert_eq!(look(&cells, 1, 0).bold, None);
}

// Ported: packages/engine-ts/test/sheet.test.ts "sheets > [F-SHEET-06] [F-SHEET-07] [F-SHEET-08] [F-SHEET-09] objects: links, comments-free sheet, charts, images, sparklines, tables, filters, outline"
#[test]
fn sheet_objects_links_charts_images_sparklines_tables_filters_and_outline() {
    let found = matches_v1("xlsx").objects(0).unwrap();
    // A link out and one inside, one picture, a chart with its title and a sparkline
    let targets: Vec<_> = found.links.iter().map(|l| l.target.as_str()).collect();
    assert_eq!(targets, ["https://example.com/x", "Hidden!A1"]);
    assert!(found.comments.is_empty());
    assert_eq!(found.images.len(), 1);
    let chart = found.charts.first().unwrap();
    assert_eq!(chart.title.as_deref(), Some("Sales"));
    assert!(chart.drawing.items.len() > 5);
    // Values come from the cells of its range
    let spark = json!(found.sparklines.first().unwrap());
    assert_eq!((&spark["row"], &spark["col"], &spark["kind"]), (&json!(1), &json!(3), &json!("column")));
    assert_eq!(spark["values"], json!([1234.5, 10.0]));
    // The table, the filter and the grouped rows of the other workbook
    let found = matches_v1("features").objects(0).unwrap();
    let range = CellRange { first_row: 0, first_col: 0, last_row: 5, last_col: 1 };
    let style = Some("TableStyleMedium2".to_owned());
    assert_eq!(found.tables, [SheetTable { name: "Quantities".to_owned(), range, header_row: true, style }]);
    assert_eq!(found.auto_filters.len(), 1);
    assert_eq!(found.outline.rows.iter().map(|r| r.index).collect::<Vec<_>>(), [4, 5]);
}

// Ported: packages/engine-ts/test/sheet.test.ts "sheets > [F-SHEET-10] [F-SHEET-11] recalculation is on request: shared formulas, names, lookups and text functions"
#[test]
fn sheet_recalculation_is_on_request() {
    let before = matches_v1("features");
    // Before it, the stale values of the file; a shared formula shows its own text
    let info = before.cell_info(0, 3, 1).unwrap();
    assert_eq!((info.formula.as_deref(), info.text.as_str()), (Some("=A4*2"), "0"));
    // After it, shared formulas, defined names, lookups and dates have been evaluated
    let cells = matches_v1("features recalculated").window(0, EXPORTED).unwrap();
    for (row, col, text) in [(3, 1, "60"), (0, 2, "150"), (0, 3, "60"), (0, 4, "2024-02-29")] {
        assert_eq!(at(&cells, row, col).text, text);
    }
}

fn two_sheets(first: &str, second: &str) -> Box<dyn SheetHandle> {
    open_with("t.xlsx", xlsx_of(&[("One", first), ("Two", second)]), None).unwrap()
}

// Ported: packages/engine-ts/test/sheet-lazy.test.ts "lazy sheet reading > [F-PERF-21] recalculation reads the sheets a formula refers to, when it needs them"
#[test]
fn sheet_lazy_recalculation_reads_the_sheets_a_formula_refers_to() {
    let one = "<sheetData><row r=\"1\"><c r=\"A1\"><f>Two!A1*2</f><v>0</v></c></row></sheetData>";
    let two = "<sheetData><row r=\"1\"><c r=\"A1\"><v>5</v></c></row></sheetData>";
    let mut book = two_sheets(one, two);
    assert_eq!(at(&book.window(0, EXPORTED).unwrap(), 0, 0).text, "0");
    // Nothing asked for the second sheet before
    book.recalc(Some(0), &CancelToken::default()).unwrap();
    assert_eq!(at(&book.window(0, EXPORTED).unwrap(), 0, 0).text, "10");
    // A sheet that no formula refers to is not read: a damaged one gives its warning only when it is shown
    let mut book = two_sheets(two, "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></row>");
    book.recalc(Some(0), &CancelToken::default()).unwrap();
    assert!(book.warnings().is_empty());
    book.window(1, EXPORTED).unwrap();
    assert_eq!(book.warnings().len(), 1);
    // Referring to it reads it
    let mut book = two_sheets(one, "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></row>");
    book.recalc(Some(0), &CancelToken::default()).unwrap();
    assert_eq!(book.warnings().len(), 1);
}

// Ported: packages/engine-ts/test/sheet-legacy.test.ts "sheet comments and conditional formats from other formats > [F-SHEET-13] reads .ods annotations and calcext conditional formats"
#[test]
fn sheet_legacy_ods_annotations_and_conditional_formats() {
    let bytes = corpus("sheet/r-db0c4360.ods");
    let book = open_with("r.ods", bytes, None).unwrap();
    // The annotation is the cell's comment, with its author
    let comments = json!(book.objects(0).unwrap().comments);
    assert_eq!(comments, json!([{ "row": 0, "col": 0, "text": "Check this", "author": "Ann" }]));
    assert_eq!(book.cell_info(0, 0, 0).unwrap().note.as_deref(), Some("Check this"));
    let cells = book.window(0, EXPORTED).unwrap();
    // ">5" gives 6 to 8 the red, bold style, "between(2;3)" gives 2 and 3 the blue one
    let hot = look(&cells, 6, 0);
    assert_eq!((hot.fill.as_deref(), hot.bold), (Some("#ff0000"), Some(true)));
    assert_eq!(look(&cells, 1, 0).fill.as_deref(), Some("#0000ff"));
    assert_eq!(at(&cells, 3, 0).cf, None);
    // The colour scale runs from red to green
    assert_eq!(look(&cells, 0, 1).scale_fill.as_deref(), Some("#ff0000"));
    assert_eq!(look(&cells, 2, 1).scale_fill.as_deref(), Some("#00ff00"));
}

/// The bytes of a corpus file.
fn corpus(path: &str) -> Vec<u8> {
    manifest().unwrap().into_iter().find(|f| f.path == path).unwrap().bytes().unwrap()
}

// Ported: packages/engine-ts/test/sheet-legacy.test.ts "sheet comments and conditional formats from other formats > [F-SHEET-13] reads .xls cell notes (OBJ, TXO + CONTINUE, NOTE)"
#[test]
fn sheet_legacy_xls_cell_notes() {
    let book = open_with("n.xls", corpus("sheet/n-4e62db49.xls"), None).unwrap();
    // The text comes from the TXO of the same object, the author from NOTE
    let comments = json!(book.objects(0).unwrap().comments);
    assert_eq!(comments, json!([{ "row": 1, "col": 1, "text": "Old note", "author": "Cy" }]));
}

// Ported: packages/engine-ts/test/sheet-legacy.test.ts "sheet comments and conditional formats from other formats > [F-SHEET-13] reads .xlsb comments from the sheet's comments part"
#[test]
fn sheet_legacy_xlsb_comments() {
    let comments = |name| {
        let case = book::recorded(name);
        json!(book::open(&case).unwrap().objects(0).unwrap().comments)
    };
    // Author 1 is the second author record
    let expected = json!([{ "row": 0, "col": 1, "text": "Binary note", "author": "Bob" }]);
    assert_eq!(comments("xlsb with comments"), expected);
    // Without the part there are none
    assert_eq!(comments("xlsb"), json!([]));
}

/// A one-sheet workbook whose drawing holds the anchors: columns of 64 px, rows of 20 px.
fn with_drawing(anchors: &str) -> Vec<u8> {
    const NS: &str = "xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
        xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
    // The default size is 64 by 20 px
    let sheet = format!(
        "{X}<worksheet {NS}><sheetFormatPr defaultRowHeight=\"15\" defaultColWidth=\"9.140625\"/><sheetData>\
         <row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData><drawing r:id=\"rId1\"/></worksheet>"
    );
    let workbook =
        format!("{X}<workbook {NS}><sheets><sheet name=\"S\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>");
    // The anchors are all it holds
    let drawing = format!("{X}<xdr:wsDr xmlns:xdr=\"d\" xmlns:a=\"a\" xmlns:r=\"r\">{anchors}</xdr:wsDr>");
    // The drawing may refer to one picture
    zip(&[
        ("xl/workbook.xml", workbook.into_bytes()),
        ("xl/_rels/workbook.xml.rels", rels(&[("rId1", "worksheet", "worksheets/sheet1.xml", false)]).into_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.into_bytes()),
        (
            "xl/worksheets/_rels/sheet1.xml.rels",
            rels(&[("rId1", "drawing", "../drawings/drawing1.xml", false)]).into_bytes(),
        ),
        ("xl/drawings/drawing1.xml", drawing.into_bytes()),
        ("xl/drawings/_rels/drawing1.xml.rels", rels(&[("rId1", "image", "../media/i.png", false)]).into_bytes()),
        ("xl/media/i.png", PNG.to_vec()),
    ])
}

/// An anchor between two cells, as (column, row), around a shape.
fn anchor((c0, r0): (u32, u32), (c1, r1): (u32, u32), body: &str) -> String {
    // The corners lie exactly on cell borders
    let point = |tag: &str, c: u32, r: u32| {
        format!(
            "<xdr:{tag}><xdr:col>{c}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{r}</xdr:row>\
             <xdr:rowOff>0</xdr:rowOff></xdr:{tag}>"
        )
    };
    // From one corner to the other
    format!("<xdr:twoCellAnchor>{}{}{body}</xdr:twoCellAnchor>", point("from", c0, r0), point("to", c1, r1))
}

fn solid(color: &str) -> String {
    format!("<a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill>")
}

/// A shape with centred text in 14 pt bold, and attributes on its name and transform.
fn sp(geometry: &str, fill: &str, text: &str, [name, xfrm]: [&str; 2]) -> String {
    // 100 by 50 px of its own, which the anchor overrides
    // Clipped at the bottom, in the middle both ways
    let run = format!("<a:rPr sz=\"1400\" b=\"1\">{}</a:rPr><a:t>{text}</a:t>", solid("112233"));
    format!(
        "<xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"2\" name=\"s\"{name}/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm{xfrm}>\
         <a:off x=\"0\" y=\"0\"/><a:ext cx=\"952500\" cy=\"476250\"/></a:xfrm>{geometry}{fill}</xdr:spPr><xdr:txBody>\
         <a:bodyPr vertOverflow=\"clip\" anchor=\"ctr\"/><a:p><a:pPr algn=\"ctr\"/><a:r>{run}</a:r></a:p></xdr:txBody>\
         </xdr:sp>"
    )
}

fn preset(name: &str) -> String {
    format!("<a:prstGeom prst=\"{name}\"/>")
}

fn objects_of(anchors: &str) -> SheetObjects {
    open_with("s.xlsx", with_drawing(anchors), None).unwrap().objects(0).unwrap()
}

/// The primitives of each drawn anchor.
fn shapes_of(anchors: &str) -> Vec<Vec<DrawItem>> {
    objects_of(anchors).charts.into_iter().map(|c| c.drawing.items).collect()
}

const PLAIN: [&str; 2] = ["", ""];

// Ported: packages/engine-ts/test/sheet-shapes.test.ts "sheet shapes > [F-SHEET-07] a filled shape with text becomes a path or rect plus a text primitive"
#[test]
fn sheet_shapes_filled_shape_with_text_is_a_box_and_a_text() {
    let shapes = shapes_of(&anchor((1, 1), (4, 5), &sp(&preset("rect"), &solid("FFCC00"), "Hello", PLAIN)));
    // The box has the fill; the text has the run's own colour and weight
    let [DrawItem::Rect { fill, .. }, DrawItem::Text { text, color, font, .. }] = shapes[0].as_slice() else {
        panic!("{:?}", shapes[0]);
    };
    assert_eq!(fill.as_deref(), Some("#ffcc00"));
    assert_eq!((text.as_str(), color.as_str(), font.bold), ("Hello", "#112233", true));
    // 14 pt
    assert!((font.size - 14.0 * 96.0 / 72.0).abs() < 1e-9);
}

// Ported: packages/engine-ts/test/sheet-shapes.test.ts "sheet shapes > [F-SHEET-07] theme colours with lumMod/lumOff resolve against the workbook theme"
#[test]
fn sheet_shapes_theme_colours_resolve_against_the_workbook_theme() {
    let tint = "<a:schemeClr val=\"accent1\"><a:lumMod val=\"20000\"/><a:lumOff val=\"80000\"/></a:schemeClr>";
    let fill = format!("<a:solidFill>{tint}</a:solidFill>");
    // This workbook has no theme part, so Office's is used
    let shapes = shapes_of(&anchor((1, 1), (4, 5), &sp(&preset("ellipse"), &fill, "x", PLAIN)));
    // The first accent, lightened to 80 %: a pale blue
    let DrawItem::Path { fill: Some(fill), .. } = &shapes[0][0] else { panic!("{:?}", shapes[0]) };
    let channel = |i: usize| u8::from_str_radix(&fill[i..i + 2], 16).unwrap();
    assert_eq!(fill.len(), 7);
    assert!([1, 3, 5].into_iter().all(|i| channel(i) > 0xc0), "{fill}");
    assert!(channel(5) > channel(1), "{fill}");
}

// Ported: packages/engine-ts/test/sheet-shapes.test.ts "sheet shapes > [F-SHEET-07] a quarter-turned arrow keeps its visual bounding box and is drawn as a polygon"
#[test]
fn sheet_shapes_quarter_turned_arrow_keeps_its_box() {
    // Clockwise by 90 degrees
    let arrow = sp(&preset("downArrow"), &solid("00FF00"), "", ["", " rot=\"5400000\""]);
    let found = objects_of(&anchor((1, 1), (4, 5), &arrow));
    let DrawItem::Path { d, fill, xf: Some(xf), .. } = &found.charts[0].drawing.items[0] else { panic!("no path") };
    assert_eq!(fill.as_deref(), Some("#00ff00"));
    // The anchor is 192 x 80 px, so before the turn the arrow is 80 wide and 192 high, about the same centre
    let (xs, ys) = points(d);
    let span = |v: &[f64]| v.iter().fold(f64::MIN, |a, b| a.max(*b)) - v.iter().fold(f64::MAX, |a, b| a.min(*b));
    assert!((span(&xs) - 80.0).abs() < 0.02 && (span(&ys) - 192.0).abs() < 0.02, "{d}");
    assert_eq!((xf.rot, xf.cx, xf.cy), (90.0, 100.0, 44.0));
}

/// The coordinates of a path of straight lines.
fn points(d: &str) -> (Vec<f64>, Vec<f64>) {
    let numbers: Vec<f64> = d.split([' ', 'M', 'L', 'Z']).filter_map(|t| t.parse().ok()).collect();
    numbers.as_chunks::<2>().0.iter().map(|p| (p[0], p[1])).unzip()
}

/// The pixels of an object of a workbook with these anchors.
fn pixels_of(anchors: &str, picture: SheetPicture, scale: f64) -> Result<Bitmap, EngineError> {
    let book = open_with("s.xlsx", with_drawing(anchors), None).unwrap();
    book.picture(0, picture, scale, &CancelToken::default())
}

/// The four bytes of the pixel at these parts of the width and the height.
fn pixel(bitmap: &Bitmap, x: f64, y: f64) -> [u8; 4] {
    let at = |part: f64, size: u32| (part * f64::from(size)) as usize;
    let start = (at(y, bitmap.height) * bitmap.width as usize + at(x, bitmap.width)) * 4;
    bitmap.rgba[start..start + 4].try_into().unwrap()
}

#[test]
fn sheet_picture_of_a_turned_shape_is_turned_and_clear_around_it() {
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    // Clockwise by 90 degrees, an arrow that points down points to the left
    let arrow = |xfrm| anchor((1, 1), (4, 5), &sp(&preset("downArrow"), &solid("00FF00"), "", ["", xfrm]));
    let turned = pixels_of(&arrow(" rot=\"5400000\""), SheetPicture::Chart(0), 2.0).unwrap();
    // 192 x 80 px and a margin of 4 on each side, twice as large
    assert_eq!((turned.width, turned.height), (400, 176));
    let edges = |b: &Bitmap| [(0.03, 0.5), (0.95, 0.5), (0.03, 0.1), (0.95, 0.1)].map(|(x, y)| pixel(b, x, y) == GREEN);
    // The point is on the left and the shaft on the right, both in the middle of the height
    assert_eq!(edges(&turned), [true, true, false, false]);
    assert_eq!(pixel(&turned, 0.03, 0.1)[3], 0, "the cells show through");
    // With a flip along its own length it points to the right: the tip is as thin as the shaft is not
    let flipped = pixels_of(&arrow(" rot=\"5400000\" flipV=\"1\""), SheetPicture::Chart(0), 2.0).unwrap();
    let is_green_above = |b: &Bitmap| [0.1, 0.9].map(|x| pixel(b, x, 0.35) == GREEN);
    assert_eq!((is_green_above(&turned), is_green_above(&flipped)), ([false, true], [true, false]));
}

#[test]
fn sheet_picture_has_the_size_of_its_place_and_an_unknown_one_is_refused() {
    let picture = picture("", "", "<a:ext cx=\"952500\" cy=\"476250\"/>");
    // Over three columns and four rows
    let anchors = anchor((1, 1), (4, 5), &picture);
    let drawn = pixels_of(&anchors, SheetPicture::Image(0), 0.5).unwrap();
    assert_eq!((drawn.width, drawn.height), (96, 40));
    assert_ne!(pixel(&drawn, 0.5, 0.5)[3], 0, "something is drawn");
    // Neither a second one nor a chart
    for other in [SheetPicture::Image(1), SheetPicture::Chart(0)] {
        assert_eq!(pixels_of(&anchors, other, 1.0), Err(EngineError::Validation { field: "picture".into() }));
    }
    // More pixels than a bitmap may have
    assert_eq!(pixels_of(&anchors, SheetPicture::Image(0), 640.0), Err(EngineError::OutOfMemory));
}

fn connector(name: &str, line: &str) -> String {
    // It has a width and no height
    format!(
        "<xdr:cxnSp><xdr:nvCxnSpPr><xdr:cNvPr id=\"3\" name=\"c\"/><xdr:cNvCxnSpPr/></xdr:nvCxnSpPr><xdr:spPr>\
         <a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"952500\" cy=\"0\"/></a:xfrm>{}<a:ln>{}<a:tailEnd type=\"triangle\"/>\
         </a:ln></xdr:spPr></xdr:cxnSp>",
        preset(name),
        solid(line) // The line and its arrowhead share the colour
    )
}

// Ported: packages/engine-ts/test/sheet-shapes.test.ts "sheet shapes > [F-SHEET-07] connectors are lines with an arrowhead, even when they have no height"
#[test]
fn sheet_shapes_connector_without_height_is_a_line_with_an_arrowhead() {
    let shapes = shapes_of(&anchor((1, 2), (4, 2), &connector("straightConnector1", "0000FF")));
    // The line, then its arrowhead in the same colour
    let [DrawItem::Line { color, .. }, DrawItem::Path { fill, .. }] = shapes[0].as_slice() else {
        panic!("{:?}", shapes[0]);
    };
    assert_eq!((color.as_str(), fill.as_deref()), ("#0000ff", Some("#0000ff")));
}

fn group(children: &str) -> String {
    let space = "<a:off x=\"0\" y=\"0\"/><a:ext cx=\"1000\" cy=\"1000\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"1000\" cy=\"1000\"/>";
    format!("<xdr:grpSp><xdr:grpSpPr><a:xfrm>{space}</a:xfrm></xdr:grpSpPr>{children}</xdr:grpSp>")
}

fn half(x: u32) -> String {
    let at = format!("<a:off x=\"{x}\" y=\"0\"/><a:ext cx=\"500\" cy=\"1000\"/>");
    sp(&preset("rect"), &solid("FF0000"), "", PLAIN)
        .replace("<a:off x=\"0\" y=\"0\"/><a:ext cx=\"952500\" cy=\"476250\"/>", &at)
}

// Ported: packages/engine-ts/test/sheet-shapes.test.ts "sheet shapes > [F-SHEET-07] group children are placed by the group's child space"
#[test]
fn sheet_shapes_group_places_its_children() {
    let shapes = shapes_of(&anchor((0, 0), (10, 10), &group(&[half(0), half(500)].concat())));
    // Two halves of 320 px, after the margin
    let boxes: Vec<_> = shapes[0]
        .iter()
        .map(|i| if let DrawItem::Rect { x, w, .. } = i { (*x, *w) } else { panic!("{i:?}") })
        .collect();
    assert_eq!(boxes, [(4.0, 320.0), (324.0, 320.0)]);
}

// Ported: packages/engine-ts/test/sheet-shapes.test.ts "sheet shapes > [F-SHEET-07] hidden shapes and shapes with neither fill nor line draw nothing"
#[test]
fn sheet_shapes_hidden_and_unpainted_shapes_draw_nothing() {
    let hidden = sp(&preset("rect"), &solid("FF0000"), "", [" hidden=\"1\"", ""]);
    let bare = sp(&preset("rect"), "<a:noFill/>", "", PLAIN);
    let anchors = [hidden, bare].map(|shape| anchor((0, 0), (2, 2), &shape)).concat();
    // The hidden one has no anchor; the other has one, and nothing in it
    assert_eq!(shapes_of(&anchors), [vec![]]);
}

// Ported: packages/engine-ts/test/sheet-shapes.test.ts "sheet shapes > [F-SHEET-07] long text wraps inside the box and clipped lines are dropped"
#[test]
fn sheet_shapes_long_text_wraps_and_is_clipped() {
    let words = "alpha beta gamma delta epsilon zeta eta theta iota kappa";
    // Two columns of 64 px and one row of 20 px
    let shapes = shapes_of(&anchor((0, 0), (2, 1), &sp(&preset("rect"), &solid("FFFFFF"), words, PLAIN)));
    let lines: Vec<_> = shapes[0]
        .iter()
        .filter_map(|i| if let DrawItem::Text { y, text, .. } = i { Some((*y, text.as_str())) } else { None })
        .collect();
    // More than one line in a box of one row: some are cut, and none starts below it
    assert!(!lines.is_empty());
    assert!(lines.iter().all(|(y, text)| *y < 40.0 && text.len() < words.len()), "{lines:?}");
    let shown: usize = lines.iter().map(|(_, text)| text.split_whitespace().count()).sum();
    assert!(shown < 10, "{lines:?}");
}

// Ported: packages/engine-ts/test/sheet-shapes.test.ts "sheet shapes > [F-SHEET-07] callout pointers follow their adjust values"
#[test]
fn sheet_shapes_callout_pointer_follows_its_adjusts() {
    // Straight down, by 150 % of the height
    let guides = "<a:gd name=\"adj1\" fmla=\"val 0\"/><a:gd name=\"adj2\" fmla=\"val 150000\"/>";
    let geometry = format!("<a:prstGeom prst=\"wedgeRectCallout\"><a:avLst>{guides}</a:avLst></a:prstGeom>");
    let shapes = shapes_of(&anchor((1, 1), (4, 5), &sp(&geometry, &solid("FFFF00"), "", PLAIN)));
    let DrawItem::Path { d, .. } = &shapes[0][0] else { panic!("{:?}", shapes[0]) };
    // The box is 80 px high; the tip is 1.5 heights below its centre
    let (_, ys) = points(d);
    let lowest = ys.iter().fold(f64::MIN, |a, b| a.max(*b));
    let highest = ys.iter().fold(f64::MAX, |a, b| a.min(*b));
    assert!(lowest - highest > 80.0 * 1.5, "{d}");
}

// Ported: packages/engine-ts/test/sheet-shapes.test.ts "sheet shapes > [F-SHEET-07] cylinders, arcs and elbow connectors are drawn as paths"
#[test]
fn sheet_shapes_cylinders_and_elbow_connectors_are_paths() {
    let painted = format!("{}<a:ln>{}</a:ln>", solid("00AAFF"), solid("000000"));
    let can = anchor((1, 1), (4, 5), &sp(&preset("can"), &painted, "", PLAIN));
    let elbow = anchor((1, 1), (4, 5), &connector("bentConnector3", "FF0000"));
    let shapes = shapes_of(&[can, elbow].concat());
    // The cylinder's outline and the front rim of its top
    assert_eq!(shapes[0].iter().filter(|i| matches!(i, DrawItem::Path { .. })).count(), 2);
    // The elbow has three bends, then an arrowhead
    let [DrawItem::Path { d, stroke, .. }, DrawItem::Path { .. }] = shapes[1].as_slice() else {
        panic!("{:?}", shapes[1]);
    };
    assert_eq!(stroke.as_deref(), Some("#ff0000"));
    assert_eq!(d.matches('L').count(), 3);
}

fn picture(xfrm: &str, crop: &str, size: &str) -> String {
    // It refers to the one picture of the drawing
    format!(
        "<xdr:pic><xdr:blipFill><a:blip r:embed=\"rId1\"/>{crop}</xdr:blipFill><xdr:spPr><a:xfrm{xfrm}>\
         <a:off x=\"0\" y=\"0\"/>{size}</a:xfrm></xdr:spPr></xdr:pic>"
    )
}

// Ported: packages/engine-ts/test/sheet-shapes.test.ts "sheet shapes > [F-SHEET-07] a rotated and cropped picture becomes a transformed image primitive; plain pictures stay images"
#[test]
fn sheet_shapes_turned_and_cropped_picture_is_an_image_primitive() {
    let size = "<a:ext cx=\"952500\" cy=\"476250\"/>";
    let turned = picture(" rot=\"5400000\"", "<a:srcRect l=\"10000\"/>", size);
    let plain = picture("", "<a:srcRect/>", size);
    let found = objects_of(&[anchor((1, 1), (4, 5), &turned), anchor((5, 1), (8, 5), &plain)].concat());
    // The plain one stays encoded
    assert_eq!(found.images.len(), 1);
    assert_eq!(&*found.images[0].bytes, PNG);
    // v1.0's SVG writer drew the other as a turned group with a clipped picture; painters get the same two facts here
    let [DrawItem::Image { crop: Some(crop), xf: Some(xf), .. }] = found.charts[0].drawing.items.as_slice() else {
        panic!("{:?}", found.charts[0].drawing.items);
    };
    assert!((crop.l - 0.1).abs() < 1e-9);
    assert_eq!(xf.rot, 90.0);
}

// Ported: packages/engine-ts/test/sheet-shapes.test.ts "sheet shapes > [F-SHEET-07] pictures inside groups are drawn"
#[test]
fn sheet_shapes_picture_inside_a_group_is_drawn() {
    let inner = picture("", "", "<a:ext cx=\"500\" cy=\"1000\"/>");
    let shapes = shapes_of(&anchor((0, 0), (10, 10), &group(&inner)));
    // Half of the 640 px
    let [DrawItem::Image { w, .. }] = shapes[0].as_slice() else { panic!("{:?}", shapes[0]) };
    assert_eq!(*w, 320.0);
}

#[test]
fn sheet_objects_every_recorded_workbook_matches_v1() {
    // Presets, connectors, turns, text layout, fills, groups, pictures, anchors, rules of every kind, sparklines
    for case in RECORDED["cases"].as_array().unwrap() {
        matches_v1(case["name"].as_str().unwrap());
    }
}

#[test]
fn sheet_recalculation_refuses_an_unknown_sheet_and_stops_when_cancelled() {
    let body = "<sheetData><row r=\"1\"><c r=\"A1\"><f>1+1</f><v>0</v></c></row></sheetData>";
    let mut book = two_sheets(body, body);
    let text = |book: &dyn SheetHandle, sheet| at(&book.window(sheet, EXPORTED).unwrap(), 0, 0).text.clone();
    // Neither touches a cell
    assert!(matches!(book.recalc(Some(2), &CancelToken::default()), Err(EngineError::Validation { .. })));
    let cancelled = CancelToken::default();
    cancelled.cancel();
    assert!(matches!(book.recalc(None, &cancelled), Err(EngineError::Cancelled)));
    assert_eq!((text(book.as_ref(), 0), text(book.as_ref(), 1)), ("0".to_owned(), "0".to_owned()));
    // One sheet, then all
    book.recalc(Some(1), &CancelToken::default()).unwrap();
    assert_eq!((text(book.as_ref(), 0), text(book.as_ref(), 1)), ("0".to_owned(), "2".to_owned()));
    book.recalc(None, &CancelToken::default()).unwrap();
    assert_eq!(text(book.as_ref(), 0), "2");
}

#[test]
fn sheet_shapes_stop_at_their_limits() {
    let shape = sp(&preset("rect"), &solid("FF0000"), "", PLAIN);
    // 2,000 shapes per sheet, over all anchors
    let count = |n: usize| {
        let anchors = [anchor((0, 0), (2, 2), &group(&shape.repeat(n))), anchor((0, 0), (2, 2), &shape)].concat();
        shapes_of(&anchors).iter().map(Vec::len).sum::<usize>()
    };
    assert_eq!((count(1998), count(1999), count(2000)), (1999, 2000, 2000));
    // Groups eight deep; a ninth is not entered
    let nested = |depth: usize| (0..depth).fold(shape.clone(), |inner, _| group(&inner));
    assert_eq!(shapes_of(&anchor((0, 0), (2, 2), &nested(8))).len(), 1);
    assert_eq!(shapes_of(&anchor((0, 0), (2, 2), &nested(9))).len(), 0);
    // An object over 8,000 px (125 columns of 64 px) is left out
    assert_eq!(shapes_of(&anchor((0, 0), (125, 2), &shape)).len(), 1);
    assert_eq!(shapes_of(&anchor((0, 0), (126, 2), &shape)).len(), 0);
}

#[test]
fn sheet_shapes_text_stops_at_its_limit() {
    let run = |text: &str| format!("<a:r><a:t>{text}</a:t></a:r>");
    // One long run, then a short one that can be told apart
    let kept = |first: usize| {
        let runs = [run(&"a".repeat(first)), run("b")].concat();
        let body = format!(
            "<xdr:sp><xdr:spPr>{}</xdr:spPr><xdr:txBody><a:p>{runs}</a:p></xdr:txBody></xdr:sp>",
            preset("rect")
        );
        let shapes = shapes_of(&anchor((0, 0), (2, 2), &body));
        shapes[0].iter().any(|i| matches!(i, DrawItem::Text { text, .. } if text == "b"))
    };
    // No run is read once 20,000 characters are kept
    assert!(kept(19_999));
    assert!(!kept(20_000));
}

#[test]
fn sheet_objects_stop_at_the_sparkline_limits() {
    // The same sparkline many times over
    let sparks = |n: usize, range: &str| {
        let one = format!("<sparkline><f>{range}</f><sqref>B1</sqref></sparkline>");
        let list = format!("<sparklineGroup><sparklines>{}</sparklines></sparklineGroup>", one.repeat(n));
        let body = format!("<sheetData/><extLst><ext><sparklineGroups>{list}</sparklineGroups></ext></extLst>");
        open_with("s.xlsx", xlsx_of(&[("S", &body)]), None).unwrap().objects(0).unwrap().sparklines
    };
    // 10,000 on a sheet, 512 values each: a whole column is not read
    assert_eq!((sparks(10_000, "A1").len(), sparks(10_001, "A1").len()), (10_000, 10_000));
    assert_eq!((sparks(1, "A1:A511")[0].values.len(), sparks(1, "A1:A1048576")[0].values.len()), (511, 512));
}

#[test]
fn sheet_objects_with_hostile_numbers_do_not_crash() {
    let shape = sp(&preset("wedgeRectCallout"), &solid("FF0000"), "text", ["", " rot=\"NaN\""]);
    let odd = ["NaN", "Infinity", "-Infinity", "-1", "1.5", "1e308", "99999999999999999999", "", "x"];
    // Each as a column, an offset and a size
    for value in odd {
        let at = |c: &str, off: &str| {
            format!(
                "<xdr:col>{c}</xdr:col><xdr:colOff>{off}</xdr:colOff><xdr:row>0</xdr:row><xdr:rowOff>0</xdr:rowOff>"
            )
        };
        let to = "<xdr:to><xdr:col>3</xdr:col><xdr:row>3</xdr:row></xdr:to>";
        let ext = format!("<xdr:ext cx=\"{value}\" cy=\"9525\"/>");
        // All three kinds of anchor
        let anchors = [
            format!("<xdr:twoCellAnchor><xdr:from>{}</xdr:from>{to}{shape}</xdr:twoCellAnchor>", at(value, "0")),
            format!("<xdr:twoCellAnchor><xdr:from>{}</xdr:from>{to}{shape}</xdr:twoCellAnchor>", at("0", value)),
            format!("<xdr:oneCellAnchor><xdr:from>{}</xdr:from>{ext}{shape}</xdr:oneCellAnchor>", at("1", "0")),
            format!("<xdr:absoluteAnchor><xdr:pos x=\"{value}\" y=\"0\"/>{ext}{shape}</xdr:absoluteAnchor>"),
        ];
        // What is drawn has a place on the sheet
        for chart in objects_of(&anchors.concat()).charts {
            assert!(chart.rect.x.is_finite() && chart.rect.y.is_finite(), "{value}: {:?}", chart.rect);
            assert!(chart.rect.w <= 8008.0 && chart.rect.h <= 8008.0, "{value}: {:?}", chart.rect);
        }
    }
}

#[test]
fn sheet_cf_percentile_outside_the_numbers_draws_nothing() {
    // v1.0 gave a colour scale the colour "#NaNNaNNaN" and a bar no length at all
    let threshold = "<cfvo type=\"percentile\" val=\"133\"/><cfvo type=\"max\"/>";
    let scale = format!("<colorScale>{threshold}<color rgb=\"FF000000\"/><color rgb=\"FFFFFFFF\"/></colorScale>");
    let rules = format!(
        "<cfRule type=\"colorScale\" priority=\"1\">{scale}</cfRule>\
         <cfRule type=\"dataBar\" priority=\"2\"><dataBar>{threshold}</dataBar></cfRule>"
    );
    let cells = "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"B1\"><v>2</v></c></row></sheetData>";
    let block = format!("<conditionalFormatting sqref=\"A1:B1\">{rules}</conditionalFormatting>");
    let book = open_with("c.xlsx", xlsx_of(&[("S", &format!("{cells}{block}"))]), None).unwrap();
    // Both cells take part in both rules
    for cell in book.window(0, EXPORTED).unwrap() {
        let look = cell.cf.unwrap();
        assert_eq!(look.scale_fill, None);
        assert_eq!(look.bar.unwrap().frac, 0.0);
    }
}

#[test]
fn sheet_cf_with_hostile_rules_does_not_crash() {
    let nested = "(".repeat(5000);
    let long = format!("A1{}", "+A1".repeat(20_000));
    // Deep, long, self-referring and half-written formulas, over the whole grid
    let formulas = [nested.as_str(), long.as_str(), "SUM(A:XFD)", "INDIRECT(\"A1\")", "\"", "A1:"];
    let kinds = [
        "type=\"expression\"",
        "type=\"cellIs\" operator=\"between\"",
        "type=\"top10\" rank=\"-5\"",
        "type=\"top10\" rank=\"NaN\"",
    ];
    // Every kind with every formula
    let mut rules = String::new();
    for kind in kinds {
        for formula in formulas {
            write!(rules, "<cfRule {kind}><formula>{}</formula></cfRule>", formula.replace('"', "&quot;")).unwrap();
        }
    }
    let empty = "<cfRule/><cfRule type=\"colorScale\"/><cfRule type=\"iconSet\"/><cfRule type=\"dataBar\"/>";
    let cells = "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"B1\"><v>2</v></c></row></sheetData>";
    let block = format!("<conditionalFormatting sqref=\"A1:XFD1048576\">{rules}{empty}</conditionalFormatting>");
    let book = open_with("c.xlsx", xlsx_of(&[("S", &format!("{cells}{block}"))]), None).unwrap();
    // The two cells are still there
    assert_eq!(book.window(0, EXPORTED).unwrap().len(), 2);
}
