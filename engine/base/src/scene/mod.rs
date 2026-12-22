//! The engine's vector display list for Word pages and slides, in points (`$SRC` `scene/scene.ts`). It is
//! rasterised inside the engine and never crosses the `DocumentEngine` contract.

mod offset;
mod paper;
mod render;
mod tint;

pub(crate) use offset::{number_len, tokens};
pub use offset::{offset_item, scale_path, translate_path, turn_item, turn_point};
pub use paper::{map_color, paper_colors};
pub use render::{DEFAULT_PICTURE_BYTES, ImageCache, RenderError, RenderOptions, rasterise_scene};
pub use tint::{recolor, tint_item};

use std::sync::Arc;
pub use vd_contracts::FontFile;
use vd_contracts::{Bitmap, DrawItem};

/// The font a text item asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct FontSpec {
    pub family: String,
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GradientStop {
    /// 0..1 along the gradient.
    pub pos: f64,
    pub color: String,
}

/// A linear gradient; `angle` in degrees, 0 = left to right.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub angle: f64,
    pub stops: Vec<GradientStop>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Color(String),
    Gradient(Gradient),
}

/// Word's `w:u` kinds reduced to the shapes that look different.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UnderlineStyle {
    #[default]
    Single,
    Words,
    Double,
    Thick,
    Dotted,
    Dashed,
    Wavy,
}

/// An outer shadow: offset and blur in points; colour may carry alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    pub dx: f64,
    pub dy: f64,
    pub blur: f64,
    pub color: String,
}

/// A soft halo of `radius` points around the silhouette.
#[derive(Clone, Debug, PartialEq)]
pub struct Glow {
    pub radius: f64,
    pub color: String,
}

/// The item mirrored below itself, `dist` points away, fading from `start_a` to `end_a` over `end_pos` of its height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reflection {
    pub blur: f64,
    pub start_a: f64,
    pub end_a: f64,
    pub end_pos: f64,
    pub dist: f64,
    pub scale: f64,
}

/// A rectangle in scene points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxPt {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Source crop as fractions of the image.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Crop {
    pub l: f64,
    pub t: f64,
    pub r: f64,
    pub b: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RectItem {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub fill: Option<Paint>,
    pub stroke: Option<String>,
    pub stroke_width: Option<f64>,
    pub radius: Option<f64>,
    pub dash: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineItem {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub color: String,
    pub width: f64,
    pub dash: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathItem {
    /// SVG path data.
    pub d: String,
    pub fill: Option<Paint>,
    pub stroke: Option<String>,
    pub stroke_width: Option<f64>,
    pub dash: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextItem {
    pub x: f64,
    pub y: f64,
    pub text: String,
    pub font: FontSpec,
    pub color: String,
    pub width: f64,
    pub underline: bool,
    pub strike: bool,
    pub anchor: Option<Anchor>,
    /// Horizontal stretch of the glyphs about the start point (fitted watermarks).
    pub stretch: Option<f64>,
    /// Extra space after each glyph, in points before the stretch.
    pub tracking: Option<f64>,
    pub underline_style: Option<UnderlineStyle>,
    pub underline_color: Option<String>,
    /// Degrees clockwise about `origin`.
    pub rotate: Option<f64>,
    pub origin: Option<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageItem {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub mime: String,
    pub bytes: Arc<[u8]>,
    pub crop: Option<Crop>,
    pub flip_h: bool,
    pub flip_v: bool,
    /// 0..1; `None` is opaque.
    pub alpha: Option<f64>,
    /// Already decoded pixels (metafile bitmaps), used instead of `bytes`.
    pub pixels: Option<Bitmap>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ItemKind {
    Rect(RectItem),
    Line(LineItem),
    Path(PathItem),
    Text(TextItem),
    Image(ImageItem),
}

/// One display-list item. `shape` groups items for per-shape animation state.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneItem {
    pub kind: ItemKind,
    pub shape: Option<u32>,
    pub shadow: Option<Shadow>,
    pub glow: Option<Glow>,
    /// Drawn only inside this box.
    pub clip: Option<BoxPt>,
    /// The item fades out over this many points inside its outline.
    pub soft_edge: Option<f64>,
    pub reflection: Option<Reflection>,
}

impl From<ItemKind> for SceneItem {
    fn from(kind: ItemKind) -> Self {
        Self { kind, shape: None, shadow: None, glow: None, clip: None, soft_edge: None, reflection: None }
    }
}

/// A chart primitive as a scene item. Its `xf` is dropped: `$SRC`'s scene painter never reads it.
impl From<&DrawItem> for SceneItem {
    fn from(item: &DrawItem) -> Self {
        // A chart colour string is a plain paint; charts have no gradients here
        // Each arm copies the primitive field by field, so a new field fails to compile
        // Fields a chart cannot express stay at their defaults
        let paint = |c: &Option<String>| c.clone().map(Paint::Color);
        let kind = match item {
            // Boxes
            DrawItem::Rect { x, y, w, h, fill, stroke, stroke_width, radius, dash, .. } => ItemKind::Rect(RectItem {
                x: *x,
                y: *y,
                w: *w,
                h: *h,
                fill: paint(fill),
                stroke: stroke.clone(),
                stroke_width: *stroke_width,
                radius: *radius,
                dash: *dash,
            }),
            // Straight lines
            DrawItem::Line { x1, y1, x2, y2, color, width, dash } => ItemKind::Line(LineItem {
                x1: *x1,
                y1: *y1,
                x2: *x2,
                y2: *y2,
                color: color.clone(),
                width: *width,
                dash: *dash,
            }),
            // SVG path data is kept as text and parsed by the rasteriser
            DrawItem::Path { d, fill, stroke, stroke_width, dash, .. } => ItemKind::Path(PathItem {
                d: d.clone(),
                fill: paint(fill),
                stroke: stroke.clone(),
                stroke_width: *stroke_width,
                dash: *dash,
            }),
            // Text keeps its anchor; underline, stretch and rotation are Word and slide features
            DrawItem::Text { x, y, text, font, color, width, anchor } => ItemKind::Text(TextItem {
                x: *x,
                y: *y,
                text: text.clone(),
                font: FontSpec { family: font.family.clone(), size: font.size, bold: font.bold, italic: font.italic },
                color: color.clone(),
                width: *width,
                underline: false,
                strike: false,
                anchor: Some(match anchor {
                    vd_contracts::TextAnchor::Start => Anchor::Start,
                    vd_contracts::TextAnchor::Middle => Anchor::Middle,
                    vd_contracts::TextAnchor::End => Anchor::End,
                }),
                stretch: None,
                tracking: None,
                underline_style: None,
                underline_color: None,
                rotate: None,
                origin: None,
            }),
            // Pictures keep their encoded bytes; decoding happens when drawn
            DrawItem::Image { x, y, w, h, mime, bytes, crop, .. } => ItemKind::Image(ImageItem {
                x: *x,
                y: *y,
                w: *w,
                h: *h,
                mime: mime.clone(),
                bytes: bytes.clone(),
                crop: crop.map(|c| Crop { l: c.l, t: c.t, r: c.r, b: c.b }),
                flip_h: false,
                flip_v: false,
                alpha: None,
                pixels: None,
            }),
        };
        kind.into()
    }
}

/// A page or slide.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub width: f64,
    pub height: f64,
    pub background: Option<String>,
    pub items: Vec<SceneItem>,
}

/// The kinds of patterned reveal used by entrance and exit effects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskKind {
    Box,
    Circle,
    Diamond,
    Plus,
    Split,
    Wheel,
    Wedge,
    Blinds,
    Checker,
    Bars,
    Dissolve,
}

/// A reveal evaluated in the shape's own space (u, v in 0..1); `inward` closes from the outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeMask {
    pub kind: MaskKind,
    /// Revealed fraction 0..1.
    pub frac: f64,
    pub inward: bool,
    pub vertical: bool,
    pub spokes: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TintOp {
    To,
    Gray,
    Invert,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TintParts {
    Fill,
    Line,
    Text,
    All,
}

/// A colour emphasis: mixed by `f` towards `color`, grey or the complement.
#[derive(Clone, Debug, PartialEq)]
pub struct Tint {
    pub op: TintOp,
    pub color: Option<String>,
    pub f: f64,
    pub parts: TintParts,
}

/// Per-shape animation state applied while rasterising.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeState {
    pub visible: bool,
    pub opacity: f64,
    /// Offset in points.
    pub dx: f64,
    pub dy: f64,
    /// Scale about the box centre.
    pub sx: f64,
    pub sy: f64,
    /// Degrees clockwise about the box centre.
    pub rotate: f64,
    /// Visible part as fractions of the box: left, top, right, bottom.
    pub clip: Option<[f64; 4]>,
    pub mask: Option<ShapeMask>,
    /// The whole shape's box; `None` is the item's own box.
    pub shape_box: Option<BoxPt>,
    pub tints: Vec<Tint>,
}
