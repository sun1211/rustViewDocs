//! Word drawings: text boxes, shapes, groups, VML, charts, SmartArt, watermarks, equations in the page, metafiles and
//! the pictures of a drawn page (`$SRC` `test/word-shapes`, `word-view`, `word-vector`, `metafile` and others).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

// The builders and probes shared with the reader tests; not every one is used here
#[allow(dead_code)]
#[path = "common/docx.rs"]
mod docx;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use docx::*;
use vd_contracts::{Bitmap, LinkTarget, RectPt, WordHandle};
use vd_engine_base::image::{PictureCache, decode_image};
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_base::scene::{DEFAULT_PICTURE_BYTES, ImageCache, scale_path, translate_path};
use vd_engine_office::word::docx::read_docx;
use vd_engine_office::word::handle::WordDeps;
use vd_engine_office::word::open_model;

const URI: &str = "http://schemas.microsoft.com/office/word/2010";
const PAGE_BREAK: &str = "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>";

fn emu(points: f64) -> i64 {
    (points * 12_700.0).round() as i64
}

/// One shape: place on the page and size in points, story and looks.
#[derive(Clone, Copy, Default)]
struct Shape<'a> {
    at: [f64; 4],
    text: &'a str,
    fill: &'a str,
    body: &'a str,
    xfrm: &'a str,
}

/// A `wps:wsp` whose own offset is (ox, oy).
fn wsp(s: Shape<'_>, ox: f64, oy: f64) -> String {
    // No fill and no story unless the shape asks for them
    let [_, _, w, h] = s.at;
    let fill = if s.fill.is_empty() {
        "<a:noFill/>".to_owned()
    } else {
        format!("<a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>", s.fill)
    };
    // The story sits in a text box element
    let story = if s.text.is_empty() {
        String::new()
    } else {
        format!("<wps:txbx><w:txbxContent>{}</w:txbxContent></wps:txbx>", s.text)
    };
    format!(
        "<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm{}><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{fill}<a:ln><a:noFill/></a:ln></wps:spPr>{story}<wps:bodyPr \
         {}/></wps:wsp>",
        s.xfrm,
        // Place, size and body properties in drawing units
        emu(ox),
        emu(oy),
        emu(w),
        emu(h),
        s.body
    )
}

/// A drawing anchored on the page, inside a run.
fn anchored(at: [f64; 4], graphic: &str, kind: &str) -> String {
    // Anchored on the page, so the numbers are page points
    let [x, y, w, h] = at.map(emu);
    // Offset and size are in drawing units
    format!(
        "<w:drawing><wp:anchor behindDoc=\"0\"><wp:positionH relativeFrom=\"page\"><wp:posOffset>{x}</wp:posOffset>\
         </wp:positionH><wp:positionV relativeFrom=\"page\"><wp:posOffset>{y}</wp:posOffset></wp:positionV><wp:extent \
         cx=\"{w}\" cy=\"{h}\"/><wp:wrapNone/><a:graphic><a:graphicData uri=\"{URI}/wordprocessing{kind}\">{graphic}\
         </a:graphicData></a:graphic></wp:anchor></w:drawing>"
    )
}

/// A paragraph of one run holding `inner`.
fn run(inner: &str) -> String {
    format!("<w:p><w:r>{inner}</w:r></w:p>")
}

/// An anchored shape in its own paragraph.
fn boxed(s: Shape<'_>) -> String {
    run(&anchored(s.at, &wsp(s, 0.0, 0.0), "Shape"))
}

fn text(t: &str) -> String {
    para(t, "", "")
}

/// A group of `members` whose child space is `child` points, framed at `at`.
fn group(at: [f64; 4], child: (f64, f64), members: &str) -> String {
    // The child space is mapped onto the frame
    let (w, h, cw, ch) = (emu(at[2]), emu(at[3]), emu(child.0), emu(child.1));
    let wgp = format!(
        "<wpg:wgp><wpg:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/><a:chOff x=\"0\" \
         y=\"0\"/><a:chExt cx=\"{cw}\" cy=\"{ch}\"/></a:xfrm></wpg:grpSpPr>{members}</wpg:wgp>"
    );
    run(&anchored(at, &wgp, "Group"))
}

/// A document of a body, its first page at one pixel per point.
fn page(pack: &Pack) -> (Box<dyn WordHandle>, Bitmap) {
    let h = open(pack.bytes());
    let b = render(h.as_ref(), 0, 1.0);
    (h, b)
}

fn of(body: String) -> (Box<dyn WordHandle>, Bitmap) {
    page(&Pack { body, ..Pack::default() })
}

/// The bounding box [x0, y0, x1, y1] of pixels that are not near-white within a region.
fn ink(b: &Bitmap, region: [u32; 4]) -> [u32; 4] {
    // Grow the box over every pixel that is not background
    let mut found = [u32::MAX, u32::MAX, 0, 0];
    for y in region[1]..region[3] {
        for x in region[0]..region[2] {
            // Finding nothing fails the test
            if pixel(b, f64::from(x), f64::from(y)).iter().all(|&c| c > 200) {
                continue;
            }
            found = [found[0].min(x), found[1].min(y), found[2].max(x), found[3].max(y)];
        }
    }
    assert!(found[0] != u32::MAX, "no ink");
    found
}

fn warned(h: &dyn WordHandle, code: &str) -> bool {
    codes(&h.warnings()).iter().any(|c| c == code)
}

fn close(found: f64, wanted: f64, tolerance: f64) {
    assert!((found - wanted).abs() <= tolerance, "{found} is not within {tolerance} of {wanted}");
}

/// A solid PNG, stored without compression.
fn png(w: u32, h: u32, at: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    // CRC-32 of a chunk type and data
    let crc = |data: &[u8]| {
        !data.iter().fold(u32::MAX, |mut c, &byte| {
            c ^= u32::from(byte);
            for _ in 0..8 {
                c = if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            c
        })
    };
    let chunk = |out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]| {
        // A chunk is length, type, data, CRC
        out.extend((data.len() as u32).to_be_bytes());
        let typed = [kind.as_slice(), data].concat();
        out.extend(&typed);
        out.extend(crc(&typed).to_be_bytes());
    };
    // One filter byte before each row
    let mut raw = Vec::new();
    for y in 0..h {
        // Signature, header (8-bit RGB), raster and end
        raw.push(0);
        (0..w).for_each(|x| raw.extend(at(x, y)));
    }
    // A zlib stream of one stored block and its Adler-32
    let length = raw.len() as u16;
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), &v| {
        let a = (a + u32::from(v)) % 65_521;
        (a, (b + a) % 65_521)
    });
    // One filter byte per row, then the pixels
    let mut z = vec![0x78, 0x01, 0x01];
    z.extend(length.to_le_bytes());
    z.extend((!length).to_le_bytes());
    z.extend(&raw);
    z.extend(((b << 16) | a).to_be_bytes());
    // Adler-32 closes the zlib stream
    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    let header = [&w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

fn blue() -> Vec<u8> {
    png(4, 4, |_, _| [0, 0, 255])
}

// v1.0: [F-WORD-33]
#[test]
fn word_draws_an_anchored_text_box_with_its_fill_and_insets() {
    let words = text("Hello box");
    let (h, b) =
        of(boxed(Shape { at: [100.0, 200.0, 300.0, 100.0], fill: "FFFF00", text: &words, ..Shape::default() }));
    // The fill covers the box away from the text, and nothing is drawn outside it
    assert!(near(pixel(&b, 380.0, 290.0), [255, 255, 0], 60));
    assert_eq!(pixel(&b, 90.0, 250.0), WHITE);
    // The text sits inside the default insets and is in the text layer once
    assert_eq!(texts(h.as_ref(), 0).iter().filter(|t| *t == "Hello box").count(), 1);
    let at = run_of(h.as_ref(), "Hello box");
    close(at.x, 107.2, 0.5);
    assert!(at.y >= 203.1 && at.y < 230.0, "{}", at.y);
}

// v1.0: [F-WORD-33]
#[test]
fn word_reads_the_choice_of_alternate_content_so_text_appears_once() {
    // One paragraph holds both alternatives
    let words = text("Only once");
    let shape = Shape { at: [100.0, 200.0, 300.0, 60.0], text: &words, ..Shape::default() };
    // The same box as the wps Choice and as the VML Fallback Word writes for old readers
    let vml = format!(
        "<w:pict><v:shape type=\"#_x0000_t202\"><v:textbox><w:txbxContent>{words}</w:txbxContent></v:textbox></v:shape></w:pict>"
    );
    let choice = anchored(shape.at, &wsp(shape, 0.0, 0.0), "Shape");
    let both = format!(
        "<mc:AlternateContent><mc:Choice Requires=\"wps\">{choice}</mc:Choice><mc:Fallback>{vml}</mc:Fallback></mc:AlternateContent>"
    );
    let (h, _) = of(run(&both));
    assert_eq!(texts(h.as_ref(), 0).iter().filter(|t| *t == "Only once").count(), 1);
    assert!(!warned(h.as_ref(), "object-not-drawn"));
}

// v1.0: [F-WORD-33]
#[test]
fn word_takes_the_fallback_for_an_unknown_requirement() {
    let alt = "<mc:AlternateContent><mc:Choice Requires=\"zzz\"><w:r><w:t>from choice</w:t></w:r></mc:Choice>\
        <mc:Fallback><w:r><w:t>from fallback</w:t></w:r></mc:Fallback></mc:AlternateContent>";
    let (h, _) = of(format!("<w:p>{alt}</w:p>"));
    // Only the fallback's words are read
    let all = texts(h.as_ref(), 0).join(" ");
    assert!(all.contains("from fallback") && !all.contains("from choice"), "{all}");
}

// v1.0: [F-WORD-33]
#[test]
fn word_maps_a_group_child_space_onto_its_frame() {
    // A 400 × 200 child space in a 200 × 100 frame: the red member lands in the lower-right quarter
    let red = Shape { at: [0.0, 0.0, 200.0, 100.0], fill: "FF0000", ..Shape::default() };
    let (_, b) = of(group([150.0, 300.0, 200.0, 100.0], (400.0, 200.0), &wsp(red, 200.0, 100.0)));
    assert!(near(pixel(&b, 300.0, 375.0), [255, 0, 0], 60));
    assert_eq!(pixel(&b, 200.0, 325.0), WHITE);
}

// v1.0: [F-WORD-33]
#[test]
fn word_draws_pictures_and_text_boxes_of_one_group() {
    // The picture member refers to a media part
    let side = emu(40.0);
    let picture = format!(
        "<pic:pic><pic:nvPicPr><pic:cNvPr id=\"1\" name=\"p\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip \
         r:embed=\"rId20\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" \
         y=\"0\"/><a:ext cx=\"{side}\" cy=\"{side}\"/></a:xfrm><a:prstGeom prst=\"rect\"/></pic:spPr></pic:pic>"
    );
    let words = text("Next to it");
    let label = Shape { at: [0.0, 0.0, 160.0, 40.0], text: &words, ..Shape::default() };
    let members = format!("{picture}{}", wsp(label, 40.0, 0.0));
    // The text box sits 40 pt to its right
    let (h, b) = page(&Pack {
        body: group([100.0, 100.0, 200.0, 40.0], (200.0, 40.0), &members),
        parts: vec![("word/media/blue.png", blue())],
        rels: vec![("rId20", "image", "media/blue.png", false)],
        ..Pack::default()
    });
    // The picture at the frame origin; the text 40 pt in, plus its inset
    assert!(near(pixel(&b, 120.0, 120.0), [0, 0, 255], 60));
    close(run_of(h.as_ref(), "Next to it").x, 147.2, 0.5);
    assert!(!warned(h.as_ref(), "image-skipped"));
}

// v1.0: [F-WORD-33]
#[test]
fn word_anchors_box_text_top_middle_or_bottom() {
    // The line position for one vertical anchor
    let words = text("Anchored");
    let y = |anchor: &str| {
        let body = format!("anchor=\"{anchor}\"");
        let s = Shape { at: [100.0, 100.0, 200.0, 100.0], text: &words, body: &body, ..Shape::default() };
        run_of(of(boxed(s)).0.as_ref(), "Anchored").y
    };
    let (top, middle, bottom) = (y("t"), y("ctr"), y("b"));
    assert!(top < middle && middle < bottom);
    // The bottom text ends near the box's bottom edge less its inset
    assert!(bottom > 176.4, "{bottom}");
}

// v1.0: [F-WORD-33]
#[test]
fn word_wraps_box_text_unless_wrap_is_none() {
    // Counts the lines the words end up on
    let long: Vec<String> = (0..12).map(|i| format!("word{i}")).collect();
    let words = text(&long.join(" "));
    let lines = |body: &str| {
        let s = Shape { at: [100.0, 100.0, 120.0, 200.0], text: &words, body, ..Shape::default() };
        texts(of(boxed(s)).0.as_ref(), 0).iter().filter(|t| t.starts_with("word")).count()
    };
    // Several lines by default, one with wrap="none"
    assert!(lines("") > 2);
    assert_eq!(lines("wrap=\"none\""), 1);
}

// v1.0: [F-WORD-33]
#[test]
fn word_keeps_links_inside_a_text_box() {
    // The relationship comes from the document part
    let link = "<w:p><w:hyperlink r:id=\"rId30\"><w:r><w:t>the site</w:t></w:r></w:hyperlink></w:p>";
    let s = Shape { at: [100.0, 100.0, 200.0, 40.0], text: link, ..Shape::default() };
    let rels = vec![("rId30", "hyperlink", "https://example.com/", true)];
    let (h, _) = page(&Pack { body: boxed(s), rels, ..Pack::default() });
    let links = h.links(0);
    assert_eq!(links.len(), 1);
    assert!(matches!(&links[0].target, LinkTarget::Url { url } if url == "https://example.com/"));
    // The click region is where the text is drawn
    assert!(links[0].rect.x >= 100.0 && links[0].rect.y >= 100.0);
}

// v1.0: [F-WORD-33]
#[test]
fn word_shows_live_page_numbers_inside_a_text_box() {
    let field = "<w:p><w:fldSimple w:instr=\"PAGE\"><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p>";
    let s = Shape { at: [100.0, 100.0, 100.0, 30.0], text: field, ..Shape::default() };
    let (h, _) = of(boxed(s) + PAGE_BREAK + &boxed(s));
    // The same box reads 1 on the first page and 2 on the second
    assert_eq!(h.page_count(), 2);
    assert!(texts(h.as_ref(), 0).iter().any(|t| t == "1"));
    assert!(texts(h.as_ref(), 1).iter().any(|t| t == "2"));
}

// v1.0: [F-WORD-33]
#[test]
fn word_turns_vertical_text_and_rotated_boxes() {
    let words = text("Rotated label");
    let s = Shape { at: [100.0, 100.0, 40.0, 200.0], text: &words, body: "vert=\"vert270\"", ..Shape::default() };
    let (_, b) = of(boxed(s));
    // Bottom to top: taller than wide, inside the box's columns
    let [x0, y0, x1, y1] = ink(&b, [90, 90, 160, 320]);
    assert!(y1 - y0 > 2 * (x1 - x0) && x0 >= 100 && x1 <= 140, "{x0} {y0} {x1} {y1}");
    // A wide box turned a quarter turn becomes a tall one, text along with it
    let turned = text("Turned box");
    let s = Shape { at: [100.0, 100.0, 200.0, 40.0], text: &turned, xfrm: " rot=\"5400000\"", ..Shape::default() };
    let [x0, y0, x1, y1] = ink(&of(boxed(s)).1, [100, 20, 320, 320]);
    assert!(y1 - y0 > 2 * (x1 - x0), "{x0} {y0} {x1} {y1}");
}

// v1.0: [F-WORD-33]
#[test]
fn word_draws_a_line_whose_frame_has_no_height() {
    // A red 3 pt line, 200 pt long
    let line = format!(
        "<wps:wsp><wps:cNvCnPr/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"0\"/></a:xfrm>\
         <a:prstGeom prst=\"line\"><a:avLst/></a:prstGeom><a:ln w=\"38100\"><a:solidFill><a:srgbClr val=\"FF0000\"/>\
         </a:solidFill></a:ln></wps:spPr><wps:bodyPr/></wps:wsp>",
        emu(200.0)
    );
    let (_, b) = of(run(&anchored([100.0, 400.0, 200.0, 0.0], &line, "Shape")));
    // Red along the line, none beside it
    assert!(near(pixel(&b, 200.0, 400.0), [255, 0, 0], 60));
    assert_eq!(pixel(&b, 200.0, 410.0), WHITE);
}

/// A numbering part of one decimal list.
fn numbering() -> Vec<u8> {
    // One level, numbered "1." with a hanging indent
    format!(
        "{X}<w:numbering {NS}><w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt \
         w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/><w:pPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr></w:lvl>\
         </w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>"
    )
    .into_bytes()
}

// v1.0: [F-WORD-33]
#[test]
fn word_numbers_list_items_inside_a_text_box() {
    let item = |t: &str| para(t, "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>", "");
    let items = item("alpha") + &item("beta");
    let s = Shape { at: [100.0, 100.0, 300.0, 100.0], text: &items, ..Shape::default() };
    let (h, _) = page(&Pack { body: boxed(s), parts: vec![("word/numbering.xml", numbering())], ..Pack::default() });
    // The labels are part of the line text
    assert_eq!(texts(h.as_ref(), 0), ["1.\talpha", "2.\tbeta"]);
}

// v1.0: [F-WORD-14]
#[test]
fn word_makes_a_paragraph_of_floating_objects_as_tall_as_its_mark() {
    let s = Shape { at: [300.0, 500.0, 50.0, 20.0], fill: "00FF00", ..Shape::default() };
    let drawing = anchored(s.at, &wsp(s, 0.0, 0.0), "Shape");
    let first = format!("<w:p><w:pPr><w:rPr><w:sz w:val=\"80\"/></w:rPr></w:pPr><w:r>{drawing}</w:r></w:p>");
    let (h, _) = of(first + &text("Below"));
    // Top margin 72 plus a 40 pt line
    assert!(run_of(h.as_ref(), "Below").y >= 112.0);
}

// v1.0: [F-WORD-33]
#[test]
fn word_stops_at_nested_text_boxes_and_keeps_rendering() {
    // Ten boxes, each inside the one before
    let mut inner = text("deepest");
    for _ in 0..10 {
        let s = Shape { at: [0.0, 0.0, 200.0, 100.0], text: &inner, ..Shape::default() };
        inner = boxed(s);
    }
    // The outer paragraph still renders and the dropped levels are reported
    let (h, b) = of(inner + &text("still here"));
    assert!(b.width > 0);
    assert!(texts(h.as_ref(), 0).iter().any(|t| t == "still here"));
    assert!(warned(h.as_ref(), "object-not-drawn"));
}

// v1.0: [F-WORD-33]
#[test]
fn word_caps_the_text_boxes_read_from_one_group() {
    // 400 boxes: the first 256 are read, the rest reported and skipped
    let members: String = (0..400)
        .map(|i| {
            // Laid out in a grid, in reading order
            let words = text(&format!("n{i}"));
            let s = Shape { at: [0.0, 0.0, 20.0, 10.0], text: &words, ..Shape::default() };
            wsp(s, f64::from(i % 20) * 10.0, f64::from(i / 20) * 10.0)
        })
        .collect();
    let (h, _) = of(group([100.0, 100.0, 200.0, 200.0], (200.0, 200.0), &members));
    let names = texts(h.as_ref(), 0);
    assert!(names.iter().any(|t| t == "n0") && !names.iter().any(|t| t == "n399"));
    assert!(warned(h.as_ref(), "object-not-drawn"));
}

/// The distance between the first lines of two paragraphs in the given styles.
fn gap(first: &str, second: &str) -> f64 {
    // Two styles with 20 pt after, one of them contextual
    let style = |id: &str, extra: &str| {
        format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:pPr><w:spacing w:after=\"400\"/>{extra}</w:pPr></w:style>"
        )
    };
    let styles =
        format!("{X}<w:styles {NS}>{}{}</w:styles>", style("Item", "<w:contextualSpacing/>"), style("Plain", ""));
    // The distance includes whatever spacing survives
    let styled = |t: &str, id: &str| para(t, &format!("<w:pStyle w:val=\"{id}\"/>"), "");
    let body = styled("one", first) + &styled("two", second);
    let (h, _) = page(&Pack { body, parts: vec![("word/styles.xml", styles.into_bytes())], ..Pack::default() });
    run_of(h.as_ref(), "two").y - run_of(h.as_ref(), "one").y
}

// v1.0: [F-WORD-34]
#[test]
fn word_drops_the_space_between_neighbours_of_a_contextual_style() {
    // The same spacing without the flag keeps its 20 pt
    let (tight, loose) = (gap("Item", "Item"), gap("Plain", "Plain"));
    close(loose - tight, 20.0, 0.5);
    assert!(tight < 20.0);
}

// v1.0: [F-WORD-34]
#[test]
fn word_keeps_the_space_between_different_styles() {
    close(gap("Item", "Plain"), gap("Plain", "Plain"), 0.5);
}

/// A pie chart part of three slices.
fn pie() -> Vec<u8> {
    // Values 1, 2 and 3 make three slices
    let point = |i: u32| format!("<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", i + 1);
    format!(
        "{X}<c:chartSpace xmlns:c=\"c\" xmlns:a=\"a\"><c:chart><c:plotArea><c:pieChart><c:ser><c:val><c:numRef>\
         <c:numCache><c:ptCount val=\"3\"/>{}{}{}</c:numCache></c:numRef></c:val></c:ser></c:pieChart></c:plotArea>\
         </c:chart></c:chartSpace>",
        // Only the cached values are needed to draw
        point(0),
        point(1),
        point(2)
    )
    .into_bytes()
}

const CHART: &str = "<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart \
    r:id=\"rId5\"/></a:graphicData></a:graphic>";

/// An inline chart, then a SmartArt anchored on the page at (300, 520) with text after it.
fn vector_pack() -> Pack<'static> {
    // The chart where an inline picture would go
    let inline = run(&format!(
        "<w:drawing><wp:inline><wp:extent cx=\"{}\" cy=\"{}\"/>{CHART}</wp:inline></w:drawing>",
        emu(300.0),
        emu(200.0)
    ));
    let ids = "<dgm:relIds r:dm=\"rId6\" r:lo=\"rId7\"/>";
    // The SmartArt is found through its data relationship
    let art = anchored([300.0, 520.0, 200.0, 100.0], ids, "Shape")
        .replace(&format!("{URI}/wordprocessingShape"), "x/diagram");
    let body = format!("{inline}<w:p><w:r>{art}</w:r><w:r><w:t>After the diagram</w:t></w:r></w:p>");
    let drawing = format!(
        "{X}<dsp:drawing xmlns:dsp=\"d\" {NS}><dsp:spTree><dsp:sp><dsp:nvSpPr><dsp:cNvPr id=\"0\" name=\"\"/>\
         <dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"/><a:solidFill><a:srgbClr val=\"00AA00\"/></a:solidFill></dsp:spPr><dsp:txBody>\
         <a:bodyPr anchor=\"ctr\"/><a:p><a:pPr algn=\"ctr\"/><a:r><a:rPr sz=\"1200\"/><a:t>Plan</a:t></a:r></a:p>\
         </dsp:txBody></dsp:sp></dsp:spTree></dsp:drawing>",
        emu(200.0),
        // Its saved drawing is one green box with a word
        emu(100.0)
    );
    Pack {
        body,
        parts: vec![
            ("word/charts/chart1.xml", pie()),
            // Chart, diagram data and drawing parts with their relationships
            ("word/diagrams/data1.xml", b"<dgm:dataModel xmlns:dgm=\"d\"><dgm:ptLst/></dgm:dataModel>".to_vec()),
            ("word/diagrams/drawing1.xml", drawing.into_bytes()),
        ],
        rels: vec![
            ("rId5", "chart", "charts/chart1.xml", false),
            ("rId6", "diagramData", "diagrams/data1.xml", false),
            ("rId10", "diagramDrawing", "diagrams/drawing1.xml", false),
        ],
        ..Pack::default()
    }
}

/// How many pixels of a box are not near-white.
fn coloured(b: &Bitmap, x: f64, y: f64, w: f64, h: f64) -> usize {
    count(b, 1.0, RectPt { x, y, w, h }, |c| c.iter().any(|&v| v < 230))
}

// v1.0: [F-WORD-27]
#[test]
fn word_draws_an_inline_chart_where_the_picture_would_go() {
    let (h, b) = page(&vector_pack());
    // The pie fills the middle of the frame at the top-left margin
    assert!(coloured(&b, 182.0, 132.0, 80.0, 80.0) > 4000);
    assert!(!warned(h.as_ref(), "image-skipped"));
}

// v1.0: [F-WORD-27]
#[test]
fn word_draws_smart_art_from_its_saved_drawing() {
    // The green box is at the page position, its word in the text layer
    let (h, b) = page(&vector_pack());
    assert!(near(pixel(&b, 310.0, 530.0), [0, 0xaa, 0], 70), "{:?}", pixel(&b, 310.0, 530.0));
    let all = texts(h.as_ref(), 0);
    assert!(all.iter().any(|t| t == "Plan") && all.iter().any(|t| t == "After the diagram"), "{all:?}");
}

/// A 150 pt chart anchored at the left margin with a wrap element, then a long paragraph.
fn wrapped(wrap: &str) -> (Box<dyn WordHandle>, Bitmap) {
    // Enough words to pass the bottom of the box
    let words: Vec<String> = (0..160).map(|i| format!("word{i}")).collect();
    let side = emu(150.0);
    let drawing = format!(
        "<w:drawing><wp:anchor behindDoc=\"0\" distL=\"0\" distR=\"{}\" distT=\"0\" distB=\"0\"><wp:positionH \
         relativeFrom=\"margin\"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"paragraph\">\
         <wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx=\"{side}\" cy=\"{side}\"/>{wrap}{CHART}</wp:anchor>\
         </w:drawing>",
        emu(9.0)
    );
    // The box is at the top left of the text area
    let body =
        format!("<w:p><w:r>{drawing}</w:r><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>", words.join(" "));
    // The chart and its caption share one paragraph
    page(&Pack {
        body,
        parts: vec![("word/charts/chart1.xml", pie())],
        rels: vec![("rId5", "chart", "charts/chart1.xml", false)],
        ..Pack::default()
    })
}

// v1.0: [F-WORD-14]
#[test]
fn word_wraps_text_around_a_square_wrapped_object() {
    // The chart itself is drawn in the box
    let (h, b) = wrapped("<wp:wrapSquare wrapText=\"bothSides\"/>");
    let runs: Vec<_> = h.text_runs(0).into_iter().filter(|r| r.text.starts_with("word")).collect();
    // Lines beside the box start after it and its distance; lines below start at the margin
    let beside: Vec<_> = runs.iter().filter(|r| r.rect.y + r.rect.h <= 222.0).collect();
    let below: Vec<_> = runs.iter().filter(|r| r.rect.y >= 222.0).collect();
    assert!(beside.len() > 3 && beside.iter().all(|r| r.rect.x >= 230.5));
    assert!(below.len() > 3 && below.iter().all(|r| (r.rect.x - 72.0).abs() < 0.5));
    assert!(coloured(&b, 112.0, 112.0, 70.0, 70.0) > 1000);
}

// v1.0: [F-WORD-14]
#[test]
fn word_leaves_text_alone_for_objects_that_do_not_wrap() {
    close(wrapped("<wp:wrapNone/>").0.text_runs(0)[0].rect.x, 72.0, 0.5);
}

// v1.0: [F-WORD-27]
#[test]
fn word_moves_and_scales_path_data_without_touching_arc_flags() {
    assert_eq!(translate_path("M0 0 A10 10 0 1 1 20 0 Z", 5.0, 7.0), "M 5 7 A 10 10 0 1 1 25 7 Z");
    // Relative commands do not move
    assert_eq!(translate_path("m1 1 l2 2", 5.0, 5.0), "m 1 1 l 2 2");
    assert_eq!(scale_path("M2 2 A10 10 0 0 1 20 0", 2.0), "M 4 4 A 20 20 0 0 1 40 0");
}

/// A VML drawing in its own paragraph.
fn pict(inner: &str) -> String {
    run(&format!("<w:pict>{inner}</w:pict>"))
}

/// A document whose body shows the blue picture as `rId40`.
fn with_blue(body: String) -> Pack<'static> {
    let parts = vec![("word/media/blue.png", blue())];
    Pack { body, parts, rels: vec![("rId40", "image", "media/blue.png", false)], ..Pack::default() }
}

const PAGE_PLACE: &str = "mso-position-horizontal-relative:page;mso-position-vertical-relative:page";

// v1.0: [F-WORD-36]
#[test]
fn word_draws_an_inline_vml_picture_and_an_object_preview() {
    // A 100 × 50 pt picture, then an embedded object shown by its preview
    let picture = pict("<v:shape style=\"width:100pt;height:50pt\"><v:imagedata r:id=\"rId40\"/></v:shape>");
    let object = run("<w:object><v:shape style=\"width:60pt;height:60pt\"><v:imagedata r:id=\"rId40\"/></v:shape>\
        <o:OLEObject Type=\"Embed\" ProgID=\"Equation.3\"/></w:object>");
    let (h, b) = page(&with_blue(picture + &object));
    assert!(near(pixel(&b, 122.0, 97.0), [0, 0, 255], 40));
    // The object's picture sits in the next paragraph
    assert!((132..222).any(|y| near(pixel(&b, 102.0, f64::from(y)), [0, 0, 255], 40)));
    assert!(!warned(h.as_ref(), "object-not-drawn"));
}

// v1.0: [F-WORD-36]
#[test]
fn word_places_an_absolute_vml_text_box() {
    // A yellow box at (300, 400) on the page
    let shape = format!(
        "<v:shape type=\"#_x0000_t202\" style=\"position:absolute;margin-left:300pt;margin-top:400pt;width:150pt;\
         height:60pt;{PAGE_PLACE}\" fillcolor=\"#ffff00\" stroked=\"f\"><v:textbox><w:txbxContent>{}</w:txbxContent>\
         </v:textbox></v:shape>",
        text("In the box")
    );
    let (h, b) = of(pict(&shape));
    // Its words are inside the default inset
    let at = run_of(h.as_ref(), "In the box");
    close(at.x, 307.2, 0.5);
    assert!(at.y >= 400.0);
    assert!(near(pixel(&b, 440.0, 450.0), [255, 255, 0], 40));
}

// v1.0: [F-WORD-36]
#[test]
fn word_maps_a_vml_group_space_onto_its_box() {
    // A 2000 × 1000 space on a 200 × 100 pt box
    let shapes = format!(
        "<v:group style=\"position:absolute;margin-left:100pt;margin-top:300pt;width:200pt;height:100pt;{PAGE_PLACE}\" \
         coordsize=\"2000,1000\"><v:rect style=\"left:1000;top:500;width:1000;height:500\" fillcolor=\"red\" \
         stroked=\"f\"/><v:oval style=\"left:0;top:0;width:1000;height:500\" fillcolor=\"#00ff00\" stroked=\"f\"/>\
         </v:group>"
    );
    let (_, b) = of(pict(&shapes));
    // Each shape lands in its own quarter
    assert!(near(pixel(&b, 250.0, 375.0), [255, 0, 0], 40));
    assert!(near(pixel(&b, 150.0, 325.0), [0, 255, 0], 40));
    assert_eq!(pixel(&b, 250.0, 325.0), WHITE);
}

// v1.0: [F-WORD-36]
#[test]
fn word_draws_a_horizontal_rule_and_a_line_between_points() {
    // A grey rule in the text, a red line placed on the page
    let rule = pict(
        "<v:rect style=\"width:0;height:3pt\" o:hr=\"t\" o:hrstd=\"t\" o:hralign=\"center\" \
        fillcolor=\"#a0a0a0\" stroked=\"f\"/>",
    );
    let line = pict(&format!(
        "<v:line style=\"position:absolute;{PAGE_PLACE}\" from=\"100pt,500pt\" to=\"300pt,500pt\" strokecolor=\"red\" \
         strokeweight=\"3pt\"/>"
    ));
    let (_, b) = of(rule + &line);
    // The rule spans the text width; its row is near the top
    let grey = [0xa0, 0xa0, 0xa0];
    let row = (72..100).find(|&y| near(pixel(&b, 80.0, f64::from(y)), grey, 20)).unwrap();
    assert!(near(pixel(&b, 530.0, f64::from(row)), grey, 20));
    assert!(near(pixel(&b, 200.0, 500.0), [255, 0, 0], 80));
}

/// A document whose default header holds `header`, with the blue picture at the header's `rId41`.
fn with_header(body: String, header: &str) -> Pack<'static> {
    // The header part with its own relationship to the picture
    Pack {
        body,
        sect: "<w:headerReference w:type=\"default\" r:id=\"rId42\"/>",
        // The section refers to it
        parts: vec![
            ("word/header1.xml", format!("{X}<w:hdr {NS}>{header}</w:hdr>").into_bytes()),
            ("word/_rels/header1.xml.rels", rels(&[("rId41", "image", "media/blue.png", false)]).into_bytes()),
            ("word/media/blue.png", blue()),
        ],
        rels: vec![("rId42", "header", "header1.xml", false)],
        ..Pack::default()
    }
}

// v1.0: [F-WORD-36]
#[test]
fn word_draws_a_washed_out_picture_watermark_on_every_page() {
    // A centred picture behind the text, with washout
    let mark = run("<w:pict><v:shape id=\"PowerPlusWaterMarkObject1\" style=\"position:absolute;margin-left:0;\
        margin-top:0;width:200pt;height:200pt;z-index:-251657216;mso-position-horizontal:center;\
        mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin\">\
        <v:imagedata r:id=\"rId41\" gain=\"19661f\" blacklevel=\"22938f\"/></v:shape></w:pict>");
    let h = open(with_header(text("page one") + PAGE_BREAK + &text("page two"), &mark).bytes());
    assert_eq!(h.page_count(), 2);
    for at in [0, 1] {
        // A faint blue at the centre of the text area
        let [r, _, blue] = pixel(&render(h.as_ref(), at, 1.0), 306.0, 396.0);
        assert!(blue > 200 && r > 120 && r < 250, "{r} {blue}");
    }
}

// v1.0: [F-WORD-39]
#[test]
fn word_draws_floating_objects_anchored_in_a_header() {
    let s = Shape { at: [400.0, 20.0, 50.0, 20.0], fill: "FF0000", ..Shape::default() };
    let (_, b) = page(&with_header(text("body"), &boxed(s)));
    assert!(near(pixel(&b, 425.0, 30.0), [255, 0, 0], 40));
}

/// A document with Word's text watermark in its header, diagonal or flat.
fn watermarked(diagonal: bool) -> (Box<dyn WordHandle>, Bitmap) {
    // Silver half-transparent WordArt, as Word writes it
    let turn = if diagonal { "rotation:315;" } else { "" };
    // The header puts it on every page
    let mark = run(&format!(
        "<w:pict><v:shapetype id=\"_x0000_t136\" o:spt=\"136\"/><v:shape id=\"PowerPlusWaterMarkObject2\" \
         type=\"#_x0000_t136\" style=\"position:absolute;width:440pt;height:110pt;{turn}mso-position-horizontal:center;\
         mso-position-vertical:center\" fillcolor=\"silver\" stroked=\"f\"><v:fill opacity=\".5\"/><v:textpath \
         style=\"font-family:&quot;Calibri&quot;;font-size:1pt\" string=\"CONFIDENTIAL\"/></v:shape></w:pict>"
    ));
    page(&with_header(text("x"), &mark))
}

// v1.0: [F-WORD-31]
#[test]
fn word_draws_the_text_watermark_behind_the_page() {
    let (h, b) = watermarked(true);
    assert!(!warned(h.as_ref(), "object-not-drawn"));
    let grey = |x: f64, y: f64, r: f64| {
        let area = RectPt { x: x - r, y: y - r, w: 2.0 * r, h: 2.0 * r };
        count(&b, 1.0, area, |c| c[0] < 245 && c[0].abs_diff(c[1]) < 12 && c[1].abs_diff(c[2]) < 12)
    };
    // Diagonal: ink at the centre and along the rising diagonal, none in the corner
    assert!(grey(306.0, 396.0, 40.0) > 200);
    assert!(grey(426.0, 276.0, 30.0) > 50);
    assert_eq!(grey(100.0, 120.0, 20.0), 0);
    // Flat: ink across the centre line, none far above it
    let flat = watermarked(false).1;
    let inked = |y: f64| (120..490).step_by(2).filter(|&x| pixel(&flat, f64::from(x), y)[0] < 245).count();
    assert!(inked(396.0) > 20);
    assert_eq!(inked(300.0), 0);
}

/// A VML shape placed at (100, 200) on the page, 100 × 100 pt.
const PLACE: &str = "position:absolute;margin-left:100pt;margin-top:200pt;width:100pt;height:100pt;\
    mso-position-horizontal-relative:page;mso-position-vertical-relative:page";

// v1.0: [F-WORD-45]
#[test]
fn word_draws_a_vml_path_through_formulas_and_flipped() {
    // The same triangle from a shape type whose first point is a formula
    let own = format!(
        "<v:shape style=\"{PLACE}\" coordsize=\"21600,21600\" path=\"m21600,0l21600,21600,0,21600xe\" \
         fillcolor=\"red\" stroked=\"f\"/>"
    );
    let typed = format!(
        "<v:shapetype id=\"_x0000_t5\" coordsize=\"21600,21600\" adj=\"21600\" path=\"m@0,0l21600,21600,0,21600xe\">\
         <v:formulas><v:f eqn=\"val #0\"/></v:formulas></v:shapetype><v:shape type=\"#_x0000_t5\" style=\"{PLACE}\" \
         fillcolor=\"red\" stroked=\"f\"/>"
    );
    let flipped = own.replace(PLACE, &format!("{PLACE};flip:x"));
    // Mirrored left to right, the filled corner changes side
    for (vml, right) in [(own, true), (typed, true), (flipped, false)] {
        let (_, b) = of(pict(&vml));
        // Red near the filled corner, white across the diagonal
        let (inside, outside) = if right { (190.0, 110.0) } else { (110.0, 190.0) };
        assert!(near(pixel(&b, inside, 280.0), [255, 0, 0], 40), "{vml}");
        assert_eq!(pixel(&b, outside, 215.0), WHITE, "{vml}");
    }
}

// v1.0: [F-WORD-45]
#[test]
fn word_mirrors_a_flipped_picture() {
    // Red on the left half, blue on the right, then flipped
    let image = png(4, 4, |x, _| if x < 2 { [255, 0, 0] } else { [0, 0, 255] });
    let picture = run(&format!(
        "<w:drawing><wp:inline><wp:extent cx=\"{w}\" cy=\"{h}\"/><a:graphic><a:graphicData><pic:pic><pic:blipFill>\
         <a:blip r:embed=\"rId7\"/></pic:blipFill><pic:spPr><a:xfrm flipH=\"1\"/></pic:spPr></pic:pic></a:graphicData>\
         </a:graphic></wp:inline></w:drawing>",
        w = emu(100.0),
        h = emu(50.0)
    ));
    let rels = vec![("rId7", "image", "media/p.png", false)];
    let (_, b) = page(&Pack { body: picture, parts: vec![("word/media/p.png", image)], rels, ..Pack::default() });
    // Blue is now on the left
    assert!(near(pixel(&b, 87.0, 97.0), [0, 0, 255], 40));
    assert!(near(pixel(&b, 157.0, 97.0), [255, 0, 0], 40));
}

/// A text box shape with raw story content.
fn story_box(at: [f64; 4], story: &str, body: &str) -> String {
    let shape = wsp(Shape { at, ..Shape::default() }, 0.0, 0.0);
    let shape = shape.replace("<wps:bodyPr />", &format!("{story}<wps:bodyPr>{body}</wps:bodyPr>"));
    run(&anchored(at, &shape, "Shape"))
}

// v1.0: [F-WORD-46]
#[test]
fn word_continues_a_story_into_the_linked_box() {
    // A short first box and a second one lower on the page
    let story: String = ["alpha", "beta", "gamma", "delta", "epsilon"].into_iter().map(text).collect();
    let owned = format!("<wps:txbx id=\"1\"><w:txbxContent>{story}</w:txbxContent></wps:txbx>");
    let first = story_box([100.0, 100.0, 200.0, 40.0], &owned, "");
    let second = story_box([100.0, 400.0, 200.0, 200.0], "<wps:linkedTxbx id=\"1\" seq=\"1\"/>", "");
    let (h, _) = of(first + &second);
    // What fits stays in the first box; the rest starts at the top of the second
    assert!(run_of(h.as_ref(), "alpha").y < 140.0);
    assert!(run_of(h.as_ref(), "epsilon").y >= 400.0);
    assert_eq!(texts(h.as_ref(), 0).iter().filter(|t| *t == "alpha").count(), 1);
}

// v1.0: [F-WORD-46]
#[test]
fn word_clips_box_text_unless_the_box_grows_to_fit() {
    // Five large lines in a 30 pt tall box
    let lines: String =
        ["one", "two", "three", "four", "five"].iter().map(|t| para(t, "", "<w:sz w:val=\"28\"/>")).collect();
    let story = format!("<wps:txbx><w:txbxContent>{lines}</w:txbxContent></wps:txbx>");
    let below = |body: &str| {
        // Ink below the box, with and without growing
        let (_, b) = of(story_box([100.0, 100.0, 200.0, 30.0], &story, body));
        count(&b, 1.0, RectPt { x: 100.0, y: 140.0, w: 100.0, h: 80.0 }, |c| c[0] < 128)
    };
    assert_eq!(below(""), 0);
    assert!(below("<a:spAutoFit/>") > 20);
}

/// Records of an EMF or WMF as little-endian words.
fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn shorts(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// An EMF of 1000 × 1000 px over 100 × 100 mm: a red rectangle top-left and a blue/green bitmap bottom-right.
fn sample_emf() -> Vec<u8> {
    // Each record is type, size and padded payload
    let record = |kind: u32, payload: &[u8]| {
        let padded = payload.len().next_multiple_of(4);
        let mut out = words(&[kind, 8 + padded as u32]);
        out.extend(payload);
        out.resize(8 + padded, 0);
        out
    };
    // Header: bounds, frame in 0.01 mm, signature, device size in pixels and millimetres
    let header = [
        words(&[1, 88, 0, 0, 1000, 1000, 0, 0, 10_000, 10_000, 0x464d_4520, 0x1_0000, 0, 0]),
        shorts(&[4, 0]),
        words(&[0, 0, 0, 1000, 1000, 100, 100]),
    ]
    .concat();
    // A 2 × 1 24-bit bitmap: blue, green
    let info = [words(&[40, 2, 1]), shorts(&[1, 24]), words(&[0; 6])].concat();
    let bits = vec![255u8, 0, 0, 0, 255, 0, 0, 0];
    let at = 80;
    // Records: brush, select, rectangle, bitmap, end
    let stretch = [
        words(&[0, 0, 0, 0, 500, 500, 0, 0, 2, 1, at, info.len() as u32, at + info.len() as u32, 8, 0, 0xcc_0020]),
        words(&[500, 500]),
        info.clone(),
        bits,
    ]
    .concat();
    [
        header,
        record(39, &words(&[1, 0, 0xff, 0])),
        record(37, &words(&[1])),
        record(43, &words(&[0, 0, 500, 500])),
        record(81, &stretch),
        record(14, &words(&[0, 0, 20])),
    ]
    .concat()
}

/// A placeable WMF of 72 × 72 pt with a green rectangle top-left.
fn sample_wmf() -> Vec<u8> {
    // Record sizes are counted in 16-bit words
    let record =
        |function: u16, params: Vec<u8>| [words(&[3 + params.len() as u32 / 2]), shorts(&[function]), params].concat();
    // Brush, selection, rectangle and end records
    [
        words(&[0x9ac6_cdd7]),
        shorts(&[0, 0, 0, 1000, 1000, 1000]),
        words(&[0]),
        shorts(&[0, 1, 9, 0x300]),
        words(&[0]),
        // Placeable header, then the standard header and records
        shorts(&[1]),
        words(&[0]),
        shorts(&[0]),
        record(0x02fc, [shorts(&[0]), words(&[0xff00]), shorts(&[0])].concat()),
        record(0x012d, shorts(&[0])),
        record(0x041b, shorts(&[500, 500, 0, 0])),
        record(0, Vec::new()),
    ]
    .concat()
}

/// A document showing one picture part at 200 × 200 pt.
fn shows(name: &'static str, bytes: Vec<u8>) -> (Box<dyn WordHandle>, Bitmap) {
    // One inline picture pointing at the part
    let side = emu(200.0);
    let body = run(&format!(
        "<w:drawing><wp:inline><wp:extent cx=\"{side}\" cy=\"{side}\"/><a:graphic><a:graphicData><a:blip \
         r:embed=\"rId5\"/></a:graphicData></a:graphic></wp:inline></w:drawing>"
    ));
    let target = if name.ends_with("emf") { "media/a.emf" } else { "media/a.wmf" };
    // The relationship target carries the extension
    page(&Pack { body, parts: vec![(name, bytes)], rels: vec![("rId5", "image", target, false)], ..Pack::default() })
}

// v1.0: [F-WORD-32]
#[test]
fn word_draws_an_emf_picture() {
    let (h, b) = shows("word/media/a.emf", sample_emf());
    // Red top-left quarter, the blue and green bitmap bottom-right
    assert!(near(pixel(&b, 122.0, 122.0), [255, 0, 0], 60));
    assert!(near(pixel(&b, 192.0, 222.0), [0, 0, 255], 80));
    assert!(near(pixel(&b, 247.0, 222.0), [0, 255, 0], 80));
    assert!(!warned(h.as_ref(), "image-skipped"));
}

// v1.0: [F-WORD-32]
#[test]
fn word_draws_a_placeable_wmf_picture() {
    let (_, b) = shows("word/media/a.wmf", sample_wmf());
    assert!(near(pixel(&b, 122.0, 122.0), [0, 255, 0], 80));
    assert_eq!(pixel(&b, 222.0, 222.0), WHITE);
}

/// A corpus photo.
fn photo(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/corpus/images").join(name);
    std::fs::read(path).unwrap()
}

/// One page per photo, each across the text width; `shared` shows the first on every page.
fn photos(names: &[&str], shared: bool, size: (u32, u32)) -> Vec<u8> {
    // The height follows the picture's aspect ratio
    let (w, h) = (emu(468.0), emu(468.0 * f64::from(size.1) / f64::from(size.0)));
    let ids: Vec<String> = (0..names.len()).map(|i| format!("rId{}", 10 + i)).collect();
    let body: String = (0..names.len())
        .map(|i| {
            let id = &ids[if shared { 0 } else { i }];
            let before = if i > 0 { "<w:pPr><w:pageBreakBefore/></w:pPr>" } else { "" };
            // Every page after the first starts with a break
            format!(
                "<w:p>{before}<w:r><w:drawing><wp:inline><wp:extent cx=\"{w}\" cy=\"{h}\"/><a:graphic><a:graphicData>\
                 <a:blip r:embed=\"{id}\"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
            )
        })
        .collect();
    let part_names: Vec<String> = (0..names.len()).map(|i| format!("word/media/p{i}.jpg")).collect();
    let targets: Vec<String> = (0..names.len()).map(|i| format!("media/p{i}.jpg")).collect();
    let parts = part_names.iter().zip(names).map(|(part, name)| (part.as_str(), photo(name))).collect();
    let rels = ids.iter().zip(&targets).map(|(id, t)| (id.as_str(), "image", t.as_str(), false)).collect();
    // One media part and relationship per photo
    Pack { body, parts, rels, ..Pack::default() }.bytes()
}

/// Opens over a picture cache the test keeps hold of.
fn open_over(bytes: Vec<u8>, images: ImageCache) -> Box<dyn WordHandle> {
    let limits = desktop();
    let model = read_docx(OpcPackage::open(bytes, limits).unwrap(), &limits).unwrap();
    open_model(model, WordDeps { fonts: fonts(), images, max_pages: limits.max_pages, encrypted: false })
}

fn cache(bytes: u64) -> Arc<Mutex<PictureCache>> {
    Arc::new(Mutex::new(PictureCache::new(bytes)))
}

fn held(cache: &Mutex<PictureCache>) -> u64 {
    cache.lock().unwrap().bytes()
}

const SMALL: [&str; 3] = ["image-13fb82da.jpg", "image-3ed82fc8.jpg", "image-2937f5be.jpg"];
const LARGE: [&str; 1] = ["image-1764b895.jpg"];
const MIB: u64 = 1024 * 1024;

#[test]
fn word_draws_the_same_bytes_under_a_small_picture_budget() {
    // Scales that reduce the pictures and scales that enlarge them
    let bytes = photos(&SMALL, false, (400, 300));
    let (small, large) = (cache(MIB), cache(1024 * MIB));
    let tight = open_over(bytes.clone(), ImageCache::new(small.clone(), true));
    let roomy = open_over(bytes, ImageCache::new(large.clone(), true));
    for scale in [1.0, 0.2, 2.0, 0.5, 1.0] {
        for at in 0..3 {
            let (a, b) = (render(tight.as_ref(), at, scale), render(roomy.as_ref(), at, scale));
            assert!(a.rgba == b.rgba, "page {at} at {scale}");
            // The budget holds after every render
            assert!(held(&small) <= MIB);
        }
    }
    assert!(held(&large) > held(&small));
}

#[test]
fn word_draws_the_same_pixels_after_the_picture_cache_is_emptied() {
    // The page is drawn again from a fresh decode
    let pictures = cache(DEFAULT_PICTURE_BYTES);
    let h = open_over(photos(&SMALL[..2], false, (400, 300)), ImageCache::new(pictures.clone(), true));
    let before = render(h.as_ref(), 0, 1.0);
    render(h.as_ref(), 1, 0.3);
    assert!(held(&pictures) > 0);
    // What the engine's release does
    pictures.lock().unwrap().clear();
    assert_eq!(held(&pictures), 0);
    assert!(render(h.as_ref(), 0, 1.0).rgba == before.rgba);
    assert!(held(&pictures) > 0);
}

// v1.0: [F-PERF-05]
#[test]
fn word_decodes_a_picture_shown_on_many_pages_once() {
    // Counts the decoder calls
    let bytes = photos(&["image-13fb82da.jpg"; 3], true, (400, 300));
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let decode = Box::new(move |b: &[u8], scale| {
        counted.fetch_add(1, Ordering::SeqCst);
        decode_image(b, 40_000_000, scale)
    });
    let shared = open_over(bytes.clone(), ImageCache::with_decoder(cache(DEFAULT_PICTURE_BYTES), true, decode));
    let pages: Vec<_> = (0..3).map(|at| render(shared.as_ref(), at, 1.0).rgba).collect();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    // A fresh handle draws the same pixels
    let fresh = open(bytes);
    for (at, drawn) in (0..3).zip(&pages) {
        assert!(render(fresh.as_ref(), at, 1.0).rgba == *drawn, "page {at}");
    }
}

/// Largest and mean channel difference over the pixels either bitmap inked.
fn difference(a: &Bitmap, b: &Bitmap) -> (u8, f64, usize) {
    // White in both is background, not part of the picture
    let (mut most, mut sum, mut found) = (0u8, 0u64, 0usize);
    for (p, q) in a.rgba.as_chunks::<4>().0.iter().zip(b.rgba.as_chunks::<4>().0) {
        if p[..3] == WHITE && q[..3] == WHITE {
            continue;
        }
        // The mean is over three channels of the inked pixels
        found += 1;
        for (x, y) in p[..3].iter().zip(&q[..3]) {
            most = most.max(x.abs_diff(*y));
            sum += u64::from(x.abs_diff(*y));
        }
    }
    (most, sum as f64 / (3 * found.max(1)) as f64, found)
}

#[test]
fn word_reduced_decoding_stays_within_tolerance() {
    let bytes = photos(&LARGE, false, (1200, 900));
    // Source pixels per device pixel, and the reduction chosen for it
    let cases =
        [(8.5, 8), (10.5, 2), (12.5, 4), (16.5, 8), (2.5, 1), (3.3, 1), (5.5, 1), (7.5, 1), (9.5, 1), (17.5, 1)];
    for (factor, reduction) in cases {
        let scale = 1200.0 / (468.0 * factor);
        let (on, off) = (cache(DEFAULT_PICTURE_BYTES), cache(DEFAULT_PICTURE_BYTES));
        // Both stay open: closing a document gives its pictures back
        let reducing = open_over(bytes.clone(), ImageCache::new(on.clone(), true));
        let plain = open_over(bytes.clone(), ImageCache::new(off.clone(), false));
        let (a, b) = (render(reducing.as_ref(), 0, scale), render(plain.as_ref(), 0, scale));
        assert_eq!((a.width, a.height), (b.width, b.height));
        let (most, mean, found) = difference(&a, &b);
        assert!(found > 1000, "scale {scale}: the photo was found");
        assert!(most <= 8 && mean <= 1.0, "1/{reduction} at {scale}: {most} {mean}");
        // A reduced copy keeps less; without reduction nothing differs
        if reduction > 1 {
            assert!(held(&on) < held(&off), "scale {scale}");
        } else {
            assert!(a.rgba == b.rgba, "scale {scale}");
        }
    }
}

#[test]
fn word_reuses_the_full_decode_for_a_later_thumbnail() {
    // Page first, thumbnail after
    let bytes = photos(&LARGE, false, (1200, 900));
    let thumb = 1200.0 / (468.0 * 16.5);
    let (on, off) = (cache(DEFAULT_PICTURE_BYTES), cache(DEFAULT_PICTURE_BYTES));
    let doc = open_over(bytes.clone(), ImageCache::new(on.clone(), true));
    render(doc.as_ref(), 0, 1.0);
    let kept = held(&on);
    let small = render(doc.as_ref(), 0, thumb);
    // Only the small copy of the full picture is added: no second decode
    assert!(held(&on) - kept < 60_000);
    let want = render(open_over(bytes.clone(), ImageCache::new(off, false)).as_ref(), 0, thumb);
    assert!(small.rgba == want.rgba);
    // Thumbnail first: only the reduced copy is kept, then the page decodes the full one
    let fresh = cache(DEFAULT_PICTURE_BYTES);
    let doc = open_over(bytes, ImageCache::new(fresh.clone(), true));
    render(doc.as_ref(), 0, thumb);
    assert!(held(&fresh) < 200_000);
    render(doc.as_ref(), 0, 1.0);
    assert!(held(&fresh) > 4_000_000);
}

#[test]
fn word_page_sized_draws_do_not_depend_on_what_was_drawn_before() {
    // A page, an overview, then the page again
    let doc = open_over(photos(&LARGE, false, (1200, 900)), ImageCache::new(cache(DEFAULT_PICTURE_BYTES), true));
    let first = render(doc.as_ref(), 0, 1.0);
    render(doc.as_ref(), 0, 0.0417);
    assert!(render(doc.as_ref(), 0, 1.0).rgba == first.rgba);
}

/// Reads OMML through the real reader and draws the equation alone in a page.
fn equation(inner: &str) -> (Box<dyn WordHandle>, Bitmap) {
    let math = "xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"";
    of(format!("<w:p><m:oMathPara {math}><m:oMath>{inner}</m:oMath></m:oMathPara></w:p>"))
}

/// A math run.
fn mr(t: &str) -> String {
    format!("<m:r><m:t>{t}</m:t></m:r>")
}

// v1.0: [F-WORD-26]
#[test]
fn word_draws_inline_and_display_equations() {
    // One equation on its own line, one between two words
    let math = "xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"";
    let display = format!(
        "<w:p><m:oMathPara {math}><m:oMath>{}<m:sSup><m:e>{}</m:e><m:sup>{}</m:sup></m:sSup></m:oMath></m:oMathPara></w:p>",
        mr("E=m"),
        mr("c"),
        mr("2")
    );
    let inline = format!(
        "<w:p><w:r><w:t xml:space=\"preserve\">Area </w:t></w:r><m:oMath {math}>{}</m:oMath><w:r><w:t \
         xml:space=\"preserve\"> here</w:t></w:r></w:p>",
        mr("πr")
    );
    let (h, b) = of(display + &inline);
    // The display equation is in the text layer and centred in the 468 pt text width
    let shown = run_of(h.as_ref(), "E=mc2");
    close(shown.x + shown.w / 2.0, 306.0, 5.0);
    // The inline one sits between the words, on their line
    let runs = h.text_runs(0);
    let line = runs.iter().find(|r| r.text.starts_with("Area") && r.text.ends_with("here")).unwrap().rect;
    let pi = run_of(h.as_ref(), "πr");
    assert!(pi.x > line.x + 15.0 && pi.x + pi.w < line.x + line.w - 15.0);
    assert!((pi.y + pi.h - (line.y + line.h)).abs() < 12.0);
    assert!(count(&b, 1.0, shown, |c| c[0] < 128) > 20);
    assert!(!warned(h.as_ref(), "object-not-drawn"));
}

#[test]
fn word_reads_deeply_nested_equations_without_recursing_forever() {
    let deep = format!("{}{}{}", "<m:rad><m:e>".repeat(100), mr("z"), "</m:e></m:rad>".repeat(100));
    let (_, b) = equation(&deep);
    assert!(b.width > 0);
}

#[test]
fn word_keeps_ellipse_text_inside_the_inscribed_rectangle() {
    let words = text("Round");
    let s = Shape { at: [100.0, 100.0, 200.0, 100.0], text: &words, ..Shape::default() };
    let oval = boxed(s).replace("prst=\"rect\"", "prst=\"ellipse\"");
    // The default inset plus 14.64 % of the width and height
    let at = run_of(of(oval).0.as_ref(), "Round");
    close(at.x, 100.0 + 7.2 + 29.28, 0.5);
    assert!(at.y >= 100.0 + 3.6 + 14.6 - 0.5, "{}", at.y);
}

#[test]
fn word_shows_a_vml_fill_opacity() {
    let shape = format!("<v:rect style=\"{PLACE}\" fillcolor=\"red\" stroked=\"f\"><v:fill opacity=\".5\"/></v:rect>");
    // Half-transparent red on white is pink
    let (_, b) = of(pict(&shape));
    assert!(near(pixel(&b, 150.0, 250.0), [255, 127, 127], 12), "{:?}", pixel(&b, 150.0, 250.0));
}

#[test]
fn word_follows_a_vml_formula_that_refers_to_another() {
    // Formula @0 is the adjust value; formula @1 reads @0
    let typed = format!(
        "<v:shapetype id=\"_x0000_t5\" coordsize=\"21600,21600\" adj=\"21600\" path=\"m@1,0l21600,21600,0,21600xe\">\
         <v:formulas><v:f eqn=\"val #0\"/><v:f eqn=\"val @0\"/></v:formulas></v:shapetype><v:shape \
         type=\"#_x0000_t5\" style=\"{PLACE}\" fillcolor=\"red\" stroked=\"f\"/>"
    );
    // The first point is at the top right only if the second formula reads the first
    let (_, b) = of(pict(&typed));
    assert!(near(pixel(&b, 190.0, 230.0), [255, 0, 0], 40));
}
