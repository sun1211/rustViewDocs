//! Minimal presentations built in memory, one master and one layout with no theme (`$SRC` `test/fixtures/slides.ts`).

use super::docx::{X, rels, zip};

/// PresentationML namespaces used by every slide part.
pub const P_NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
    xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
    xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
/// EMU per point.
pub const EMU: i64 = 12_700;

/// One slide: its shape tree, timing and transition XML, extra relationships and parts.
#[derive(Default, Clone)]
pub struct Slide {
    pub tree: String,
    pub timing: String,
    pub transition: String,
    pub rels: Vec<(&'static str, &'static str, &'static str)>,
    pub parts: Vec<(&'static str, Vec<u8>)>,
}

pub fn slide(tree: impl Into<String>) -> Slide {
    Slide { tree: tree.into(), ..Slide::default() }
}

/// A filled rectangle; the geometry is in points.
pub fn rect(id: u32, x: i64, y: i64, w: i64, h: i64, color: &str) -> String {
    // Geometry is stored in EMU
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"S{id}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm>\
         <a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"/><a:solidFill>\
         <a:srgbClr val=\"{color}\"/></a:solidFill></p:spPr></p:sp>",
        // Offset, then extent
        x * EMU,
        y * EMU,
        w * EMU,
        h * EMU
    )
}

/// Main-sequence timing with one click group holding the given effect.
pub fn click_timing(effect: &str) -> String {
    // Root, main sequence, click group, time offset
    format!(
        "<p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\" nodeType=\"tmRoot\"><p:childTnLst>\
         <p:seq concurrent=\"1\" nextAc=\"seek\"><p:cTn id=\"2\" dur=\"indefinite\" nodeType=\"mainSeq\"><p:childTnLst>\
         <p:par><p:cTn id=\"3\" fill=\"hold\"><p:stCondLst><p:cond delay=\"indefinite\"/></p:stCondLst><p:childTnLst>\
         <p:par><p:cTn id=\"4\" fill=\"hold\"><p:stCondLst><p:cond delay=\"0\"/></p:stCondLst><p:childTnLst>\
         // The effect sits in the innermost list
         <p:par>{effect}</p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn>\
         </p:seq></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>"
    )
}

/// An effect targeting a shape; `inner` holds extra behaviours.
pub fn effect(spid: u32, class: &str, preset: u32, subtype: u32, dur: u32, inner: &str) -> String {
    // The set behaviour carries the duration and the target
    format!(
        "<p:cTn id=\"5\" presetID=\"{preset}\" presetClass=\"{class}\" presetSubtype=\"{subtype}\" fill=\"hold\" \
         nodeType=\"clickEffect\"><p:stCondLst><p:cond delay=\"0\"/></p:stCondLst><p:childTnLst>{inner}<p:set>\
         <p:cBhvr><p:cTn id=\"6\" dur=\"{dur}\"/><p:tgtEl><p:spTgt spid=\"{spid}\"/></p:tgtEl></p:cBhvr></p:set>\
         </p:childTnLst></p:cTn>"
    )
}

/// A 4:3 deck (720 × 540 pt) with white slides.
pub fn pptx(slides: &[Slide]) -> Vec<u8> {
    let xml = |body: String| format!("{X}{body}").into_bytes();
    let tag = |name: &str, body: &str| xml(format!("<p:{name} {P_NS}>{body}</p:{name}>"));
    // One slide id and relationship per slide
    let ids: String =
        (0..slides.len()).map(|i| format!("<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 256 + i, i + 2)).collect();
    let targets: Vec<(String, String)> =
        (0..slides.len()).map(|i| (format!("rId{}", i + 2), format!("slides/slide{}.xml", i + 1))).collect();
    let mut of_deck = vec![("rId1", "slideMaster", "slideMasters/slideMaster1.xml", false)];
    of_deck.extend(targets.iter().map(|(id, target)| (id.as_str(), "slide", target.as_str(), false)));
    // Master and layout carry no shapes, so only the slide's own tree is drawn
    let clr_map = "<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" \
        accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" \
        folHlink=\"folHlink\"/>";
    // Package skeleton: types, presentation, one master, one layout
    let types = "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"xml\" ContentType=\"application/xml\"/></Types>";
    let presentation = format!(
        "<p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>\
         <p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx=\"9144000\" cy=\"6858000\"/>"
    );
    // A part with a single relationship
    let one = |id, kind, target| rels(&[(id, kind, target, false)]).into_bytes();
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".into(), xml(types.into())),
        ("_rels/.rels".into(), one("rId1", "officeDocument", "ppt/presentation.xml")),
        ("ppt/presentation.xml".into(), tag("presentation", &presentation)),
        ("ppt/_rels/presentation.xml.rels".into(), rels(&of_deck).into_bytes()),
        (
            "ppt/slideMasters/slideMaster1.xml".into(),
            tag("sldMaster", &format!("<p:cSld><p:spTree/></p:cSld>{clr_map}")),
        ),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels".into(),
            one("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
        ),
        ("ppt/slideLayouts/slideLayout1.xml".into(), tag("sldLayout", "<p:cSld><p:spTree/></p:cSld>")),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels".into(),
            one("rId1", "slideMaster", "../slideMasters/slideMaster1.xml"),
        ),
    ];
    // Each slide: white background, the tree, timing and transition, its relationships and parts
    for (i, s) in slides.iter().enumerate() {
        let body = format!(
            "<p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill></p:bgPr></p:bg>\
             <p:spTree>{}</p:spTree></p:cSld>{}{}",
            s.tree, s.timing, s.transition
        );
        files.push((format!("ppt/slides/slide{}.xml", i + 1), tag("sld", &body)));
        let mut of_slide = vec![("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml", false)];
        of_slide.extend(s.rels.iter().map(|&(id, kind, target)| (id, kind, target, false)));
        files.push((format!("ppt/slides/_rels/slide{}.xml.rels", i + 1), rels(&of_slide).into_bytes()));
        // A part two slides share is stored once
        for (name, data) in &s.parts {
            if !files.iter().any(|(n, _)| n == name) {
                files.push(((*name).to_owned(), data.clone()));
            }
        }
    }
    // The ZIP helper borrows names
    let parts: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, d)| (n.as_str(), d.clone())).collect();
    zip(&parts)
}
