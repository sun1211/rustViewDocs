//! One function for each target.

use std::sync::OnceLock;

use vd_contracts::{
    CancelToken, CellRange, CivilDateTime, DocumentEngine, EngineDocument, EngineOpenRequest, FindOptions, FontFile,
    FontStyle, OpenLimits, PageRenderRequest, PagedHandle, PointPt, Pos, SheetHandle, ShowStartOptions,
    SlideRenderRequest, SlidesHandle,
};
use vd_engine::RustEngine;
use vd_engine_base::fonts::truetype::Font;
use vd_engine_base::image::{JpegScale, MAX_IMAGE_PIXELS, decode_image, image_size, parse_metafile};
use vd_engine_base::package::cfb::CompoundFile;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_base::package::xml::{XmlLimits, parse_xml, parse_xml_streamed, text_of};
use vd_engine_design::figma::kiwi::{decode_message, decode_schema, value_budget};
use vd_formats::{LimitsProfile, limits_for};

const MB: u64 = 1024 * 1024;
/// Pages, slides or sheets that are read and drawn of each file.
const PARTS: u32 = 3;
/// Small pictures: the readers are tried here, not the speed of filling pixels.
const SCALE: f64 = 0.25;

/// The limits of the smallest profile, with less memory still.
fn limits() -> OpenLimits {
    OpenLimits {
        // Few pages, small parts and pictures
        max_pages: 200,
        max_part_bytes: 32 * MB,
        max_total_bytes: 64 * MB,
        max_media_bytes: 32 * MB,
        max_decoded_image_bytes: 64 * MB,
        max_xml_nodes: 500_000,
        // Depth, entries and the ratio stay as they are
        ..limits_for(LimitsProfile::Mobile)
    }
}

/// One engine for the whole run, as in the app, with one real font so that text is laid out and drawn.
fn engine() -> &'static RustEngine {
    static ENGINE: OnceLock<RustEngine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let bytes: &[u8] = include_bytes!("../../../assets/fonts/files/Carlito-Regular.ttf");
        // Under the name documents ask for
        let font =
            FontFile { id: "Carlito".into(), family: "Carlito".into(), style: FontStyle::Regular, bytes: bytes.into() };
        // Without fonts of the system, so a finding repeats anywhere
        let engine = RustEngine::new();
        engine.register_fonts(&[font]).expect("a font of the pack");
        engine
    })
}

/// Opens `data` under `name` and asks everything the app asks. An error is a good answer.
fn document(name: &str, data: &[u8]) {
    let today = CivilDateTime { year: 2026, month: 1, day: 15, hour: 12, minute: 0, second: 0 };
    let request = EngineOpenRequest { name: name.into(), bytes: data.into(), password: None, limits: limits(), today };
    // The app asks what it is before it opens it
    let _ = engine().detect(data, name);
    match engine().open(request, &CancelToken::default()) {
        Ok(EngineDocument::Word(handle)) => pages(&*handle),
        Ok(EngineDocument::Pdf(handle)) => pages(&*handle),
        Ok(EngineDocument::Vector(handle)) => pages(&*handle),
        Ok(EngineDocument::Design(handle)) => pages(&*handle),
        Ok(EngineDocument::Slides(handle)) => slides(handle),
        Ok(EngineDocument::Sheet(handle)) => sheets(handle),
        Err(_) => {}
    }
    // As after a while without use: nothing of one input is left for the next
    engine().release_memory();
}

/// Text, links, search and pixels of the first pages.
fn pages<H: PagedHandle + ?Sized>(handle: &H) {
    let cancel = CancelToken::default();
    // The first pages stand for the rest
    let count = handle.page_count();
    for page in 0..count.min(PARTS) {
        let _ = handle.page_size(page);
        let _ = handle.render(&PageRenderRequest { page, scale: SCALE }, &cancel);
        let _ = (handle.text_runs(page), handle.links(page));
        let _ = handle.hit_test(page, PointPt { x: 100.0, y: 100.0 });
    }
    // The outline may name pages that do not exist
    let _ = (handle.outline(), handle.warnings(), handle.missing_fonts());
    let _ = handle.find("a", &options(), &cancel);
    let (from, to) = (Pos { page: 0, run: 0, offset: 0 }, Pos { page: 0, run: 5, offset: 3 });
    let _ = (handle.selection_rects(from, to), handle.text(Some((from, to))));
}

fn options() -> FindOptions {
    FindOptions { match_case: false, whole_word: false, max_results: Some(100) }
}

/// The slides at rest, then as a show.
fn slides(mut handle: Box<dyn SlidesHandle>) {
    let cancel = CancelToken::default();
    for slide in 0..handle.slide_count().min(PARTS) {
        let _ = (handle.slide_info(slide), handle.links(slide), handle.text_runs(slide), handle.media(slide));
        let _ = handle.render(&SlideRenderRequest { slide, scale: SCALE, step: None }, &cancel);
    }
    // Asked of the whole deck
    let _ = (handle.outline(), handle.find("a", &options(), &cancel));
    let show = handle.show();
    let mut step = show.start(&ShowStartOptions::default()).ok();
    // In the middle of a transition, and a few clicks on
    for _ in 0..5 {
        if step.is_none() {
            break;
        }
        let _ = show.frame(150.0, SCALE, &cancel);
        step = show.next();
    }
}

/// Cells, objects and a recalculation.
fn sheets(mut handle: Box<dyn SheetHandle>) {
    let cancel = CancelToken::default();
    let _ = handle.styles();
    let count = u32::try_from(handle.sheets().len()).unwrap_or(u32::MAX);
    for sheet in 0..count.min(PARTS) {
        let _ = (handle.geometry(sheet), handle.objects(sheet), handle.cell_info(sheet, 0, 0));
        // A window as large as a screen
        let range = CellRange { first_row: 0, first_col: 0, last_row: 199, last_col: 49 };
        let _ = handle.window(sheet, range);
    }
    let _ = (handle.outline(), handle.find("a", &options(), &cancel));
    // Last, because it changes the cells
    let _ = handle.recalc(None, &cancel);
}

/// Targets that open the input as a file of one format.
macro_rules! documents {
    ($($name:ident: $file:literal;)*) => {$(
        pub fn $name(data: &[u8]) {
            document($file, data);
        }
    )*};
}

documents! {
    docx: "a.docx";
    doc: "a.doc";
    rtf: "a.rtf";
    odt: "a.odt";
    html: "a.html";
    md: "a.md";
    txt: "a.txt";
    pptx: "a.pptx";
    xlsx: "a.xlsx";
    xlsb: "a.xlsb";
    xls: "a.xls";
    ods: "a.ods";
    csv: "a.csv";
    pdf_syntax: "a.pdf";
    vector: "a.vectorcraft";
    design: "a.figcraft";
}

/// The directory and every part, also as XML with its relationships.
pub fn zip(data: &[u8]) {
    let Ok(mut package) = OpcPackage::open(data.to_vec(), limits()) else { return };
    // Every way a reader asks for a part
    let names: Vec<String> = package.names().take(100).map(str::to_owned).collect();
    for name in names {
        let _ = (package.bytes(&name).is_ok(), package.text_head(&name, 1000).is_ok(), package.rels(&name).is_ok());
        let _ = package.xml(&name).is_ok();
    }
}

pub fn cfb(data: &[u8]) {
    let Ok(file) = CompoundFile::parse(data.to_vec(), 32 * MB) else { return };
    let names: Vec<String> = file.names().take(100).map(str::to_owned).collect();
    // Chains of sectors are followed when a stream is read
    for name in names {
        let _ = file.stream(&name);
    }
}

/// Both parsers; they must agree on what is damaged.
pub fn xml(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    // The tree at once, then the one that hands elements over
    let whole = parse_xml(&text, XmlLimits::default());
    let streamed = parse_xml_streamed(&text, XmlLimits::default(), &mut |node, _, _| Some(node));
    assert_eq!(whole.is_ok(), streamed.is_ok(), "one parser takes what the other refuses");
    let _ = whole.map(|root| text_of(Some(&root)));
}

pub fn images(data: &[u8]) {
    let _ = image_size(data);
    for scale in [JpegScale::Full, JpegScale::Eighth] {
        // A decoded picture never has more pixels than it may
        if let Some(bitmap) = decode_image(data, MAX_IMAGE_PIXELS, scale) {
            assert!(u64::from(bitmap.width) * u64::from(bitmap.height) <= MAX_IMAGE_PIXELS);
            assert_eq!(bitmap.rgba.len() as u64, u64::from(bitmap.width) * u64::from(bitmap.height) * 4);
        }
    }
    // Pictures made of commands
    let _ = parse_metafile(data);
}

/// A TrueType font: its tables, and the outlines of many glyphs.
pub fn fonts(data: &[u8]) {
    for lenient in [false, true] {
        // A refused font is a good answer
        let Ok(font) = Font::parse(data.into(), lenient) else { continue };
        for code in (0..0x300).chain([0x4e00, 0x1f600]) {
            let glyph = font.glyph_id(code);
            let _ = (font.advance(glyph), font.kerning(glyph, 3), font.outline(glyph));
        }
        // Glyphs no character leads to
        (0..u16::MAX).step_by(997).for_each(|glyph| drop(font.outline(glyph)));
    }
}

/// A PDF of one page around `objects`, with a table that is rebuilt because there is none.
fn pdf(objects: &[Vec<u8>]) -> Vec<u8> {
    // The catalog and the list of pages are always the same
    let mut out = b"%PDF-1.7\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
        2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n"
        .to_vec();
    objects.iter().for_each(|object| out.extend(object));
    out.extend(b"trailer<</Root 1 0 R>>\n%%EOF");
    out
}

/// Object `number`: a stream with `dict` beside its length.
fn stream(number: u32, dict: &str, data: &[u8]) -> Vec<u8> {
    // The length is right; wrong ones are for `pdf_syntax`
    let mut out = format!("{number} 0 obj<<{dict}/Length {}>>stream\n", data.len()).into_bytes();
    out.extend(data);
    out.extend(b"\nendstream endobj\n");
    out
}

/// The input is what a page draws, with a font, a form, a shading, a pattern and a picture to use.
pub fn pdf_content(data: &[u8]) {
    // Everything a page can use, by name
    let page = b"3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 300]/Contents 4 0 R/Resources<<\
        /Font<</F1 5 0 R>>/XObject<</X1 6 0 R/I1 7 0 R>>/Shading<</S1 8 0 R>>/Pattern<</P1 9 0 R>>\
        /ExtGState<</G1<</ca .5/BM/Multiply/SMask<</S/Luminosity/G 6 0 R>>>>>>>>>>endobj\n";
    let axial = b"8 0 obj<</ShadingType 2/ColorSpace/DeviceRGB/Coords[0 0 300 0]/Extend[true true]\
        /Function<</FunctionType 2/Domain[0 1]/C0[1 0 0]/C1[0 0 1]/N 1>>>>endobj\n";
    // The form draws the input too, which leads to forms inside forms
    let form = "/Type/XObject/Subtype/Form/BBox[0 0 200 200]/Resources<</XObject<</X1 6 0 R>>/Font<</F1 5 0 R>>>>";
    let tile = "/PatternType 1/PaintType 1/TilingType 1/BBox[0 0 20 20]/XStep 20/YStep 20/Resources<<>>";
    let picture = "/Type/XObject/Subtype/Image/Width 2/Height 2/BitsPerComponent 8/ColorSpace/DeviceGray";
    // Object numbers as the page names them
    let file = pdf(&[
        page.to_vec(),
        stream(4, "", data),
        b"5 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj\n".to_vec(),
        stream(6, form, data),
        stream(7, picture, &[0, 80, 160, 255]),
        axial.to_vec(),
        stream(9, tile, b"1 0 0 rg 0 0 10 10 re f"),
    ]);
    document("a.pdf", &file);
}

/// The input is the font program of a page, read as each kind there is, and a character map.
pub fn pdf_fonts(data: &[u8]) {
    // A simple font and a composite one with the same program
    let page = b"3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 300]/Contents 4 0 R\
        /Resources<</Font<</F1 5 0 R/F2 10 0 R>>>>>>endobj\n";
    let content = b"BT /F1 24 Tf 10 200 Td (ABCabc \\001\\002\\377) Tj /F2 24 Tf 0 -50 Td <00010002004100420300> Tj ET";
    // The kind of program and the font that uses it
    for (key, subtype, extra) in [
        ("FontFile", "Type1", ""),
        ("FontFile2", "TrueType", ""),
        ("FontFile3", "Type1", "/Subtype/Type1C"),
        ("FontFile3", "TrueType", "/Subtype/OpenType"),
    ] {
        let simple = format!(
            "5 0 obj<</Type/Font/Subtype/{subtype}/BaseFont/A/FirstChar 65/Widths[600 600]/FontDescriptor 6 0 R\
             /ToUnicode 8 0 R>>endobj\n6 0 obj<</Type/FontDescriptor/FontName/A/Flags 4/{key} 7 0 R>>endobj\n"
        );
        let composite = "10 0 obj<</Type/Font/Subtype/Type0/BaseFont/A/Encoding 8 0 R/DescendantFonts[11 0 R]\
             /ToUnicode 8 0 R>>endobj\n11 0 obj<</Type/Font/Subtype/CIDFontType0/BaseFont/A/FontDescriptor 6 0 R\
             /CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>/W[1[500 600]]>>endobj\n";
        // The input is the program and also the character map
        let file = pdf(&[
            page.to_vec(),
            stream(4, "", content),
            simple.into_bytes(),
            composite.as_bytes().to_vec(),
            stream(7, extra, data),
            stream(8, "/Type/CMap/CMapName/A", data),
        ]);
        // Drawn, so glyphs are looked up and outlined
        document("a.pdf", &file);
    }
}

/// The schema of a Figma file and a message in it: the first two bytes say where the message starts.
pub fn kiwi(data: &[u8]) {
    let Some((head, rest)) = data.split_first_chunk::<2>() else { return };
    let at = usize::from(u16::from_le_bytes(*head)).min(rest.len());
    let (schema, message) = rest.split_at(at);
    let Ok(schema) = decode_schema(schema) else { return };
    let budget = value_budget(message.len() as u64);
    // The name of the root in real files
    let _ = decode_message(&schema, "Message", message, budget, None, &CancelToken::default());
}
