//! The cases of `$SRC` about its SVG writer, `packages/core/src/features/draw/svg.ts`.

use std::sync::Arc;
use vd_contracts::{DrawFont, DrawItem, DrawXform, Drawing, TextAnchor};
use vd_grid_view::draw::safe_drawing;

fn image(mime: &str, bytes: &[u8]) -> DrawItem {
    let bytes: Arc<[u8]> = Arc::from(bytes);
    DrawItem::Image { x: 0.0, y: 0.0, w: 1.0, h: 1.0, mime: mime.into(), bytes, crop: None, xf: None }
}

#[test]
fn f_sheet_07_chart_drawings_become_safe_svg() {
    // Ported: packages/core/test/features/misc-features.test.ts "[F-SHEET-07] chart drawings become safe SVG"
    // There is no SVG text here (card item 3), so "not in the markup" is "not in any primitive"; the base64 check of
    // `$SRC` became: picture bytes reach the painter unchanged
    let font = DrawFont { family: "a\"b".into(), size: 10.0, bold: false, italic: false };
    let hostile_text = DrawItem::Text {
        x: 0.0,
        y: 0.0,
        text: "<script>&".into(),
        font,
        color: "\"/><script>".into(),
        width: 5.0,
        anchor: TextAnchor::Start,
    };
    let hostile_path = DrawItem::Path {
        d: "M0 0 L1 1\" onload=\"x".into(),
        fill: Some("#fff".into()),
        stroke: None,
        stroke_width: None,
        dash: false,
        xf: None,
    };
    let items = vec![hostile_text, hostile_path, image("text/html", &[0, 0, 0]), image("image/png", b"hi!?")];
    let safe = safe_drawing(&Drawing { width: 10.0, height: 10.0, items });
    // The hostile path and the non-raster picture are gone; the text stays as literal glyphs with a plain colour
    let clean_font = DrawFont { family: "ab".into(), size: 10.0, bold: false, italic: false };
    let text = DrawItem::Text {
        x: 0.0,
        y: 0.0,
        text: "<script>&".into(),
        font: clean_font,
        color: "#000".into(),
        width: 5.0,
        anchor: TextAnchor::Start,
    };
    assert_eq!(safe.items, [text, image("image/png", b"hi!?")]);
}

#[test]
fn f_sheet_07_the_svg_writer_applies_flips_and_rotation_to_paths() {
    // Ported: packages/engine-ts/test/sheet-shapes.test.ts "sheet shapes > [F-SHEET-07] the SVG writer applies flips and rotation to paths"
    // There is no SVG text here, so "in the transform" is "in the primitive": the painter gets the flip, the rotation,
    // their centre and the dashes. That the flip comes first is the contract of `DrawXform`, which the painter keeps
    let path = |xf| DrawItem::Path {
        d: "M0 0 L10 10".into(),
        fill: None,
        stroke: Some("#000000".into()),
        stroke_width: Some(1.0),
        dash: true,
        xf,
    };
    let turned = Some(DrawXform { rot: 90.0, cx: 5.0, cy: 5.0, flip_h: true, flip_v: false });
    let flipped = Some(DrawXform { rot: 0.0, cx: 5.0, cy: 5.0, flip_h: false, flip_v: true });
    // One that does nothing is left out, as the writer wrote no transform for it
    let idle = Some(DrawXform { rot: 0.0, cx: 5.0, cy: 5.0, flip_h: false, flip_v: false });
    let items = vec![path(turned), path(flipped), path(idle)];
    let safe = safe_drawing(&Drawing { width: 50.0, height: 50.0, items });
    assert_eq!(safe.items, [path(turned), path(flipped), path(None)]);
}
