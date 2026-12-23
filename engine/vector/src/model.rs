//! The read model of a `VectorCraft` document: exactly what the viewer draws, built by total readers over parsed JSON.
//! A wrong-typed or missing field takes its default and never fails; only a document without the required structure is
//! rejected. Colours are converted to display sRGB while reading.
// Ported: $SRC packages/engine-ts/src/vector/model.ts
// Engine: $VECTORCRAFT doc (Document, Node, NodeKind, Appearance, Artboard), geom::path, color

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use indexmap::IndexSet;
use vd_engine_pdf::display::BlendMode;
use vd_engine_pdf::geometry::Matrix;

use crate::color::Rgb01;
use crate::json::Json;

/// Largest nodes one document may hold.
pub const MAX_NODES: u32 = 200_000;
/// Deepest nesting of containers.
pub const MAX_DEPTH: u32 = 64;
/// Most anchors in one document.
pub const MAX_ANCHORS: u32 = 2_000_000;
/// Most artboards.
pub const MAX_ARTBOARDS: usize = 1_000;
/// Longest artboard side in points.
pub const MAX_ARTBOARD_SIDE: f64 = 200_000.0;
/// Most patches per side of a mesh.
pub const MAX_MESH_SIDE: f64 = 64.0;

/// A box [x0, y0, x1, y1].
pub type BoxPt = [f64; 4];

/// One anchor: the point and its two handles (a handle equal to the point means "none").
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VAnchor {
    pub x: f64,
    pub y: f64,
    pub ix: f64,
    pub iy: f64,
    pub ox: f64,
    pub oy: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VSubPath {
    pub anchors: Vec<VAnchor>,
    pub closed: bool,
}

/// Bézier path data: subpaths of anchors.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VPath {
    pub subpaths: Vec<VSubPath>,
}

/// A gradient stop (colour already in display sRGB).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VStop {
    pub offset: f64,
    pub color: Rgb01,
    pub opacity: f64,
    pub midpoint: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientKind {
    Linear,
    Radial,
    Freeform,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VGradient {
    pub kind: GradientKind,
    pub stops: Arc<[VStop]>,
    pub perceptual: bool,
}

/// A gradient's placement in object space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VGeom {
    pub sx: f64,
    pub sy: f64,
    pub ex: f64,
    pub ey: f64,
    pub aspect: f64,
    pub focal: Option<(f64, f64)>,
}

/// What fills or strokes.
#[derive(Clone, Debug, PartialEq)]
pub enum VPaint {
    None,
    Solid(Rgb01),
    Gradient { gradient: VGradient, geom: Option<VGeom>, angle: f64 },
    Pattern { name: Arc<str>, xf: Matrix },
}

/// A live effect of an appearance.
#[derive(Clone, Debug)]
pub struct VEffect {
    pub id: Arc<str>,
    pub params: Arc<Json>,
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrokeAlign {
    Center,
    Inside,
    Outside,
}

/// Stroke settings of a stroke item.
#[derive(Clone, Debug)]
pub struct VStroke {
    pub width: f64,
    pub cap: u8,
    pub join: u8,
    pub miter: f64,
    pub align: StrokeAlign,
    pub dash: Arc<[f64]>,
    pub dash_offset: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Fill,
    Stroke,
}

/// One fill or stroke of the appearance stack.
#[derive(Clone, Debug)]
pub struct VItem {
    pub kind: ItemKind,
    pub paint: VPaint,
    pub opacity: f64,
    pub blend: BlendMode,
    pub visible: bool,
    pub effects: Arc<[VEffect]>,
    pub stroke: Option<VStroke>,
}

/// An opacity mask.
#[derive(Debug)]
pub struct VMask {
    pub art: VNode,
    pub clip: bool,
    pub invert: bool,
    pub disabled: bool,
}

/// Blend spacing: smooth colour, a step count or a distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VSpacing {
    Smooth,
    Steps(f64),
    Distance(f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ease {
    In,
    Out,
    InOut,
    OutIn,
}

#[derive(Clone, Debug)]
pub struct VBlendSpec {
    pub spacing: VSpacing,
    pub align_to_path: bool,
    pub ease: Ease,
    pub ramp: f64,
    pub color_shift: f64,
    pub spine: Option<Arc<VPath>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VRepeat {
    Radial { instances: u32, radius: f64, cx: f64, cy: f64, reverse_overlap: bool, start: f64, end: f64 },
    Grid { h: f64, v: f64, rows: u32, cols: u32, flip_rows: bool, flip_cols: bool },
    Mirror { angle: f64, cx: f64, cy: f64 },
}

/// One mesh point: position, colour, opacity and the four handles as offsets (right, left, down, up).
#[derive(Clone, Copy, Debug)]
pub struct VMeshPoint {
    pub x: f64,
    pub y: f64,
    pub color: Rgb01,
    pub opacity: f64,
    pub h: [(f64, f64); 4],
}

/// A gradient mesh: `rows` × `cols` patches over a (rows + 1) × (cols + 1) grid of points, row by row.
#[derive(Debug)]
pub struct VMesh {
    pub rows: usize,
    pub cols: usize,
    pub points: Vec<VMeshPoint>,
}

/// What a node is. Contents are shared, so live objects can copy nodes cheaply.
#[derive(Clone, Debug)]
pub enum VKind {
    Layer { children: Arc<[VNode]>, clip: bool, template: bool },
    Group { children: Arc<[VNode]>, clip: bool },
    Path { path: Arc<VPath>, even_odd: bool, clipping: bool, guide: bool },
    Compound { children: Arc<[VNode]>, even_odd: bool },
    Text { raw: Arc<Json> },
    Image { key: Arc<str>, width: f64, height: f64, xf: Matrix },
    Symbol { name: Arc<str>, xf: Matrix },
    Blend { children: Arc<[VNode]>, spec: VBlendSpec },
    Envelope { content: Arc<[VNode]>, kind: Arc<Json>, frame: Matrix },
    Repeat { source: Arc<[VNode]>, repeat: Option<VRepeat> },
    Mesh(Arc<VMesh>),
    Other { kind: Arc<str>, children: Arc<[VNode]> },
}

impl VKind {
    /// The `type` tag, as notes name it.
    #[must_use]
    pub fn tag(&self) -> &str {
        match self {
            Self::Layer { .. } => "layer",
            Self::Group { .. } => "group",
            Self::Path { .. } => "path",
            Self::Compound { .. } => "compound",
            Self::Text { .. } => "text",
            Self::Image { .. } => "image",
            // `$SRC` calls a symbol instance "symbol" once read
            Self::Symbol { .. } => "symbol",
            Self::Blend { .. } => "blend",
            Self::Envelope { .. } => "envelope",
            Self::Repeat { .. } => "repeat",
            Self::Mesh(_) => "mesh",
            Self::Other { .. } => "other",
        }
    }
}

/// One object of the tree.
#[derive(Clone, Debug)]
pub struct VNode {
    pub visible: bool,
    pub opacity: f64,
    pub blend: BlendMode,
    pub isolate: bool,
    pub items: Arc<[VItem]>,
    pub effects: Arc<[VEffect]>,
    pub mask: Option<Arc<VMask>>,
    pub kind: VKind,
    /// The box of the geometry with its strokes, measured once. A node whose geometry changes starts a new one.
    pub(crate) measured: OnceLock<Option<BoxPt>>,
}

/// An artboard (a page).
#[derive(Clone, Debug, PartialEq)]
pub struct VArtboard {
    pub name: String,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub color: Option<Rgb01>,
}

/// A pattern definition: tile rectangle and art.
#[derive(Debug)]
pub struct VPattern {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub art: Vec<VNode>,
}

/// An image blob (raw bytes); absent when it cannot be found or is above the limits.
#[derive(Debug)]
pub struct VImage {
    pub mime: String,
    pub bytes: Option<Arc<[u8]>>,
}

#[derive(Debug)]
pub struct VDocument {
    pub title: String,
    pub units: String,
    pub color_mode: String,
    pub generator: String,
    pub version: f64,
    pub artboards: Vec<VArtboard>,
    pub layers: Vec<VNode>,
    pub symbols: HashMap<String, VNode>,
    pub patterns: HashMap<String, VPattern>,
    pub images: HashMap<String, VImage>,
    pub node_count: u32,
    /// Distinct approximations and skipped features met while reading; the handle counts them.
    pub notes: IndexSet<String>,
}
