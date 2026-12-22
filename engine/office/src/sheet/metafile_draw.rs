//! Windows metafile pictures of a worksheet as drawing primitives (`$SRC` `sheet/metafile-draw.ts`): the apps cannot
//! decode EMF and WMF, so the engine draws them like charts.

use vd_contracts::{DrawFont, DrawItem, TextAnchor};
use vd_engine_base::image::{encode_png, is_metafile, metafile_items, parse_metafile};
use vd_engine_base::scene::{Anchor, BoxPt, ItemKind, Paint};

use super::geometry::Rect;

/// Largest embedded bitmap encoded again; a bigger one is left out.
const MAX_BITMAP_PIXELS: u64 = 4_000_000;

#[must_use]
pub fn is_metafile_mime(mime: &str) -> bool {
    matches!(mime, "image/x-emf" | "image/x-wmf")
}

/// One item of the picture; `None` for what a drawing cannot hold.
fn primitive(item: ItemKind) -> Option<DrawItem> {
    match item {
        ItemKind::Path(p) => Some(DrawItem::Path {
            d: p.d,
            // Metafiles have no gradients
            fill: p.fill.and_then(|f| if let Paint::Color(c) = f { Some(c) } else { None }),
            stroke_width: p.stroke.as_ref().map(|_| p.stroke_width.unwrap_or(1.0)),
            stroke: p.stroke,
            dash: false,
            xf: None,
        }),
        // Turned text keeps its place and is drawn upright: text primitives have no turn
        ItemKind::Text(t) => Some(DrawItem::Text {
            x: t.x,
            y: t.y,
            text: t.text,
            font: DrawFont { family: t.font.family, size: t.font.size, bold: t.font.bold, italic: t.font.italic },
            color: t.color,
            width: t.width,
            anchor: match t.anchor {
                Some(Anchor::Middle) => TextAnchor::Middle,
                Some(Anchor::End) => TextAnchor::End,
                _ => TextAnchor::Start,
            },
        }),
        // Decoded pixels become a PNG
        ItemKind::Image(i) => {
            let small =
                |p: &vd_contracts::Bitmap| u64::from(p.width).saturating_mul(p.height.into()) <= MAX_BITMAP_PIXELS;
            let bytes = encode_png(&i.pixels.filter(small)?).into();
            let mime = "image/png".to_owned();
            Some(DrawItem::Image { x: i.x, y: i.y, w: i.w, h: i.h, mime, bytes, crop: None, xf: None })
        }
        // Rectangles and lines do not occur: a metafile gives paths
        _ => None,
    }
}

/// A metafile stretched into a box; `None` when the bytes are no readable metafile.
#[must_use]
pub fn metafile_primitives(bytes: &[u8], at: Rect) -> Option<Vec<DrawItem>> {
    let picture = is_metafile(bytes).then(|| parse_metafile(bytes)).flatten()?;
    let items = metafile_items(&picture, BoxPt { x: at.x, y: at.y, w: at.w, h: at.h });
    Some(items.into_iter().filter_map(|item| primitive(item.kind)).collect())
}
