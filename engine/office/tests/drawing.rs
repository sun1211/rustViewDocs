//! Slide geometry, fills and outlines (F-SLIDES-04, F-SLIDES-05; `$SRC` `test/slides-extra.test.ts` 1 and 2), and
//! what the recorded parity cases cannot reach: placeholders, media and limits.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use vd_contracts::{MediaKind, WarningCode};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_base::package::xml::{XNode, XmlLimits, parse_xml};
use vd_engine_base::scene::{Gradient, GradientStop, ItemKind};
use vd_engine_office::drawing::{
    DrawContext, Fill, FillCrop, GroupMap, MAX_DRAWN_ITEMS, Placement, Theme, fill_of, is_ellipse, is_line, is_round,
    line_of, poly_path, polygon, polygon_names,
};
use vd_formats::{LimitsProfile, limits_for};

fn xml(source: &str) -> XNode {
    parse_xml(source, XmlLimits::default()).unwrap()
}

/// Default theme, for scheme colour lookups.
fn theme() -> Theme {
    Theme::parse(None, None)
}

fn closed(d: &str) -> bool {
    // A move, straight segments, and a close
    let body = d.strip_prefix('M').and_then(|d| d.strip_suffix(" Z"));
    body.is_some_and(|b| b.split('L').count() >= 3 && b.chars().all(|c| c.is_ascii_digit() || " .-L".contains(c)))
}

// v1.0: [F-SLIDES-04]
#[test]
fn drawing_provides_a_broad_set_of_preset_shapes_as_closed_polygons() {
    // At least 60 presets
    assert!(polygon_names().count() >= 60);
    let turned = Placement { w: 10.0, h: 10.0, rot: 90.0, ..Placement::default() };
    assert!(closed(&poly_path(polygon("triangle").unwrap(), &turned)));
    // Every preset closes its path, in any position
    for name in polygon_names() {
        let at = Placement { x: 3.0, y: 4.0, w: 30.0, h: 20.0, rot: 33.0, flip_h: true, flip_v: true };
        assert!(closed(&poly_path(polygon(name).unwrap(), &at)), "{name}");
        // A polygon preset is not also drawn another way
        assert!(!is_line(name) && !is_ellipse(name) && !is_round(name), "{name}");
    }
}

// v1.0: [F-SLIDES-05]
#[test]
fn drawing_reads_linear_gradients_picture_fills_and_arrowheads() {
    let t = theme();
    let gradient = xml(
        r#"<spPr><gradFill><gsLst><gs pos="0"><srgbClr val="FF0000"/></gs><gs pos="100000"><schemeClr val="accent1"/></gs></gsLst><lin ang="5400000"/></gradFill></spPr>"#,
    );
    let stop = |pos: f64, color: &str| GradientStop { pos, color: color.to_owned() };
    let expected = Gradient { angle: 90.0, stops: vec![stop(0.0, "#ff0000"), stop(1.0, "#4472c4")] };
    assert_eq!(fill_of(Some(&gradient), &t, None), Some(Fill::Gradient(expected)));
    // A picture fill with a crop
    let picture = xml(r#"<spPr><blipFill><blip r:embed="rId3"/><srcRect l="10000"/></blipFill></spPr>"#);
    let crop = Some(FillCrop { l: 0.1, ..FillCrop::default() });
    assert_eq!(fill_of(Some(&picture), &t, None), Some(Fill::Picture { rid: "rId3".to_owned(), crop }));
    // A dashed line with an arrowhead
    let line = xml(
        r#"<spPr><ln w="25400"><solidFill><srgbClr val="000000"/></solidFill><prstDash val="dash"/><tailEnd type="triangle"/></ln></spPr>"#,
    );
    let spec = line_of(Some(&line), &t, None).unwrap();
    assert!((spec.width - 2.0).abs() < 1e-12 && spec.dash && spec.tail.as_deref() == Some("triangle"));
}

// ---- a context built by hand, as the Slides reader will build it ----

/// A stored ZIP of the parts a shape reads.
fn package(parts: &[(&str, &[u8])]) -> OpcPackage {
    let (mut zip, mut directory) = (Vec::new(), Vec::new());
    for (name, data) in parts {
        let offset = u32::try_from(zip.len()).unwrap();
        let size = u32::try_from(data.len()).unwrap().to_le_bytes();
        let length = u16::try_from(name.len()).unwrap().to_le_bytes();
        // Local header: signature, then version, flags, method, time and checksum left at zero
        zip.extend_from_slice(&[0x50, 0x4b, 3, 4]);
        zip.extend_from_slice(&[0; 14]);
        zip.extend_from_slice(&[size, size].concat());
        zip.extend_from_slice(&length);
        zip.extend_from_slice(&[0; 2]);
        zip.extend_from_slice(name.as_bytes());
        zip.extend_from_slice(data);
        // Its directory entry
        directory.extend_from_slice(&[0x50, 0x4b, 1, 2]);
        directory.extend_from_slice(&[0; 16]);
        directory.extend_from_slice(&[size, size].concat());
        directory.extend_from_slice(&length);
        directory.extend_from_slice(&[0; 12]);
        directory.extend_from_slice(&offset.to_le_bytes());
        directory.extend_from_slice(name.as_bytes());
    }
    // Then the directory and the record that points at it
    let count = u16::try_from(parts.len()).unwrap().to_le_bytes();
    let at = u32::try_from(zip.len()).unwrap().to_le_bytes();
    let size = u32::try_from(directory.len()).unwrap().to_le_bytes();
    zip.extend(directory);
    // End of directory
    zip.extend_from_slice(&[0x50, 0x4b, 5, 6, 0, 0, 0, 0]);
    zip.extend_from_slice(&[count, count].concat());
    zip.extend_from_slice(&[size, at].concat());
    zip.extend_from_slice(&[0; 2]);
    OpcPackage::open(zip, limits_for(LimitsProfile::Desktop)).unwrap()
}

const RELS: &[u8] = br#"<Relationships><Relationship Id="v" Type="x/video" Target="../media/v.mp4"/><Relationship Id="i" Type="x/image" Target="../media/a.png"/></Relationships>"#;

fn slide_package() -> OpcPackage {
    // One video and one picture, with the slide relationships
    package(&[
        ("ppt/slides/_rels/slide1.xml.rels", RELS),
        ("ppt/media/v.mp4", &[1, 2, 3, 4]),
        ("ppt/media/a.png", &[5]),
    ])
}

const BOX: &str = r#"<xfrm><off x="127000" y="254000"/><ext cx="1270000" cy="635000"/></xfrm>"#;

#[test]
fn drawing_takes_position_fill_and_text_style_from_the_placeholder() {
    let (mut pkg, theme, fonts) = (slide_package(), theme(), FontDb::new());
    let layout = xml(&format!(
        r#"<sp><nvSpPr><nvPr><ph type="title"/></nvPr></nvSpPr><spPr>{BOX}<solidFill><srgbClr val="00FF00"/></solidFill></spPr><txBody><lstStyle><lvl1pPr><defRPr sz="3200"/></lvl1pPr></lstStyle></txBody></sp>"#
    ));
    // The slide's title states neither a place, a fill nor a size
    let tree = xml(
        r#"<spTree><sp><nvSpPr><cNvPr id="7" name="Title 1"/><nvPr><ph type="ctrTitle"/></nvPr></nvSpPr><spPr/><txBody><p><r><t>Hello</t></r></p></txBody></sp></spTree>"#,
    );
    let mut c = DrawContext::new(&mut pkg, "ppt/slides/slide1.xml", &theme, &fonts);
    c.layout_ph = vec![&layout];
    // A centred title matches the layout title
    c.draw_tree(Some(&tree), GroupMap::IDENTITY, 0).unwrap();
    let ItemKind::Rect(rect) = &c.out.items[0].kind else { panic!("{:?}", c.out.items) };
    assert_eq!((rect.x, rect.y, rect.w, rect.h), (10.0, 20.0, 100.0, 50.0));
    let ItemKind::Text(text) = &c.out.items[1].kind else { panic!("{:?}", c.out.items) };
    assert!((text.font.size - 32.0).abs() < 1e-12);
    // The shape is tagged, hit testable and named
    assert!(c.out.items.iter().all(|i| i.shape == Some(7)));
    let shape = &c.out.shapes[0];
    assert_eq!((shape.shape_id, shape.name.as_deref(), shape.text.as_deref()), (7, Some("Title 1"), Some("Hello")));
}

#[test]
fn drawing_matches_the_placeholder_with_the_same_index_before_the_same_type() {
    let (mut pkg, theme, fonts) = (slide_package(), theme(), FontDb::new());
    let entry = |idx: &str, y: u32| {
        xml(&format!(
            r#"<sp><nvSpPr><nvPr><ph type="body"{idx}/></nvPr></nvSpPr><spPr><xfrm><off x="0" y="{y}"/><ext cx="127000" cy="127000"/></xfrm></spPr></sp>"#
        ))
    };
    // A body without an index would also do by type, and it comes first
    let (first, second) = (entry("", 127_000), entry(r#" idx="2""#, 254_000));
    let tree = xml(
        r#"<spTree><sp><nvSpPr><cNvPr id="4"/><nvPr><ph type="body" idx="2"/></nvPr></nvSpPr><spPr><solidFill><srgbClr val="000000"/></solidFill></spPr></sp></spTree>"#,
    );
    let mut c = DrawContext::new(&mut pkg, "ppt/slides/slide1.xml", &theme, &fonts);
    c.layout_ph = vec![&first, &second];
    c.draw_tree(Some(&tree), GroupMap::IDENTITY, 0).unwrap();
    // The second entry is at 254000 EMU, which is 20 points
    assert_eq!(c.out.shapes[0].rect.y, 20.0);
}

#[test]
fn drawing_hands_media_to_the_player_only_within_the_limit() {
    let tree = xml(&format!(
        r#"<spTree><pic><nvPicPr><cNvPr id="3"/><nvPr><videoFile r:link="v"/></nvPr></nvPicPr><blipFill><blip r:embed="i"/></blipFill><spPr>{BOX}</spPr></pic></spTree>"#
    ));
    // At the size of the part, and one byte below it
    for (limit, expected) in [(4, 1), (3, 0)] {
        let (mut pkg, theme, fonts) = (slide_package(), theme(), FontDb::new());
        let mut c = DrawContext::new(&mut pkg, "ppt/slides/slide1.xml", &theme, &fonts);
        c.slide_index = 2;
        c.max_media_bytes = limit;
        c.draw_tree(Some(&tree), GroupMap::IDENTITY, 0).unwrap();
        assert_eq!(c.out.media.len(), expected, "limit {limit}");
        // The poster is drawn either way
        assert!(matches!(c.out.items[0].kind, ItemKind::Image(_)));
        if let Some(media) = c.out.media.first() {
            assert_eq!((media.id.as_str(), media.kind, media.mime.as_str()), ("2:3", MediaKind::Video, "video/mp4"));
        }
    }
}

#[test]
fn drawing_labels_what_it_cannot_show_and_stops_at_the_item_limit() {
    let (mut pkg, theme, fonts) = (slide_package(), theme(), FontDb::new());
    // A graphic frame with nothing known inside
    let object = xml(&format!("<spTree><graphicFrame>{BOX}<graphic><graphicData/></graphic></graphicFrame></spTree>"));
    let mut c = DrawContext::new(&mut pkg, "ppt/slides/slide1.xml", &theme, &fonts);
    c.draw_tree(Some(&object), GroupMap::IDENTITY, 0).unwrap();
    assert_eq!(c.out.warnings, [(WarningCode::ObjectNotDrawn, 1)]);
    // More shapes than a drawing may hold
    let shape = format!("<sp><spPr>{BOX}<solidFill><srgbClr val=\"000000\"/></solidFill></spPr></sp>");
    let many = xml(&format!("<spTree>{}</spTree>", shape.repeat(MAX_DRAWN_ITEMS + 5)));
    let mut c = DrawContext::new(&mut pkg, "ppt/slides/slide1.xml", &theme, &fonts);
    c.draw_tree(Some(&many), GroupMap::IDENTITY, 0).unwrap();
    assert_eq!(c.out.items.len(), MAX_DRAWN_ITEMS);
}

#[test]
fn drawing_stops_at_groups_nested_too_deep() {
    let (mut pkg, theme, fonts) = (slide_package(), theme(), FontDb::new());
    // The tree itself is level zero
    let shape = format!("<sp><spPr>{BOX}<solidFill><srgbClr val=\"000000\"/></solidFill></spPr></sp>");
    // The last level drawn, and one past it
    for (depth, expected) in [(32, 1), (33, 0)] {
        let tree = xml(&format!("<spTree>{}{shape}{}</spTree>", "<grpSp>".repeat(depth), "</grpSp>".repeat(depth)));
        let mut c = DrawContext::new(&mut pkg, "ppt/slides/slide1.xml", &theme, &fonts);
        c.draw_tree(Some(&tree), GroupMap::IDENTITY, 0).unwrap();
        assert_eq!(c.out.items.len(), expected, "depth {depth}");
    }
}
