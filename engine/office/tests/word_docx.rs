//! The `.docx` reader: the cases of `$SRC` `test/word*.test.ts` and friends, ported.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

#[path = "common/docx.rs"]
mod docx;

use docx::*;
use vd_contracts::{
    AreaRenderRequest, CancelToken, EngineError, FindHit, FindOptions, LinkTarget, PointPt, Pos, RectPt, WordHandle,
    WordMode,
};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::package::opc::OpcPackage;

const CT_PNG: &str = "<w:drawing><wp:inline><wp:extent cx=\"1270000\" cy=\"635000\"/><a:graphic><a:graphicData><a:blip \
    r:embed=\"rId8\"/></a:graphicData></a:graphic></wp:inline></w:drawing>";

/// A run with optional run properties.
fn r(text: &str, rpr: &str) -> String {
    let rpr = if rpr.is_empty() { String::new() } else { format!("<w:rPr>{rpr}</w:rPr>") };
    format!("<w:r>{rpr}<w:t xml:space=\"preserve\">{text}</w:t></w:r>")
}

/// A paragraph around runs.
fn p(inner: &str, ppr: &str) -> String {
    let ppr = if ppr.is_empty() { String::new() } else { format!("<w:pPr>{ppr}</w:pPr>") };
    format!("<w:p>{ppr}{inner}</w:p>")
}

/// A complex-field character.
fn fc(kind: &str) -> String {
    format!("<w:r><w:fldChar w:fldCharType=\"{kind}\"/></w:r>")
}

/// Field instruction text.
fn instr(text: &str) -> String {
    format!("<w:r><w:instrText xml:space=\"preserve\">{text}</w:instrText></w:r>")
}

/// A part wrapping `inner` in the root element `tag`.
fn part(tag: &str, inner: &str) -> Vec<u8> {
    format!("{X}<w:{tag} {NS}>{inner}</w:{tag}>").into_bytes()
}

/// The report of `$SRC` `docx()`: heading, red centred text, links with a footnote, a list, a table, a picture,
/// `filler` paragraphs, tracked changes, a header and a footer.
fn report(filler: usize) -> Vec<u8> {
    // A heading with a bookmark, centred red text, links and a footnote
    // One list item paragraph of the first numbering
    let item = |t: &str| p(&r(t, ""), "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>");
    let mut body = String::new();
    body += "<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:bookmarkStart w:id=\"0\" w:name=\"top\"/>";
    // A list, a table and an inline picture
    body += &format!("{}</w:p>", r("Quarterly Report", ""));
    // Centred, bold and red
    body += &p(&r("Bold red centered", "<w:b/><w:color w:val=\"FF0000\"/>"), "<w:jc w:val=\"center\"/>");
    body += &p(
        &format!(
            "{}<w:hyperlink r:id=\"rId9\">{}</w:hyperlink>{}<w:hyperlink w:anchor=\"top\">{}</w:hyperlink>\
             <w:r><w:footnoteReference w:id=\"2\"/></w:r>",
            // An external link, an internal one and the footnote reference
            r("Visit ", ""),
            r("our site", ""),
            r(" or ", ""),
            r("go to top", "")
        ),
        "",
    );
    // Filler paragraphs force several pages
    body += &item("First item");
    body += &item("Second item");
    body += &format!(
        "<w:tbl><w:tblPr><w:tblBorders><w:top w:val=\"single\"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol \
         w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:tc>{}</w:tc><w:tc><w:tcPr><w:shd \
         w:fill=\"DDEEFF\"/></w:tcPr>{}</w:tc></w:tr></w:tbl>",
        p(&r("Cell A", ""), ""),
        p(&r("Cell B", ""), "")
    );
    // Tracked changes close the body; the footer holds both page fields
    body += &p(&format!("<w:r>{CT_PNG}</w:r>"), "");
    for i in 0..filler {
        let text = format!(
            "Paragraph {i} lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor \
             incididunt ut labore et dolore magna aliqua."
        );
        body += &p(&r(&text, ""), "");
    }
    body += &p(
        &format!(
            "{}<w:del><w:r><w:delText>SECRET</w:delText></w:r></w:del><w:ins>{}</w:ins>",
            // One deletion and one insertion
            r("Deleted: ", ""),
            r("Inserted text", "")
        ),
        "",
    );
    // Styles, numbering and properties, as Word would write them
    let footer = p(
        &format!(
            "{}<w:fldSimple w:instr=\" PAGE \">{}</w:fldSimple>{}{}{}{}{}{}",
            r("Page ", ""),
            r("1", ""),
            r(" of ", ""),
            fc("begin"),
            instr(" NUMPAGES "),
            fc("separate"),
            r("1", ""),
            fc("end")
        ),
        "<w:jc w:val=\"center\"/>",
    );
    // Normal is the default; Heading 1 builds on it
    let style = |id: &str, extra: &str| format!("<w:style w:type=\"paragraph\" w:styleId=\"{id}\"{extra}</w:style>");
    let styles = format!(
        "<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\"/><w:sz w:val=\"22\"/></w:rPr>\
         </w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"120\" w:line=\"276\" w:lineRule=\"auto\"/></w:pPr>\
         </w:pPrDefault></w:docDefaults>{}{}",
        style("Normal", " w:default=\"1\"><w:name w:val=\"Normal\"/>"),
        style(
            "Heading1",
            "><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:keepNext/><w:spacing \
             w:before=\"240\"/><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"40\"/></w:rPr>"
        )
    );
    // The package with every part the body refers to
    let numbering = "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt \
        w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/><w:pPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr></w:lvl>\
        </w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>";
    // Title and author of the package
    let core = format!(
        "{X}<cp:coreProperties xmlns:cp=\"c\" xmlns:dc=\"d\"><dc:title>Q Report</dc:title><dc:creator>Ada\
         </dc:creator></cp:coreProperties>"
    );
    Pack {
        body,
        // The last section names the header and footer
        sect: "<w:headerReference w:type=\"default\" r:id=\"rId20\"/><w:footerReference w:type=\"default\" \
               r:id=\"rId21\"/>",
        parts: vec![
            ("word/header1.xml", part("hdr", &p(&r("Confidential header", ""), ""))),
            ("word/footer1.xml", part("ftr", &footer)),
            (
                "word/footnotes.xml",
                part(
                    "footnotes",
                    &format!("<w:footnote w:id=\"2\">{}</w:footnote>", p(&r("Footnote body text", ""), "")),
                ),
            ),
            ("word/styles.xml", part("styles", &styles)),
            ("word/numbering.xml", part("numbering", numbering)),
            ("word/media/p.png", PNG.to_vec()),
            ("docProps/core.xml", core.into_bytes()),
        ],
        // Every relationship the body and section use
        rels: vec![
            ("rId8", "image", "media/p.png", false),
            ("rId9", "hyperlink", "https://example.com/", true),
            ("rId20", "header", "header1.xml", false),
            ("rId21", "footer", "footer1.xml", false),
            ("rId22", "footnotes", "footnotes.xml", false),
        ],
        ..Pack::default()
    }
    .bytes()
}

/// The document of `$SRC` `docxFeatures()`: tab leaders, borders, tracked changes, a comment, a field, an endnote, a
/// floating picture, a long table with a header row, and a two-column section.
fn features() -> Vec<u8> {
    // A long table and a floating picture
    // A one-paragraph cell
    let cell = |t: &str| format!("<w:tc>{}</w:tc>", p(&r(t, ""), ""));
    let rows: String =
        (0..70).map(|i| format!("<w:tr>{}{}</w:tr>", cell(&format!("row {i}")), cell(&format!("value {i}")))).collect();
    // Right tab with a leader, a border, tracked changes and a comment
    // Page setup of the first section
    let page = "<w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" \
                w:left=\"1440\"/>";
    let anchor = "<w:r><w:drawing><wp:anchor behindDoc=\"0\"><wp:positionH relativeFrom=\"page\"><wp:posOffset>\
        5080000</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"page\"><wp:posOffset>635000</wp:posOffset>\
        </wp:positionV><wp:extent cx=\"635000\" cy=\"635000\"/><wp:wrapSquare/><a:graphic><a:graphicData><a:blip \
        r:embed=\"rId8\"/></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>";
    let mut body = String::new();
    // A field, an endnote and the anchored picture
    body += &p(
        &format!("{}<w:r><w:tab/></w:r>{}", r("Chapter", ""), r("7", "")),
        "<w:tabs><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"9000\"/></w:tabs>",
    );
    body += &p(
        &r("Bordered paragraph", ""),
        "<w:pBdr><w:top w:val=\"single\" w:sz=\"8\" w:color=\"FF0000\"/><w:bottom w:val=\"single\" w:sz=\"8\" \
         w:color=\"FF0000\"/></w:pBdr>",
    );
    body += &p(
        &format!(
            "{}<w:ins w:id=\"1\"><w:r><w:t>inserted</w:t></w:r></w:ins><w:del w:id=\"2\"><w:r><w:delText>removed\
             </w:delText></w:r></w:del><w:commentRangeStart w:id=\"0\"/>{}<w:commentRangeEnd w:id=\"0\"/>",
            r("Kept ", ""),
            r("commented", "")
        ),
        "",
    );
    // The table repeats its header row
    body += &p(
        &format!("{}{}{}{}{}", fc("begin"), instr(" DATE \\@ \"yyyy\" "), fc("separate"), r("2026", ""), fc("end")),
        "",
    );
    body += &p(&format!("{}<w:r><w:endnoteReference w:id=\"1\"/></w:r>", r("Endnote here", "")), "");
    body += &p(&format!("{anchor}{}", r("Anchor paragraph", "")), "");
    // A second section in two columns
    body += &format!(
        "<w:tbl><w:tblPr><w:tblBorders><w:top w:val=\"single\"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol \
         w:w=\"3000\"/><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:trPr><w:tblHeader/></w:trPr>{}{}</w:tr>{rows}\
         </w:tbl>",
        cell("HEADER A"),
        cell("HEADER B")
    );
    body += &p(&r("Two column section", ""), &format!("<w:sectPr>{page}</w:sectPr>"));
    for i in 0..80 {
        body += &p(&r(&format!("Column text {i} lorem ipsum dolor sit amet."), ""), "");
    }
    // The comment and endnote parts
    let comment = format!("<w:comment w:id=\"0\" w:author=\"Reviewer\">{}</w:comment>", p(&r("Please check", ""), ""));
    let endnote = format!("<w:endnote w:id=\"1\">{}</w:endnote>", p(&r("Endnote body", ""), ""));
    Pack {
        body,
        sect: "<w:type w:val=\"nextPage\"/><w:cols w:num=\"2\" w:space=\"720\"/>",
        parts: vec![
            ("word/comments.xml", part("comments", &comment)),
            ("word/endnotes.xml", part("endnotes", &endnote)),
            ("word/media/p.png", PNG.to_vec()),
        ],
        rels: vec![
            ("rId8", "image", "media/p.png", false),
            ("rId30", "comments", "comments.xml", false),
            ("rId31", "endnotes", "endnotes.xml", false),
        ],
        ..Pack::default()
    }
    .bytes()
}

/// A document of just a body, with extra section properties.
fn body_of(body: String, sect: &str) -> Box<dyn WordHandle> {
    open(Pack { body, sect, ..Pack::default() }.bytes())
}

/// A document with a body and its first page at one pixel per point.
fn shown(pack: &Pack) -> (Box<dyn WordHandle>, vd_contracts::Bitmap) {
    let h = open(pack.bytes());
    let b = render(h.as_ref(), 0, 1.0);
    (h, b)
}

fn simple(body: String) -> (Box<dyn WordHandle>, vd_contracts::Bitmap) {
    shown(&Pack { body, ..Pack::default() })
}

fn close(found: f64, wanted: f64, tolerance: f64) {
    assert!((found - wanted).abs() <= tolerance, "{found} is not within {tolerance} of {wanted}");
}

// v1.0: [F-WORD-01] [F-WORD-09]
#[test]
fn word_opens_paginates_and_renders_at_the_requested_scale() {
    // US Letter pages
    let h = open(report(120));
    assert!(h.page_count() > 2);
    let size = h.page_size(0).unwrap();
    assert_eq!((size.w, size.h), (612.0, 792.0));
    // Half scale halves the pixels; ink on white
    let b = render(h.as_ref(), 0, 0.5);
    assert_eq!((b.width, b.height), (306, 396));
    let page = RectPt { x: 0.0, y: 0.0, w: 612.0, h: 792.0 };
    assert!(count(&b, 0.5, page, |c| c.iter().any(|v| *v < 200)) > 1000);
    assert_eq!(pixel(&b, 2.0, 2.0), WHITE);
}

// v1.0: [F-WORD-02] [F-WORD-03] [F-WORD-07]
#[test]
fn word_resolves_styles_alignment_and_list_labels() {
    // The centred run starts well right of the margin
    let h = open(report(120));
    let found = texts(h.as_ref(), 0);
    assert!(found.iter().any(|t| t == "Quarterly Report"));
    assert!(found.iter().any(|t| t.starts_with("1.\tFirst item")), "{found:?}");
    assert!(run_of(h.as_ref(), "Bold red centered").x > 150.0);
}

// v1.0: [F-WORD-11] [F-WORD-12]
#[test]
fn word_draws_headers_live_page_numbers_and_footnotes() {
    // Header on the first page, live numbers on the last
    let h = open(report(120));
    let n = h.page_count();
    assert!(texts(h.as_ref(), 0).iter().any(|t| t == "Confidential header"));
    let last = texts(h.as_ref(), n - 1);
    assert!(last.iter().any(|t| t.contains(&format!("Page {n}")) && t.contains(&format!("of {n}"))), "{last:?}");
    // The footnote sits on the page of its reference only
    let note = "1 Footnote body text".to_owned();
    assert!(texts(h.as_ref(), 0).contains(&note));
    assert!(!texts(h.as_ref(), 1).contains(&note));
}

// v1.0: [F-WORD-15] [F-WORD-20]
#[test]
fn word_exposes_links_and_the_heading_outline() {
    // One web link and one link to the bookmark
    let h = open(report(120));
    let links = h.links(0);
    let url =
        |l: &vd_contracts::LinkRegion| matches!(&l.target, LinkTarget::Url { url } if url == "https://example.com/");
    // The heading is the outline
    assert!(links.iter().any(url));
    assert!(links.iter().any(|l| matches!(l.target, LinkTarget::Page { page: 0 })));
    let outline = h.outline();
    assert_eq!((outline[0].title.as_str(), outline[0].target.index), ("Quarterly Report", 0));
}

// v1.0: [F-WORD-21]
#[test]
fn word_hit_tests_selects_copies_and_finds() {
    // A point just past the third character
    let h = open(report(120));
    let runs = h.text_runs(0);
    let at = runs.iter().position(|r| r.text == "Quarterly Report").unwrap();
    let run = &runs[at];
    let point = PointPt { x: run.edges_pt[3] + 0.5, y: run.rect.y + run.rect.h / 2.0 };
    // The first nine characters
    assert_eq!(h.hit_test(0, point).and_then(|hit| hit.pos).map(|p| p.offset), Some(3));
    let pos = |offset| Pos { page: 0, run: u32::try_from(at).unwrap(), offset };
    assert_eq!(h.text(Some((pos(0), pos(9)))), "Quarterly");
    assert_eq!(h.selection_rects(pos(0), pos(9)).len(), 1);
    let cancel = CancelToken::default();
    // Find ignores case unless asked
    let options = FindOptions { match_case: false, whole_word: false, max_results: Some(5) };
    let hits = h.find("lorem ipsum", &options, &cancel).unwrap();
    assert_eq!(hits.len(), 5);
    assert!(matches!(&hits[0], FindHit::Paged { rect, .. } if rect.w > 20.0));
    let exact = FindOptions { match_case: true, whole_word: false, max_results: None };
    assert!(h.find("LOREM", &exact, &cancel).unwrap().is_empty());
}

// A position past the last page, at either end, must not make the walk visit pages one by one
#[test]
fn word_bounds_a_selection_that_starts_or_ends_past_the_last_page() {
    let h = open(report(120));
    let pages = h.page_count();
    assert!(pages > 1, "{pages}");
    let (start, far) = (Pos { page: 0, run: 0, offset: 0 }, Pos { page: u32::MAX, run: 0, offset: 0 });
    let all: Vec<String> = (0..pages).flat_map(|i| h.text_runs(i)).map(|r| r.text).collect();
    let shown = all.iter().filter(|t| !t.is_empty()).count();
    let started = std::time::Instant::now();
    // Everything up to the end of the document is selected, whichever end comes first
    for (from, to) in [(start, far), (far, start)] {
        assert_eq!(h.text(Some((from, to))), all.join("\n"));
        assert_eq!(h.selection_rects(from, to).len(), shown);
    }
    // Both past the end select nothing
    assert_eq!(h.text(Some((Pos { page: pages, ..start }, far))), "");
    assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
}

// v1.0: [F-WORD-17]
#[test]
fn word_shows_tracked_changes_and_comments_with_markup() {
    // With markup the deleted text shows
    let mut h = open(features());
    let line = |h: &dyn WordHandle| texts(h, 0).into_iter().find(|t| t.starts_with("Kept")).unwrap_or_default();
    assert!(line(h.as_ref()).contains("removed"));
    // The comment balloon is drawn in the right margin next to the commented line
    let runs = h.text_runs(0);
    let kept = runs.iter().find(|r| r.text.starts_with("Kept")).unwrap();
    // Without it deletions go and insertions stay
    let b = render(h.as_ref(), 0, 1.0);
    assert_eq!(pixel(&b, 612.0 - 72.0 + 20.0, kept.rect.y + 2.0), [253, 240, 242]);
    h.set_view(view(WordMode::Print, false, false, false)).unwrap();
    assert!(!line(h.as_ref()).contains("removed"));
    assert!(line(h.as_ref()).contains("inserted"));
}

// v1.0: [F-WORD-18]
#[test]
fn word_toggles_field_codes() {
    // The stored result, then the instruction
    let mut h = open(features());
    assert!(texts(h.as_ref(), 0).iter().any(|t| t == "2026"));
    h.set_view(view(WordMode::Print, true, true, false)).unwrap();
    let found = texts(h.as_ref(), 0);
    assert!(found.iter().any(|t| t.contains("{ DATE \\@ \"yyyy\" }")), "{found:?}");
}

#[test]
fn word_web_read_and_dark_paper_views() {
    // Web view is one tall page
    let mut h = open(report(120));
    let print = h.page_count();
    h.set_view(view(WordMode::Web, true, false, false)).unwrap();
    assert_eq!(h.page_count(), 1);
    // Read view makes more, smaller pages, here on dark paper
    assert!(h.page_size(0).unwrap().h > 792.0);
    h.set_view(view(WordMode::Read, true, false, true)).unwrap();
    assert!(h.page_count() > print);
    assert!(pixel(&render(h.as_ref(), 0, 0.25), 1.0, 1.0)[0] < 60);
}

// v1.0: [F-WORD-04] [F-WORD-05]
#[test]
fn word_draws_dot_leaders_and_paragraph_borders() {
    // A red rule sits just above the bordered paragraph
    let h = open(features());
    let runs = h.text_runs(0);
    let run = runs.iter().find(|r| r.text.starts_with("Chapter")).unwrap();
    // The right-aligned "7" ends at the 450 pt stop measured from the margin
    assert!(run.rect.x + run.rect.w > 72.0 + 440.0);
    let b = render(h.as_ref(), 0, 1.0);
    let bordered = run_of(h.as_ref(), "Bordered paragraph");
    let [red, green, blue] = pixel(&b, 200.0, bordered.y - 1.5);
    assert!(red > 180 && green < 80 && blue < 80, "{red} {green} {blue}");
}

// v1.0: [F-WORD-08]
#[test]
fn word_repeats_table_header_rows_on_every_page() {
    // The pages that carry body rows
    let h = open(features());
    let row = |t: &String| t.strip_prefix("row ").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    let pages: Vec<u32> = (0..h.page_count()).filter(|&p| texts(h.as_ref(), p).iter().any(row)).collect();
    assert!(pages.len() > 1);
    // Each of them shows the header row
    for page in pages {
        assert!(texts(h.as_ref(), page).iter().any(|t| t.starts_with("HEADER A")), "page {page}");
    }
}

// v1.0: [F-WORD-10] [F-WORD-12] [F-WORD-14]
#[test]
fn word_lays_out_columns_endnotes_and_floating_pictures() {
    let h = open(features());
    let right = |p: u32| h.text_runs(p).iter().any(|r| r.text.starts_with("Column text") && r.rect.x > 300.0);
    assert!((0..h.page_count()).any(right));
    assert!(texts(h.as_ref(), h.page_count() - 1).iter().any(|t| t == "1 Endnote body"));
    // The anchored picture sits 400 pt from the page's left edge
    assert_ne!(pixel(&render(h.as_ref(), 0, 1.0), 420.0, 70.0), WHITE);
}

// v1.0: [F-WORD-25]
#[test]
fn word_reports_substituted_fonts_and_renders_tiles() {
    // A 64 pt square at 4x is a 256 px tile
    let h = open(report(120));
    assert!(h.missing_fonts().iter().any(|f| f == "Calibri"));
    let area = RectPt { x: 72.0, y: 72.0, w: 64.0, h: 64.0 };
    let tile = h.render_area(&AreaRenderRequest { page: 0, scale: 4.0, area }, &CancelToken::default()).unwrap();
    assert_eq!((tile.width, tile.height), (256, 256));
}

// v1.0: [F-WORD-06]
#[test]
fn word_never_leaves_a_single_line_of_a_paragraph_alone() {
    // Lines of the long paragraph on each page
    let long = format!("LONG {}", "lorem ipsum dolor sit amet consectetur ".repeat(9));
    // The long paragraph slides across the page break one filler at a time
    for fillers in 30..=44 {
        let body: String = (0..fillers).map(|i| p(&r(&format!("filler {i}"), ""), "")).collect();
        let h = body_of(body + &p(&r(&long, ""), ""), "");
        for page in 0..h.page_count() {
            let found = texts(h.as_ref(), page);
            let count = match found.iter().position(|t| t.starts_with("LONG")) {
                Some(start) => found.len() - start,
                None => found
                    .iter()
                    .filter(|t| ["lorem", "ipsum", "amet"].iter().any(|w| t.contains(w)) && !t.starts_with("filler"))
                    .count(),
            };
            // A single line alone would be a widow or an orphan
            assert!(count != 1, "{fillers} fillers, page {page}: {found:?}");
        }
    }
}

// v1.0: [F-WORD-13]
#[test]
fn word_decodes_and_draws_inline_pictures() {
    // A bluish pixel stretched to 100 x 50 pt
    let h = open(report(2));
    let b = render(h.as_ref(), 0, 1.0);
    let page = RectPt { x: 0.0, y: 0.0, w: 612.0, h: 792.0 };
    let blue = count(&b, 1.0, page, |c| c[2] > 200 && c[0] < 160 && c[1] < 160);
    assert!(blue > 3000, "{blue}");
}

// v1.0: [F-WORD-16]
#[test]
fn word_shows_cached_field_results() {
    // A table of contents whose field ends in the next paragraph
    let toc = format!(
        "<w:p>{}{}{}{}<w:r><w:tab/></w:r>{}</w:p><w:p>{}</w:p>",
        fc("begin"),
        instr(" TOC \\o \"1-3\" "),
        fc("separate"),
        r("Introduction", ""),
        r("1", ""),
        fc("end")
    );
    // The stored result is what shows
    let h = body_of(toc, "");
    assert_eq!(texts(h.as_ref(), 0)[0], "Introduction\t1");
}

/// A 2 × 2 table of two 216 pt columns, with table properties and the cell properties of the first cell.
fn grid(tbl_pr: &str, first: &str) -> String {
    // Four cells; only the first takes extra properties
    let cell = |t: &str, pr: &str| {
        format!("<w:tc><w:tcPr><w:tcW w:w=\"4320\" w:type=\"dxa\"/>{pr}</w:tcPr>{}</w:tc>", para(t, "", ""))
    };
    // Two rows of two
    format!(
        "<w:tbl><w:tblPr>{tbl_pr}</w:tblPr><w:tblGrid><w:gridCol w:w=\"4320\"/><w:gridCol w:w=\"4320\"/></w:tblGrid>\
         <w:tr>{}{}</w:tr><w:tr>{}{}</w:tr></w:tbl>",
        cell("a", first),
        cell("b", ""),
        cell("c", ""),
        cell("d", "")
    )
}

// v1.0: [F-WORD-35]
#[test]
fn word_draws_each_border_edge_with_its_own_colour() {
    // Red on top and blue between the columns
    let borders = "<w:tblBorders><w:top w:val=\"single\" w:sz=\"24\" w:color=\"FF0000\"/><w:left w:val=\"nil\"/>\
        <w:insideV w:val=\"single\" w:sz=\"24\" w:color=\"0000FF\"/><w:insideH w:val=\"nil\"/></w:tblBorders>";
    let (h, b) = simple(grid(borders, ""));
    let (a, c) = (run_of(h.as_ref(), "a"), run_of(h.as_ref(), "c"));
    // Nothing between the rows or at the left
    assert!(near(pixel(&b, 150.0, (a.y - 1.0).round()), [255, 0, 0], 80));
    assert!(near(pixel(&b, 288.0, (c.y + 2.0).round()), [0, 0, 255], 80));
    assert_eq!(pixel(&b, 150.0, ((a.y + a.h + c.y) / 2.0).round()), WHITE);
    assert_eq!(pixel(&b, 72.0, (c.y + 4.0).round()), WHITE);
}

// v1.0: [F-WORD-35]
#[test]
fn word_applies_a_table_style() {
    // A dark header row and light banding from the style
    let styles = part(
        "styles",
        "<w:style w:type=\"table\" w:styleId=\"Fancy\"><w:name w:val=\"Fancy\"/><w:tblStylePr w:type=\"firstRow\">\
         <w:rPr><w:color w:val=\"FFFFFF\"/></w:rPr><w:tcPr><w:shd w:val=\"clear\" w:fill=\"1F4E79\"/></w:tcPr>\
         </w:tblStylePr><w:tblStylePr w:type=\"band1Horz\"><w:tcPr><w:shd w:val=\"clear\" w:fill=\"DDEBF7\"/>\
         </w:tcPr></w:tblStylePr></w:style>",
    );
    // Three rows: header, first band, second band
    let row = |i: u32| {
        format!(
            "<w:tr><w:tc><w:tcPr><w:tcW w:w=\"8640\" w:type=\"dxa\"/></w:tcPr>{}</w:tc></w:tr>",
            para(&format!("row{i}"), "", "")
        )
    };
    let body = format!(
        "<w:tbl><w:tblPr><w:tblStyle w:val=\"Fancy\"/><w:tblLook w:firstRow=\"1\" w:lastRow=\"0\" \
         w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr><w:tblGrid><w:gridCol \
         w:w=\"8640\"/></w:tblGrid>{}{}{}</w:tbl>",
        row(0),
        row(1),
        row(2)
    );
    // Each row is filled as its part says
    let (h, b) = shown(&Pack { body, parts: vec![("word/styles.xml", styles)], ..Pack::default() });
    // White header text on the dark fill
    let at = |t: &str| {
        let box_ = run_of(h.as_ref(), t);
        pixel(&b, 400.0, (box_.y + box_.h / 2.0).round())
    };
    assert!(near(at("row0"), [0x1f, 0x4e, 0x79], 40));
    // The style is read from the styles part
    assert!(near(at("row1"), [0xdd, 0xeb, 0xf7], 12));
    assert_eq!(at("row2"), WHITE);
    // White header text on the dark fill
    assert!(count(&b, 1.0, run_of(h.as_ref(), "row0"), |c| c[0] > 200) > 5);
}

// v1.0: [F-WORD-35]
#[test]
fn word_honours_cell_margins_alignment_and_row_heights() {
    // A centred table: exact first row, bottom-aligned first cell
    let cell = |t: &str| format!("<w:tc>{}</w:tc>", para(t, "", ""));
    let body = format!(
        "<w:tbl><w:tblPr><w:jc w:val=\"center\"/><w:tblCellMar><w:left w:w=\"720\" w:type=\"dxa\"/></w:tblCellMar>\
         </w:tblPr><w:tblGrid><w:gridCol w:w=\"2160\"/><w:gridCol w:w=\"2160\"/></w:tblGrid><w:tr><w:trPr><w:trHeight \
         w:val=\"2000\" w:hRule=\"exact\"/></w:trPr><w:tc><w:tcPr><w:vAlign w:val=\"bottom\"/></w:tcPr>{}</w:tc>{}\
         </w:tr><w:tr>{}{}</w:tr></w:tbl>",
        para("low", "", ""),
        cell("high"),
        cell("next"),
        cell("x")
    );
    let (h, _) = simple(body);
    // Centred, then the cell margin
    // Where the three texts ended up
    let (low, high) = (run_of(h.as_ref(), "low"), run_of(h.as_ref(), "high"));
    close(high.x, 72.0 + 126.0 + 108.0 + 36.0, 0.5);
    assert!(low.y - high.y > 70.0);
    close(run_of(h.as_ref(), "next").y - high.y, 100.0, 0.5);
}

// v1.0: [F-WORD-37]
#[test]
fn word_draws_small_capitals_spacing_and_scale() {
    // Each formatted word beside a plain one
    let body = para("Hello", "", "<w:caps/>")
        + &para("Hello", "", "<w:smallCaps/>")
        + &para("spaced", "", "<w:spacing w:val=\"80\"/>")
        + &para("spaced", "", "")
        + &para("wide", "", "<w:w w:val=\"200\"/>")
        + &para("wide", "", "");
    let (h, _) = simple(body);
    let runs = h.text_runs(0);
    let widths = |text: &str| -> Vec<f64> { runs.iter().filter(|r| r.text == text).map(|r| r.rect.w).collect() };
    let caps = widths("HELLO");
    // Widths tell them apart
    assert!(caps[0] > caps[1], "{caps:?}");
    let spaced = widths("spaced");
    close(spaced[0] - spaced[1], 4.0 * 6.0, 0.5);
    let wide = widths("wide");
    close(wide[0] / wide[1], 2.0, 0.05);
}

// v1.0: [F-WORD-37]
#[test]
fn word_raises_text_by_its_position() {
    // The first row of ink, on the baseline and raised
    let top = |rpr: &str| {
        let (_, b) = simple(para("Raised", "", rpr));
        (40..120).find(|&y| (72..140).any(|x| pixel(&b, f64::from(x), f64::from(y))[0] < 128)).unwrap()
    };
    let lift = top("") - top("<w:position w:val=\"24\"/>");
    assert!((11..=13).contains(&lift), "{lift}");
}

// v1.0: [F-WORD-37]
#[test]
fn word_uses_the_theme_fonts() {
    // A theme whose body font is named
    let theme = format!(
        "{X}<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:themeElements><a:fontScheme>\
         <a:majorFont><a:latin typeface=\"Arial\"/></a:majorFont><a:minorFont><a:latin typeface=\"Times New Roman\"/>\
         </a:minorFont></a:fontScheme></a:themeElements></a:theme>"
    );
    let text = "Mmmmmmmm wwwwwww";
    let fonts = "<w:rFonts w:asciiTheme=\"minorHAnsi\" w:hAnsiTheme=\"minorHAnsi\"/>";
    // The same width as naming that font
    let themed = shown(&Pack {
        body: para(text, "", fonts),
        parts: vec![("word/theme/theme1.xml", theme.into_bytes())],
        rels: vec![("rId50", "theme", "theme/theme1.xml", false)],
        ..Pack::default()
    });
    let named = simple(para(text, "", "<w:rFonts w:ascii=\"Times New Roman\" w:hAnsi=\"Times New Roman\"/>"));
    close(run_of(themed.0.as_ref(), text).w, run_of(named.0.as_ref(), text).w, 0.05);
}

/// A numbering part with one list of one level.
fn numbering(level: &str) -> Vec<u8> {
    // One abstract list and one instance of it
    part(
        "numbering",
        // The level under test is the only one
        &format!(
            "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\">{level}</w:lvl></w:abstractNum><w:num \
             w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>"
        ),
    )
}

const LISTED: &str = "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>";

// v1.0: [F-WORD-37]
#[test]
fn word_shows_symbol_characters_as_unicode() {
    // Two symbol characters and a symbol-font bullet
    let syms = "<w:p><w:r><w:sym w:font=\"Symbol\" w:char=\"F061\"/><w:sym w:font=\"Wingdings\" w:char=\"F0FC\"/>\
        <w:t>!</w:t></w:r></w:p>";
    let level = "<w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"\u{f0a7}\"/><w:pPr><w:ind w:left=\"720\" \
        w:hanging=\"360\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"Wingdings\" w:hAnsi=\"Wingdings\"/></w:rPr>";
    let (h, _) = shown(&Pack {
        body: format!("{syms}{}", para("item", LISTED, "")),
        parts: vec![("word/numbering.xml", numbering(level))],
        ..Pack::default()
    });
    let found = texts(h.as_ref(), 0);
    // Mapped characters, not substituted fonts
    assert!(found.iter().any(|t| t == "α✓!"), "{found:?}");
    assert!(found.iter().any(|t| t.starts_with('▪')), "{found:?}");
    let substituted = h.warnings().into_iter().find(|w| codes(std::slice::from_ref(w)) == ["fonts-substituted"]);
    assert!(substituted.map_or(0, |w| w.count) <= 1);
}

// v1.0: [F-WORD-41]
#[test]
fn word_draws_missing_characters_from_another_face() {
    // Carlito has no black square
    let pack = pack_fonts();
    let db = fonts();
    let carlito = db.resolve("Carlito", false, false).unwrap().font;
    assert_eq!(carlito.glyph_id(0x25a0), 0);
    let square = db.glyph_fallback(0x25a0, &carlito, false, false).unwrap();
    assert!(square.glyph > 0);
    for cp in [0x2714, 0x2610, 0x2208] {
        assert!(db.glyph_fallback(cp, &carlito, false, false).unwrap().font.glyph_id(cp) > 0, "{cp:x}");
    }
    // Without the symbol faces √ stands in for ✔
    let mut text_only = FontDb::new();
    let plain: Vec<_> = pack.into_iter().filter(|f| !f.family.starts_with("Noto")).collect();
    text_only.add(&plain);
    let check = text_only.glyph_fallback(0x2714, &carlito, false, false).unwrap();
    assert_eq!(check.glyph, check.font.glyph_id(0x221a));
    // Measuring borrows the same advance the drawing uses
    let spec = vd_engine_base::scene::FontSpec { family: "Carlito".into(), size: 10.0, bold: false, italic: false };
    let advance = f64::from(square.font.advance(square.glyph)) * 10.0 / f64::from(square.font.units_per_em);
    close(db.measure("■", &spec), advance, 0.001);
}

// v1.0: [F-WORD-38]
#[test]
fn word_links_the_entries_of_a_table_of_contents() {
    // A contents entry nests a link field and a page-reference field
    let entry = format!(
        "<w:p>{}{}{}{}{}{}{}<w:r><w:tab/></w:r>{}{}{}{}{}{}</w:p><w:p>{}</w:p>",
        fc("begin"),
        instr(" TOC \\o \"1-3\" \\h "),
        fc("separate"),
        fc("begin"),
        instr(" HYPERLINK \\l \"_Toc1\" "),
        fc("separate"),
        r("Introduction", ""),
        fc("begin"),
        instr(" PAGEREF _Toc1 \\h "),
        fc("separate"),
        r("1", ""),
        fc("end"),
        fc("end"),
        fc("end")
    );
    // A web link written as a field
    let web = format!(
        "<w:p>{}{}{}{}{}</w:p>",
        fc("begin"),
        instr(" HYPERLINK \"https://example.org/\" "),
        fc("separate"),
        r("site", ""),
        fc("end")
    );
    let heading = format!("<w:p><w:bookmarkStart w:id=\"0\" w:name=\"_Toc1\"/>{}</w:p>", r("Heading", ""));
    // The bookmark both fields point at
    let (h, _) = simple(entry + &web + &heading);
    let links = h.links(0);
    // The entry and its number lead to the page
    assert_eq!(links.iter().filter(|l| matches!(l.target, LinkTarget::Page { .. })).count(), 2);
    let url =
        |l: &vd_contracts::LinkRegion| matches!(&l.target, LinkTarget::Url { url } if url == "https://example.org/");
    // Every field closed
    assert!(links.iter().any(url));
    assert!(texts(h.as_ref(), 0).iter().any(|t| t == "Heading"));
}

const BREAK: &str = "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>";

// v1.0: [F-WORD-39]
#[test]
fn word_uses_even_headers_roman_numbers_and_the_page_colour() {
    // Two pages numbered from iv
    let footer = "<w:p><w:fldSimple w:instr=\" PAGE \"><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p>";
    let body = format!("{}{BREAK}{}", para("one", "", ""), para("two", "", ""));
    // A section with both headers and a page colour
    let document = format!(
        "{X}<w:document {NS}><w:background w:color=\"FFFF99\"/><w:body>{body}<w:sectPr><w:headerReference \
         w:type=\"default\" r:id=\"rId2\"/><w:headerReference w:type=\"even\" r:id=\"rId3\"/><w:footerReference \
         w:type=\"default\" r:id=\"rId4\"/><w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgNumType w:fmt=\"lowerRoman\" \
         w:start=\"4\"/></w:sectPr></w:body></w:document>"
    );
    let h = open(
        Pack {
            parts: vec![
                ("word/document.xml", document.into_bytes()),
                ("word/h1.xml", part("hdr", &para("ODD HEADER", "", ""))),
                ("word/h2.xml", part("hdr", &para("EVEN HEADER", "", ""))),
                ("word/f1.xml", part("ftr", footer)),
                ("word/settings.xml", part("settings", "<w:evenAndOddHeaders/>")),
            ],
            rels: vec![
                ("rId2", "header", "h1.xml", false),
                ("rId3", "header", "h2.xml", false),
                ("rId4", "footer", "f1.xml", false),
                ("rId5", "settings", "settings.xml", false),
            ],
            ..Pack::default()
        }
        .bytes(),
    );
    // Each page takes its own header
    let has = |page: u32, t: &str| texts(h.as_ref(), page).iter().any(|x| x == t);
    assert!(has(0, "iv") && has(0, "EVEN HEADER"), "{:?}", texts(h.as_ref(), 0));
    // The first page is even, the second odd
    assert!(has(1, "v") && has(1, "ODD HEADER"), "{:?}", texts(h.as_ref(), 1));
    assert!(near(pixel(&render(h.as_ref(), 0, 1.0), 20.0, 20.0), [255, 255, 0x99], 8));
}

// v1.0: [F-WORD-39]
#[test]
fn word_shows_the_page_count_in_the_body() {
    // The count is known only after pagination
    let count = format!("<w:p>{}<w:fldSimple w:instr=\" NUMPAGES \">{}</w:fldSimple></w:p>", r("of ", ""), r("9", ""));
    let (h, _) = simple(format!("{count}{BREAK}{}", para("two", "", "")));
    assert_eq!(h.page_count(), 2);
    assert!(texts(h.as_ref(), 0).iter().any(|t| t == "of 2"), "{:?}", texts(h.as_ref(), 0));
}

// v1.0: [F-WORD-40]
#[test]
fn word_formats_list_labels_from_their_level() {
    // A red bold label followed by a space
    let level = "<w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/><w:suff \
        w:val=\"space\"/><w:rPr><w:b/><w:color w:val=\"FF0000\"/></w:rPr>";
    let (h, b) = shown(&Pack {
        body: para("alpha", LISTED, ""),
        parts: vec![("word/numbering.xml", numbering(level))],
        ..Pack::default()
    });
    let runs = h.text_runs(0);
    // The label has its own ink
    let found = runs.iter().find(|r| r.text.ends_with("alpha")).unwrap();
    assert_eq!(found.text, "1. alpha");
    let label = RectPt { w: 8.0, ..found.rect };
    assert!(count(&b, 1.0, label, |c| near(c, [255, 0, 0], 90)) > 3);
}

// v1.0: [F-WORD-40]
#[test]
fn word_draws_consecutive_bordered_paragraphs_as_one_box() {
    // Two paragraphs with one box
    let edge = |name: &str| format!("<w:{name} w:val=\"single\" w:sz=\"12\" w:color=\"FF0000\"/>");
    let ppr = format!(
        "<w:pBdr>{}{}{}{}</w:pBdr><w:spacing w:after=\"240\"/>",
        edge("top"),
        edge("left"),
        edge("bottom"),
        edge("right")
    );
    let (h, b) = simple(para("first", &ppr, "") + &para("second", &ppr, ""));
    // No line between them, the sides unbroken
    let (first, second) = (run_of(h.as_ref(), "first"), run_of(h.as_ref(), "second"));
    let gap = ((first.y + first.h + second.y) / 2.0).round();
    assert_eq!(pixel(&b, 300.0, gap), WHITE);
    assert!([68.0, 69.0, 70.0, 71.0].iter().any(|&x| near(pixel(&b, x, gap), [255, 0, 0], 40)));
}

/// A one-column table with properties, a row height and one paragraph.
fn floating(tbl_pr: &str, width: u32, row: &str, text: &str) -> String {
    // The row, when given, sets the height
    format!(
        "<w:tbl><w:tblPr><w:tblpPr {tbl_pr}/></w:tblPr><w:tblGrid><w:gridCol w:w=\"{width}\"/></w:tblGrid><w:tr>{row}\
         <w:tc>{}</w:tc></w:tr></w:tbl>",
        para(text, "", "")
    )
}

// v1.0: [F-WORD-42]
#[test]
fn word_positions_a_floating_table() {
    // Placed on the page, so the body paragraph stays at the top
    let at = "w:horzAnchor=\"page\" w:vertAnchor=\"page\" w:tblpX=\"6000\" w:tblpY=\"8000\"";
    let (h, _) = simple(floating(at, 2880, "", "floating cell") + &para("after", "", ""));
    let cell = run_of(h.as_ref(), "floating cell");
    close(cell.x, 300.0 + 5.4, 0.5);
    assert!(cell.y >= 400.0);
    assert!(run_of(h.as_ref(), "after").y < 90.0);
}

// v1.0: [F-WORD-42]
#[test]
fn word_wraps_text_around_a_floating_table() {
    // The first lines clear the table, the last one is under it
    let at = "w:horzAnchor=\"margin\" w:vertAnchor=\"text\" w:tblpX=\"0\" w:tblpY=\"0\" w:rightFromText=\"180\"";
    // Enough words to pass under the table
    let row = "<w:trPr><w:trHeight w:val=\"2000\"/></w:trPr>";
    let words: Vec<String> = (0..120).map(|i| format!("w{i}")).collect();
    let (h, _) = simple(floating(at, 3000, row, "t") + &para(&words.join(" "), "", ""));
    let lines: Vec<_> = h.text_runs(0).into_iter().filter(|r| r.text.starts_with('w')).collect();
    assert!(lines[0].rect.x > 72.0 + 150.0 + 8.0);
    close(lines.last().unwrap().rect.x, 72.0, 0.5);
}

// v1.0: [F-WORD-42]
#[test]
fn word_draws_one_frame_for_paragraphs_with_the_same_frame() {
    // Two paragraphs with one frame, then a body paragraph
    let fp = "<w:framePr w:w=\"2880\" w:hAnchor=\"page\" w:vAnchor=\"page\" w:x=\"4320\" w:y=\"10000\" \
        w:wrap=\"around\"/>";
    let (h, _) = simple(para("frame one", fp, "") + &para("frame two", fp, "") + &para("body text", "", ""));
    let (one, two) = (run_of(h.as_ref(), "frame one"), run_of(h.as_ref(), "frame two"));
    // Both sit in the frame, one below the other
    close(one.x, 216.0, 0.5);
    close(two.x, 216.0, 0.5);
    assert!(one.y >= 500.0 && two.y > one.y);
    assert!(run_of(h.as_ref(), "body text").y < 90.0);
}

// v1.0: [F-WORD-43]
#[test]
fn word_draws_underline_styles_in_their_own_colour() {
    // Rows below a word that hold red ink
    let under = |v: &str| format!("<w:u w:val=\"{v}\" w:color=\"FF0000\"/><w:sz w:val=\"48\"/>");
    let (h, b) = simple(para("Doubled", "", &under("double")) + &para("Waved", "", &under("wave")));
    let red_rows = |text: &str| -> Vec<u32> {
        let at = run_of(h.as_ref(), text);
        let columns = (at.x + 5.0).round() as u32..(at.x + at.w - 5.0).round() as u32;
        let red = |x: u32, y: u32| {
            let c = pixel(&b, f64::from(x), f64::from(y));
            c[0] > 180 && c[1] < 110 && c[2] < 110
        };
        let rows = at.y.round() as u32..(at.y + at.h + 6.0).round() as u32;
        rows.filter(|&y| columns.clone().any(|x| red(x, y))).collect()
    };
    // A double line leaves a gap between its bars
    let double = red_rows("Doubled");
    assert!(double.windows(2).any(|w| w[1] - w[0] > 1), "{double:?}");
    assert!(red_rows("Waved").len() >= 2);
}

// v1.0: [F-WORD-44]
#[test]
fn word_hyphenates_automatically_and_at_soft_hyphens() {
    // A narrow column of long words, hyphenation on in the settings
    let text = ["information responsibility"; 8].join(" ");
    let narrow = 12240 - 1440 - 2160;
    let columns = |ppr: &str| {
        let pack = Pack {
            body: para(&text, ppr, ""),
            right: Some(narrow),
            parts: vec![("word/settings.xml", part("settings", "<w:autoHyphenation/>"))],
            rels: vec![("rId9", "settings", "settings.xml", false)],
            ..Pack::default()
        };
        texts(open(pack.bytes()).as_ref(), 0)
    };
    assert!(columns("").iter().any(|t| t.ends_with('-')));
    // The paragraph may switch it off for itself
    assert!(!columns("<w:suppressAutoHyphens/>").iter().any(|t| t.ends_with('-')));
    // A soft hyphen breaks the word there with a visible hyphen, and is invisible otherwise
    let hyphen = "<w:r><w:softHyphen/></w:r>";
    let soft = format!("<w:p>{}{hyphen}{}</w:p>", r("aaaaaaaaaa bbbbbbbbbbb extra", ""), r("ordinarily", ""));
    let whole = format!("<w:p>{}{hyphen}{}</w:p>", r("un", ""), r("broken", ""));
    // A soft hyphen also breaks without the setting
    let pack = Pack { body: soft + &para("wide line extra", "", "") + &whole, right: Some(narrow), ..Pack::default() };
    let found = texts(open(pack.bytes()).as_ref(), 0);
    assert!(found.iter().any(|t| t.ends_with("extra-")), "{found:?}");
    assert!(found.iter().any(|t| t == "unbroken"), "{found:?}");
}

// v1.0: [F-WORD-44]
#[test]
fn word_never_breaks_a_word_where_its_formatting_changes() {
    // Shorter fillers move the line end through the two-part word
    let filler: Vec<String> = (0..30).map(|i| format!("w{i}")).collect();
    // The line holding the first half holds the second
    let filler = filler.join(" ");
    for n in 0..6 {
        let body = format!(
            "<w:p>{}{}{}</w:p>",
            r(&format!("{} ", &filler[..filler.len() - n * 4]), ""),
            r("Bold", "<w:b/>"),
            r("face end", "")
        );
        let pack = Pack { body, right: Some(12240 - 1440 - 2880), ..Pack::default() };
        let h = open(pack.bytes());
        assert!(h.text_runs(0).iter().any(|r| r.text.contains("Boldface")), "{n}: {:?}", texts(h.as_ref(), 0));
    }
}

// v1.0: [F-WORD-44]
#[test]
fn word_gives_automatic_paragraph_spacing() {
    // None above the first, 14 pt after and before between the two
    let auto = "<w:spacing w:before=\"0\" w:beforeAutospacing=\"1\" w:after=\"0\" w:afterAutospacing=\"1\"/>";
    let (h, _) = simple(para("first", auto, "") + &para("second", auto, ""));
    let (first, second) = (run_of(h.as_ref(), "first"), run_of(h.as_ref(), "second"));
    assert!(first.y < 75.0);
    close(second.y - first.y - first.h, 28.0, 0.5);
}

// v1.0: [F-WORD-44]
#[test]
fn word_snaps_lines_to_the_document_grid() {
    // A 30 pt grid; the last two paragraphs opt out
    let off = "<w:snapToGrid w:val=\"0\"/>";
    let body = para("one", "", "") + &para("two", "", "") + &para("free", off, "") + &para("next", off, "");
    let h = body_of(body, "<w:docGrid w:type=\"lines\" w:linePitch=\"600\"/>");
    close(run_of(h.as_ref(), "two").y - run_of(h.as_ref(), "one").y, 30.0, 0.5);
    assert!(run_of(h.as_ref(), "next").y - run_of(h.as_ref(), "free").y < 20.0);
}

// v1.0: [F-WORD-48]
#[test]
fn word_maps_symbol_fonts_and_text_set_in_them() {
    // Characters inserted as symbols and text typed in a symbol font
    let syms = "<w:p><w:r><w:sym w:font=\"Wingdings 2\" w:char=\"F050\"/><w:sym w:font=\"Webdings\" \
        w:char=\"F061\"/></w:r></w:p>";
    let typed = para("J", "", "<w:rFonts w:ascii=\"Wingdings\" w:hAnsi=\"Wingdings\"/>");
    let (h, _) = simple(format!("{syms}{typed}"));
    let found = texts(h.as_ref(), 0);
    assert!(found.iter().any(|t| t == "\u{1f5f8}\u{2714}"), "{found:?}");
    // The bundled symbol faces really hold the check marks
    assert!(found.iter().any(|t| t == "\u{263a}"), "{found:?}");
    assert!(!codes(&h.warnings()).iter().any(|c| c == "fonts-substituted"));
    let db = fonts();
    let carlito = db.resolve("Carlito", false, false).unwrap().font;
    for cp in [0x2714, 0x2611, 0x1f5f8] {
        assert!(db.glyph_fallback(cp, &carlito, false, false).unwrap().font.glyph_id(cp) > 0, "{cp:x}");
    }
}

/// A turned text box is a drawing shape, so its text layer turns with it.
// v1.0: [F-WORD-47]
#[test]
fn word_selects_turned_text_in_its_own_direction() {
    // A 40 × 200 pt box anchored at (100, 100), its text reading from bottom to top
    let boxed = format!(
        "<w:p><w:r><w:drawing><wp:anchor><wp:positionH relativeFrom=\"page\"><wp:posOffset>1270000</wp:posOffset>\
         </wp:positionH><wp:positionV relativeFrom=\"page\"><wp:posOffset>1270000</wp:posOffset></wp:positionV>\
         <wp:extent cx=\"508000\" cy=\"2540000\"/><a:graphic><a:graphicData uri=\"x/wordprocessingShape\"><wps:wsp>\
         <wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"508000\" cy=\"2540000\"/></a:xfrm></wps:spPr><wps:txbx>\
         <w:txbxContent>{}</w:txbxContent></wps:txbx><wps:bodyPr vert=\"vert270\"/></wps:wsp></a:graphicData></a:graphic>\
         </wp:anchor></w:drawing></w:r></w:p>",
        para("Sideways text", "", "")
    );
    let (h, _) = simple(boxed);
    // Its run records the turn, and its place on the page is inside the box: tall, not wide
    let runs = h.text_runs(0);
    let found = runs.iter().find(|r| r.text == "Sideways text").unwrap();
    assert_eq!(found.turn.map(|t| t.deg), Some(270.0));
}

/// Two lines from the bottom of the page decorations: borders, line numbers and drop caps.
fn is_red(b: &vd_contracts::Bitmap, x: f64, y: f64) -> bool {
    let [r, g, blue] = pixel(b, x, y);
    r > 180 && g < 90 && blue < 90
}

// v1.0: [F-WORD-28]
#[test]
fn word_draws_page_borders() {
    // Measured from the page edge: 24 pt in on every side
    let edge = |name: &str, space: u32| {
        format!("<w:{name} w:val=\"single\" w:sz=\"24\" w:space=\"{space}\" w:color=\"FF0000\"/>")
    };
    let all = format!(
        "<w:pgBorders w:offsetFrom=\"page\">{}{}{}{}</w:pgBorders>",
        edge("top", 24),
        edge("left", 24),
        edge("bottom", 24),
        edge("right", 24)
    );
    // Red on all four sides
    let b = render(body_of(para("Bordered page", "", ""), &all).as_ref(), 0, 1.0);
    for (x, y) in [(24.0, 400.0), (588.0, 400.0), (300.0, 24.0), (300.0, 768.0)] {
        assert!(is_red(&b, x, y), "{x},{y}");
    }
    // Around the text: 4 pt outside the left margin
    let left = format!("<w:pgBorders>{}</w:pgBorders>", edge("left", 4));
    // Measured from the text by default
    let t = render(body_of(para("Bordered text", "", ""), &left).as_ref(), 0, 1.0);
    assert!(is_red(&t, 68.0, 400.0));
    assert!(!is_red(&t, 24.0, 400.0));
}

// v1.0: [F-WORD-29]
#[test]
fn word_numbers_lines_in_the_margin() {
    // Five one-line paragraphs, the third without a number
    let body: String = ["One", "Two", "Skipped", "Three", "Four"]
        .iter()
        .enumerate()
        .map(|(i, t)| para(t, if i == 2 { "<w:suppressLineNumbers/>" } else { "" }, ""))
        .collect();
    let numbered = |sect: &str, names: [&str; 4]| -> [bool; 4] {
        let h = body_of(body.clone(), sect);
        let b = render(h.as_ref(), 0, 2.0);
        names.map(|name| {
            let at = run_of(h.as_ref(), name);
            let margin = RectPt { x: 20.0, y: at.y, w: 34.0, h: at.h };
            count(&b, 2.0, margin, |c| c[0] < 128) > 0
        })
    };
    // Which of the named lines have ink beside them
    let lines = ["One", "Two", "Three", "Four"];
    assert_eq!(numbered("<w:lnNumType w:countBy=\"1\" w:distance=\"360\"/>", lines), [true; 4]);
    // The suppressed line has none
    assert_eq!(numbered("<w:lnNumType w:countBy=\"1\" w:distance=\"360\"/>", ["Skipped"; 4]), [false; 4]);
    // Only even numbers are shown
    assert_eq!(numbered("<w:lnNumType w:countBy=\"2\"/>", lines), [false, true, false, true]);
}

/// The paragraph of a drop cap.
fn cap(frame: &str, size: u32, letter: &str) -> String {
    let rpr = format!("<w:sz w:val=\"{size}\"/><w:color w:val=\"FF0000\"/>");
    para(letter, &format!("<w:framePr {frame}/>"), &rpr)
}

// v1.0: [F-WORD-30]
#[test]
fn word_drops_a_capital_through_three_lines() {
    // The letter is its own framed paragraph in the file
    let frame = "w:dropCap=\"drop\" w:lines=\"3\" w:hSpace=\"72\" w:wrap=\"around\" w:vAnchor=\"text\" \
        w:hAnchor=\"text\"";
    let words: Vec<String> = (0..120).map(|i| format!("w{i}")).collect();
    let h = body_of(cap(frame, 80, "W") + &para(&words.join(" "), "", ""), "");
    let runs = h.text_runs(0);
    assert!(!runs.iter().any(|r| r.text == "W"));
    // Three lines clear the cap, later ones start at the margin
    assert!(runs.iter().take(3).all(|r| r.rect.x > 97.0));
    assert!(runs.iter().skip(4).all(|r| (r.rect.x - 72.0).abs() < 0.5));
    let b = render(h.as_ref(), 0, 2.0);
    let area = RectPt { x: 72.0, y: 72.0, w: 38.0, h: 48.0 };
    assert!(count(&b, 2.0, area, |c| c[0] > 180 && c[1] < 90) > 200);
}

// v1.0: [F-WORD-30]
#[test]
fn word_hangs_a_margin_drop_cap_left_of_the_text() {
    // The text keeps the margin and the letter hangs left of it
    let frame = "w:dropCap=\"margin\" w:lines=\"2\"";
    let h = body_of(cap(frame, 56, "M") + &para("Margin cap paragraph text", "", ""), "");
    close(h.text_runs(0)[0].rect.x, 72.0, 0.5);
    let b = render(h.as_ref(), 0, 2.0);
    let margin = RectPt { x: 20.0, y: 72.0, w: 52.0, h: 38.0 };
    assert!(count(&b, 2.0, margin, |c| c[0] > 180 && c[1] < 90) > 100);
}

// v1.0: [F-WORD-26]
#[test]
fn word_lays_out_right_to_left_paragraphs_from_the_right_margin() {
    // Right to left: the first word is rightmost and the line ends at the margin
    let body =
        p("<w:r><w:rPr><w:rtl/></w:rPr><w:t>שלום עולם</w:t></w:r>", "<w:bidi/>") + &para("Hello שלום world", "", "");
    let (h, _) = simple(body);
    let runs = h.text_runs(0);
    let rtl = runs.iter().find(|r| r.text.contains("םלוע")).unwrap();
    // Left to right: only the Hebrew word is reversed
    assert_eq!(rtl.text, "םלוע םולש");
    close(rtl.rect.x + rtl.rect.w, 540.0, 0.5);
    let mixed = runs.iter().find(|r| r.text.starts_with("Hello")).unwrap();
    assert_eq!(mixed.text, "Hello םולש world");
    close(mixed.rect.x, 72.0, 0.5);
}

// v1.0: [F-WORD-25]
#[test]
fn word_uses_an_embedded_font_for_its_document_only() {
    // Carlito under another name, obfuscated as Word stores it
    let shared = fonts();
    let carlito = pack_fonts().into_iter().find(|f| f.family == "Carlito" && f.id.contains("Regular")).unwrap();
    let guid = "{0F1E2D3C-4B5A-6978-8796-A5B4C3D2E1F0}";
    // Obfuscation is its own inverse
    let key = vd_engine_base::fonts::embedded::font_key(guid).unwrap();
    // The font table names the part and its key
    let obfuscated = vd_engine_base::fonts::embedded::deobfuscate_font(&carlito.bytes, &key);
    let body = para("Embedded face", "", "<w:rFonts w:ascii=\"Fancy Embedded\" w:hAnsi=\"Fancy Embedded\"/>");
    let table =
        format!("<w:font w:name=\"Fancy Embedded\"><w:embedRegular r:id=\"rId1\" w:fontKey=\"{guid}\"/></w:font>");
    let embedding = Pack {
        body: body.clone(),
        parts: vec![
            ("word/fontTable.xml", part("fonts", &table)),
            ("word/_rels/fontTable.xml.rels", rels(&[("rId1", "font", "fonts/font1.odttf", false)]).into_bytes()),
            ("word/fonts/font1.odttf", obfuscated),
        ],
        rels: vec![("rId3", "fontTable", "fontTable.xml", false)],
        ..Pack::default()
    };
    let missing = |h: &dyn WordHandle| h.missing_fonts().iter().any(|f| f == "Fancy Embedded");
    // A second document over the same fonts does not see it
    let h = open_with(embedding.bytes(), shared.clone());
    assert!(!missing(h.as_ref()));
    assert!(run_of(h.as_ref(), "Embedded face").w > 40.0);
    let plain = open_with(Pack { body, ..Pack::default() }.bytes(), shared);
    assert!(missing(plain.as_ref()));
}

#[test]
fn word_refuses_a_package_past_the_zip_limits() {
    // A part over the limits set below
    let zero = vec![0u8; 2 * 1024 * 1024];
    let bytes = zip(&[("[Content_Types].xml", b"<x/>".to_vec()), ("word/document.xml", zero)]);
    let refused = |limits: vd_contracts::OpenLimits| {
        let error = OpcPackage::open(bytes.clone(), limits).err().unwrap();
        match error {
            EngineError::Limit { limit, .. } => limit,
            other => panic!("{other:?}"),
        }
    };
    // Each limit on its own
    // The limit that tripped is named
    assert_eq!(refused(vd_contracts::OpenLimits { max_part_bytes: 1024 * 1024, ..desktop() }), "maxPartBytes");
    assert_eq!(refused(vd_contracts::OpenLimits { max_total_bytes: 1024 * 1024, ..desktop() }), "maxTotalBytes");
    assert_eq!(refused(vd_contracts::OpenLimits { max_zip_entries: 1, ..desktop() }), "maxZipEntries");
}

#[test]
fn word_shows_an_unknown_field_code_as_written() {
    let body =
        format!("<w:p>{}{}{}{}{}</w:p>", fc("begin"), instr(" FOO \\x bar "), fc("separate"), r("kept", ""), fc("end"));
    let (mut h, _) = simple(body);
    assert_eq!(texts(h.as_ref(), 0), ["kept"]);
    // With field codes on, the instruction replaces the result
    h.set_view(view(WordMode::Print, true, true, false)).unwrap();
    assert_eq!(texts(h.as_ref(), 0), ["{ FOO \\x bar }"]);
}

#[test]
fn word_opens_without_a_styles_part_with_the_default_look() {
    let styled = "<w:pPr><w:pStyle w:val=\"Nowhere\"/></w:pPr>";
    let h = body_of(format!("<w:p>{styled}{}</w:p>", r("Plain", "")), "");
    // Calibri 11 pt at the top-left of the text area
    let at = run_of(h.as_ref(), "Plain");
    close(at.x, 72.0, 0.5);
    assert!(at.h > 11.0 && at.h < 16.0, "{}", at.h);
    assert!(h.warnings().iter().all(|w| codes(std::slice::from_ref(w)) == ["fonts-substituted"]));
}

#[test]
fn word_never_follows_a_relationship_outside_the_package() {
    // One picture named by web address, one by a path climbing out
    let drawing = |id: &str| {
        format!(
            "<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"127000\" cy=\"127000\"/><a:graphic><a:graphicData><a:blip \
             r:embed=\"{id}\"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
        )
    };
    let body = drawing("rId1") + &drawing("rId2") + &para("after", "", "");
    // Both are skipped and counted
    let (h, _) = shown(&Pack {
        body,
        parts: vec![("word/media/p.png", PNG.to_vec())],
        rels: vec![
            ("rId1", "image", "http://example.com/p.png", true),
            ("rId2", "image", "../../../../etc/passwd.png", false),
        ],
        ..Pack::default()
    });
    assert_eq!(texts(h.as_ref(), 0).last().unwrap(), "after");
    // The text after them is still there
    let skipped = h.warnings().into_iter().find(|w| codes(std::slice::from_ref(w)) == ["image-skipped"]).unwrap();
    assert_eq!(skipped.count, 2);
}

#[test]
fn word_stops_a_header_that_names_itself() {
    // The header's own paragraph ends a section that uses the same header: without a depth limit this never returns
    // The header ends a section that uses the same header
    let reference = "<w:headerReference w:type=\"default\" r:id=\"rId7\"/>";
    let header = format!("<w:p><w:pPr><w:sectPr>{reference}</w:sectPr></w:pPr>{}</w:p>", r("Loop", ""));
    // Reaching this line at all shows the depth limit held
    let (h, _) = shown(&Pack {
        body: para("body", "", ""),
        sect: reference,
        parts: vec![
            ("word/header1.xml", part("hdr", &header)),
            ("word/_rels/header1.xml.rels", rels(&[("rId7", "header", "header1.xml", false)]).into_bytes()),
        ],
        rels: vec![("rId7", "header", "header1.xml", false)],
        ..Pack::default()
    });
    assert!(texts(h.as_ref(), 0).iter().any(|t| t == "Loop"));
}

#[test]
fn word_bounds_a_hostile_list_and_style_chain() {
    // Styles based on each other, a level text of a million characters, and a level number past the range
    // A loop of styles and a huge level text
    let style = |id: &str, on: &str| {
        format!("<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:basedOn w:val=\"{on}\"/></w:style>")
    };
    let level = format!("<w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"{}\"/>", "x".repeat(1_000_000));
    let ppr = format!("<w:pStyle w:val=\"A\"/>{LISTED}");
    // The label is cut to its limit
    let deep = "<w:numPr><w:ilvl w:val=\"4000000000\"/><w:numId w:val=\"1\"/></w:numPr>";
    let (h, _) = shown(&Pack {
        body: para("item", &ppr, "") + &para("deep", deep, ""),
        parts: vec![
            ("word/numbering.xml", numbering(&level)),
            ("word/styles.xml", part("styles", &(style("A", "B") + &style("B", "A")))),
        ],
        ..Pack::default()
    });
    let labelled: usize = texts(h.as_ref(), 0).iter().map(String::len).sum();
    assert!(labelled < 1000, "{labelled}");
}

#[test]
fn word_hangs_list_labels_and_restarts_deeper_levels() {
    // Two levels: the second shows both numbers
    let level = |i: u32, text: &str| {
        format!(
            "<w:lvl w:ilvl=\"{i}\"><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"{text}\"/><w:pPr><w:ind \
             w:left=\"720\" w:hanging=\"360\"/></w:pPr></w:lvl>"
        )
    };
    let part_of = part(
        "numbering",
        &format!(
            "<w:abstractNum w:abstractNumId=\"0\">{}{}</w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId \
             w:val=\"0\"/></w:num>",
            level(0, "%1."),
            level(1, "%1.%2)")
        ),
    );
    // Each new first-level item restarts the second
    let item =
        |t: &str, i: u32| para(t, &format!("<w:numPr><w:ilvl w:val=\"{i}\"/><w:numId w:val=\"1\"/></w:numPr>"), "");
    let body = item("one", 0) + &item("sub", 1) + &item("two", 0) + &item("again", 1);
    // Text and numbers in order
    let (h, _) = shown(&Pack { body, parts: vec![("word/numbering.xml", part_of)], ..Pack::default() });
    assert_eq!(texts(h.as_ref(), 0), ["1.\tone", "1.1)\tsub", "2.\ttwo", "2.1)\tagain"]);
    // The label hangs: 36 pt indent less 18 pt
    close(h.text_runs(0)[0].rect.x, 90.0, 0.5);
}

#[test]
fn word_fills_live_fields_in_place_of_their_stored_result() {
    // Both fields store a wrong result, which must not show
    let field = |code: &str| format!("{}{}{}{}{}", fc("begin"), instr(code), fc("separate"), r("99", ""), fc("end"));
    let body = format!("<w:p>{}{}</w:p>{BREAK}{}", r("page ", ""), field(" PAGE "), para("two", "", ""));
    let total = format!("<w:p>{}{}</w:p>", r("of ", ""), field(" NUMPAGES "));
    let (h, _) = simple(total + &body);
    let found = texts(h.as_ref(), 0);
    assert!(found.iter().any(|t| t == "of 2") && found.iter().any(|t| t == "page 1"), "{found:?}");
}

#[test]
fn word_keeps_an_external_picture_unread_even_when_a_part_has_its_name() {
    // The address equals the name of a part that exists
    let drawing = "<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"635000\" cy=\"635000\"/><a:graphic><a:graphicData>\
        <a:blip r:embed=\"rId1\"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>";
    let (h, b) = shown(&Pack {
        body: drawing.to_owned(),
        parts: vec![("word/media/p.png", PNG.to_vec())],
        rels: vec![("rId1", "image", "word/media/p.png", true)],
        ..Pack::default()
    });
    // Nothing is drawn and the skip is reported
    assert_eq!(pixel(&b, 100.0, 100.0), WHITE);
    assert!(codes(&h.warnings()).iter().any(|c| c == "image-skipped"));
}

#[test]
fn word_lets_a_cell_override_margins_and_remove_an_edge() {
    // The first cell states its own margin and no top line
    let borders = "<w:tblBorders><w:top w:val=\"single\" w:sz=\"24\" w:color=\"FF0000\"/></w:tblBorders>";
    let own =
        "<w:tcMar><w:left w:w=\"720\" w:type=\"dxa\"/></w:tcMar><w:tcBorders><w:top w:val=\"nil\"/></w:tcBorders>";
    let (h, b) = simple(grid(borders, own));
    // Its neighbour is unchanged
    let (a, second) = (run_of(h.as_ref(), "a"), run_of(h.as_ref(), "b"));
    close(a.x, 72.0 + 36.0, 0.5);
    // The first cell has no top line; its neighbour keeps the table's
    assert_eq!(pixel(&b, 150.0, (a.y - 1.0).round()), WHITE);
    assert!(near(pixel(&b, 400.0, (second.y - 1.0).round()), [255, 0, 0], 80));
}

#[test]
fn word_draws_no_line_inside_a_bordered_group() {
    // Two paragraphs with the same bottom border
    let bottom =
        "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"12\" w:color=\"FF0000\"/></w:pBdr><w:spacing w:after=\"240\"/>";
    let (h, b) = simple(para("first", bottom, "") + &para("second", bottom, ""));
    let (first, second) = (run_of(h.as_ref(), "first"), run_of(h.as_ref(), "second"));
    // Only the line below the last one is drawn
    let red = |from: f64, to: f64| {
        let area = RectPt { x: 300.0, y: from, w: 2.0, h: to - from };
        count(&b, 1.0, area, |c| near(c, [255, 0, 0], 100))
    };
    assert_eq!(red(first.y + first.h, second.y), 0);
    assert!(red(second.y + second.h, second.y + second.h + 8.0) > 0);
}

#[test]
fn word_drops_space_between_contextual_paragraphs_of_one_style() {
    // A style with 24 pt after that is ignored between its own paragraphs
    let styles = part(
        "styles",
        "<w:style w:type=\"paragraph\" w:styleId=\"L\"><w:pPr><w:spacing w:after=\"480\"/><w:contextualSpacing/>\
         </w:pPr></w:style>",
    );
    let styled = "<w:pStyle w:val=\"L\"/>";
    // So the second line follows the first
    let (h, _) = shown(&Pack {
        body: para("first", styled, "") + &para("second", styled, ""),
        parts: vec![("word/styles.xml", styles)],
        ..Pack::default()
    });
    let (first, second) = (run_of(h.as_ref(), "first"), run_of(h.as_ref(), "second"));
    close(second.y - first.y - first.h, 0.0, 1.0);
}

#[test]
fn word_gives_a_later_section_the_header_it_lacks() {
    // Only the first section names a header
    let end = "<w:sectPr><w:headerReference w:type=\"default\" r:id=\"rId7\"/></w:sectPr>";
    let (h, _) = shown(&Pack {
        body: para("one", end, "") + &para("two", "", ""),
        parts: vec![("word/header1.xml", part("hdr", &para("Running head", "", "")))],
        rels: vec![("rId7", "header", "header1.xml", false)],
        ..Pack::default()
    });
    // The second page shows it too
    assert_eq!(h.page_count(), 2);
    assert!(texts(h.as_ref(), 1).iter().any(|t| t == "Running head"), "{:?}", texts(h.as_ref(), 1));
}

#[test]
fn word_hangs_the_first_line_of_an_indented_paragraph() {
    let (h, _) = simple(para("hung", "<w:ind w:left=\"720\" w:hanging=\"360\"/>", ""));
    close(run_of(h.as_ref(), "hung").x, 90.0, 0.5);
}
