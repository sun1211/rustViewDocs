//! The read model of a `FigCraft` document: what the viewer draws, built by total readers over the parsed
//! `document.json`. A wrong-typed or missing field takes its default; only a document without the required structure is
//! rejected. Positions, sizes, instance children and resolved paints are stored in the file, so no layout is needed.
// Ported: $SRC packages/engine-ts/src/design/model.ts
// Engine: $FIGCRAFT doc (Document, Node, NodeKind, Paint, Effect, StrokeProps, Corners, TextStyle, VectorNetwork)

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexSet;
use vd_contracts::EngineError;
use vd_engine_pdf::display::{BlendMode, BooleanOp};
use vd_engine_pdf::geometry::{Matrix, PdfPath};

/// Most nodes one document may hold.
pub const MAX_NODES: usize = 200_000;
/// Deepest nesting of the node tree walked when drawing.
pub const MAX_DEPTH: u32 = 64;
/// Most vertices, segments and regions in one vector network.
pub const MAX_NETWORK: usize = 100_000;

/// Straight-alpha colour, components 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DColor {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

/// The shape of a gradient.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientKind {
    Linear,
    Radial,
    Angular,
    Diamond,
}

/// A paint of a fill or stroke.
#[derive(Clone, Debug)]
pub enum DPaint {
    Solid {
        color: DColor,
        opacity: f64,
        blend: BlendMode,
    },
    Gradient {
        kind: GradientKind,
        /// Position and colour, in file order.
        stops: Vec<(f64, DColor)>,
        from: (f64, f64),
        to: (f64, f64),
        width: (f64, f64),
        opacity: f64,
        blend: BlendMode,
    },
    Image {
        hash: String,
        mode: String,
        opacity: f64,
        blend: BlendMode,
    },
}

/// Where a stroke sits about its outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Inside,
    Center,
    Outside,
}

/// How stroke segments meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    Miter,
    Round,
    Bevel,
}

/// Stroke settings of a node.
#[derive(Clone, Debug)]
pub struct DStroke {
    pub weight: f64,
    pub align: Align,
    /// Top, right, bottom, left.
    pub sides: Option<[f64; 4]>,
    pub cap_start: String,
    pub cap_end: String,
    pub join: Join,
    pub miter: f64,
    pub dashes: Vec<f64>,
}

/// A drop or inner shadow.
#[derive(Clone, Copy, Debug)]
pub struct DShadow {
    pub color: DColor,
    pub dx: f64,
    pub dy: f64,
    pub radius: f64,
    pub spread: f64,
    pub blend: BlendMode,
    pub show_behind: bool,
}

/// An effect of a node. Effects that are not drawn are only noted.
#[derive(Clone, Copy, Debug)]
pub enum DEffect {
    DropShadow(DShadow),
    InnerShadow(DShadow),
    LayerBlur { radius: f64 },
    BackgroundBlur { radius: f64 },
    Glass { frost: f64 },
    Other,
}

/// A segment between two vertices, with tangents relative to them.
#[derive(Clone, Copy, Debug)]
pub struct DSegment {
    pub a: f64,
    pub b: f64,
    pub ta: (f64, f64),
    pub tb: (f64, f64),
}

/// A fill region: loops of segment numbers.
#[derive(Clone, Debug)]
pub struct DRegion {
    pub loops: Vec<Vec<f64>>,
    pub even_odd: bool,
}

/// A vector network.
#[derive(Clone, Debug, Default)]
pub struct DNetwork {
    pub vertices: Vec<(f64, f64)>,
    pub segments: Vec<DSegment>,
    pub regions: Vec<DRegion>,
}

/// An outline stored in the file, in node space (Figma files).
#[derive(Clone, Debug)]
pub struct DPath {
    pub path: Arc<PdfPath>,
    pub even_odd: bool,
}

/// A line of stored text: its box in node space and the left edge of each UTF-16 unit, then the right edge of the last.
#[derive(Clone, Debug)]
pub struct DStoredLine {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub edges: Vec<f64>,
}

/// Glyph outlines in node space with the paints they take (`None`: the node's own fills).
#[derive(Clone, Debug)]
pub struct DStoredPart {
    pub path: PdfPath,
    pub fills: Option<Vec<DPaint>>,
}

/// Text as the file laid it out (Figma files).
#[derive(Clone, Debug)]
pub struct DStoredText {
    pub parts: Vec<DStoredPart>,
    pub lines: Vec<DStoredLine>,
}

/// Horizontal alignment of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignH {
    Left,
    Center,
    Right,
    Justified,
}

/// Vertical alignment of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignV {
    Top,
    Center,
    Bottom,
}

/// A length with its unit (`percent`, `pixels` or `auto`).
#[derive(Clone, Debug)]
pub struct Measure {
    pub unit: String,
    pub value: f64,
}

/// A text node's content and style.
#[derive(Clone, Debug)]
pub struct DText {
    pub characters: String,
    pub family: String,
    pub weight_name: String,
    pub size: f64,
    pub line_height: Measure,
    pub letter_spacing: Measure,
    pub decoration: String,
    pub text_case: String,
    pub align_h: AlignH,
    pub align_v: AlignV,
    pub auto_resize: String,
    /// The layout the file saved with the text; drawn as it is, with no font involved.
    pub stored: Option<Box<DStoredText>>,
}

/// One node of the scene.
#[derive(Clone, Debug)]
pub struct DNode {
    pub id: f64,
    pub name: String,
    pub node_type: String,
    pub children: Vec<f64>,
    pub visible: bool,
    pub opacity: f64,
    pub blend: BlendMode,
    pub is_mask: bool,
    pub clip: bool,
    pub transform: Matrix,
    pub width: f64,
    pub height: f64,
    pub fills: Vec<DPaint>,
    pub strokes: Vec<DPaint>,
    pub stroke: DStroke,
    pub effects: Vec<DEffect>,
    pub radii: [f64; 4],
    pub smoothing: f64,
    /// Ellipse arc: start angle, sweep and inner ratio (radians, ratio 0..1).
    pub arc: [f64; 3],
    /// Star and polygon: point count and the inner radius ratio (1 for a polygon).
    pub points: (f64, f64),
    pub network: Option<DNetwork>,
    /// Stored fill and stroke outlines (Figma files): when present they are the shape.
    pub fill_paths: Option<Vec<DPath>>,
    pub stroke_paths: Option<Vec<DPath>>,
    pub op: BooleanOp,
    pub text: Option<Box<DText>>,
    /// A page's canvas colour.
    pub background: Option<DColor>,
}

/// Where nodes come from.
pub trait NodeSource {
    fn get(&self, id: f64) -> Option<&DNode>;
}

/// The key of a node id: `-0` and `0` are one id, as in a JavaScript `Map`.
#[must_use]
pub fn id_key(id: f64) -> u64 {
    (id + 0.0).to_bits()
}

/// A table of nodes by id.
#[derive(Default)]
pub struct NodeTable(pub HashMap<u64, DNode>);

impl NodeSource for NodeTable {
    fn get(&self, id: f64) -> Option<&DNode> {
        self.0.get(&id_key(id))
    }
}

/// Reads an image member by its hash.
pub type ImageBytes = Box<dyn Fn(&str) -> Result<Option<Arc<[u8]>>, EngineError>>;

/// A document.
pub struct DDocument {
    /// The file format the document was read from.
    pub source: &'static str,
    pub name: String,
    pub version: f64,
    /// Ids of the document's pages (canvases), in order.
    pub pages: Vec<f64>,
    pub nodes: Box<dyn NodeSource>,
    pub image: ImageBytes,
    /// Distinct approximations and skipped features met while reading.
    pub notes: IndexSet<String>,
}
