//! The read model of a `VectorCraft` document: exactly what the viewer draws, built by total readers over parsed JSON.
//! A wrong-typed or missing field takes its default and never fails; only a document without the required structure is
//! rejected. Colours are converted to display sRGB while reading.
// Ported: $SRC packages/engine-ts/src/vector/model.ts
// Engine: $VECTORCRAFT doc (Document, Node, NodeKind, Appearance, Artboard), geom::path, color

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use indexmap::IndexSet;
use vd_contracts::EngineError;
use vd_engine_pdf::display::BlendMode;
use vd_engine_pdf::geometry::Matrix;

use crate::color::{Rgb01, cmyk_to_rgb, gray_to_rgb, lab_to_rgb};
use crate::json::Json;
use crate::read::corrupt;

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
        // The names used in notes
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

/// A finite number, else the default.
#[must_use]
pub fn num(v: Option<&Json>, d: f64) -> f64 {
    // NaN and infinity count as absent
    match v {
        Some(Json::Num(n)) if n.is_finite() => *n,
        _ => d,
    }
}

fn str_of<'a>(v: Option<&'a Json>, d: &'a str) -> &'a str {
    v.and_then(Json::as_str).unwrap_or(d)
}

fn flag(v: Option<&Json>, d: bool) -> bool {
    // Only a real boolean counts
    match v {
        Some(Json::Bool(b)) => *b,
        _ => d,
    }
}

fn list(v: Option<&Json>) -> &[Json] {
    v.map_or(&[], Json::items)
}

/// A point written as `[x, y]` (current) or `{x, y}` (version 1 files).
#[must_use]
pub fn point(v: Option<&Json>) -> Option<(f64, f64)> {
    // Two shapes of the same thing
    let (x, y) = match v? {
        Json::Arr(items) => (items.first()?, items.get(1)?),
        other => (other.get("x")?, other.get("y")?),
    };
    // Both finite numbers, else no point
    match (x, y) {
        (Json::Num(x), Json::Num(y)) if x.is_finite() && y.is_finite() => Some((*x, *y)),
        _ => None,
    }
}

/// An affine written as six numbers (the PDF order); identity when malformed.
#[must_use]
pub fn matrix(v: Option<&Json>) -> Matrix {
    // All six must be finite numbers
    let six: Option<Vec<f64>> = list(v)
        .iter()
        .take(6)
        .map(|n| match n {
            Json::Num(n) if n.is_finite() => Some(*n),
            _ => None,
        })
        .collect();
    // Fewer than six is malformed
    six.and_then(|n| Matrix::try_from(n).ok()).unwrap_or(vd_engine_pdf::geometry::IDENTITY)
}

/// The reading state shared by every reader: the node and anchor budgets and the notes.
#[derive(Default)]
pub struct ReadCtx {
    pub nodes: u32,
    pub anchors: u32,
    pub notes: IndexSet<String>,
}

/// The names every JavaScript object answers to: `$SRC` looks blend names up in a plain object, so these draw as Normal
/// without a note.
const OBJECT_MEMBERS: [&str; 12] = [
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
];

/// A blend mode by its serde name. Unknown and non-separable modes draw as Normal and are noted.
fn read_blend(v: Option<&Json>, ctx: &mut ReadCtx) -> BlendMode {
    let name = str_of(v, "Normal");
    // The separable modes, as their serde names
    match name {
        "Normal" => BlendMode::Normal,
        "Multiply" => BlendMode::Multiply,
        "Screen" => BlendMode::Screen,
        "Overlay" => BlendMode::Overlay,
        "Darken" => BlendMode::Darken,
        "Lighten" => BlendMode::Lighten,
        "ColorDodge" => BlendMode::ColorDodge,
        "ColorBurn" => BlendMode::ColorBurn,
        "HardLight" => BlendMode::HardLight,
        "SoftLight" => BlendMode::SoftLight,
        "Difference" => BlendMode::Difference,
        "Exclusion" => BlendMode::Exclusion,
        // Anything else
        _ => {
            // Noted once per name
            if !OBJECT_MEMBERS.contains(&name) {
                ctx.notes.insert(format!("blend-mode:{name}"));
            }
            BlendMode::Normal
        }
    }
}

/// A colour object `{model, …}` as display sRGB; a missing component is zero, an unknown model is black.
#[must_use]
pub fn read_color(v: Option<&Json>) -> Rgb01 {
    let Some(v) = v.filter(|v| v.is_object()) else { return [0.0; 3] };
    // A component by name
    let c = |k: &str| num(v.get(k), 0.0);
    match str_of(v.get("model"), "rgb") {
        // Each model has its own formula
        "rgb" => [c("r"), c("g"), c("b")].map(|x| x.clamp(0.0, 1.0)),
        "cmyk" => cmyk_to_rgb(c("c"), c("m"), c("y"), c("k")),
        "gray" => gray_to_rgb(c("k")),
        "lab" => lab_to_rgb(c("l"), c("a"), c("b")),
        _ => [0.0; 3],
    }
}

/// One subpath; the budget counts every entry of its anchor list.
fn read_sub_path(v: &Json, ctx: &mut ReadCtx) -> Result<Option<VSubPath>, EngineError> {
    if !v.is_object() {
        return Ok(None);
    }
    let mut anchors = Vec::new();
    for a in list(v.get("anchors")) {
        // The cap counts every entry, readable or not
        if ctx.anchors >= MAX_ANCHORS {
            return Err(corrupt("too many anchors"));
        }
        ctx.anchors = ctx.anchors.saturating_add(1);
        // `p` is required; a missing handle equals the point
        let Some(p) = point(a.get("p")) else { continue };
        let (i, o) = (point(a.get("in")).unwrap_or(p), point(a.get("out")).unwrap_or(p));
        anchors.push(VAnchor { x: p.0, y: p.1, ix: i.0, iy: i.1, ox: o.0, oy: o.1 });
    }
    Ok(Some(VSubPath { anchors, closed: flag(v.get("closed"), false) }))
}

/// Path data `{subpaths: […]}`; subpaths without anchors are dropped.
///
/// # Errors
/// Above the anchor cap.
pub fn read_path(v: Option<&Json>, ctx: &mut ReadCtx) -> Result<VPath, EngineError> {
    let mut subpaths = Vec::new();
    // In file order
    for s in list(v.and_then(|v| v.get("subpaths"))) {
        if let Some(sub) = read_sub_path(s, ctx)?.filter(|s| !s.anchors.is_empty()) {
            subpaths.push(sub);
        }
    }
    // Empty subpaths were dropped above
    Ok(VPath { subpaths })
}

/// A gradient definition; offsets are kept as written (sampling sorts them).
fn read_gradient(v: Option<&Json>) -> VGradient {
    let get = |k: &str| v.and_then(|v| v.get(k));
    // At most 4096 stops
    let stops = list(get("stops"))
        .iter()
        .take(4096)
        .filter(|s| s.is_object())
        .map(|s| VStop {
            offset: num(s.get("offset"), 0.0),
            color: read_color(s.get("color")),
            opacity: num(s.get("opacity"), 1.0).clamp(0.0, 1.0),
            midpoint: num(s.get("midpoint"), 0.5).clamp(0.01, 0.99),
        })
        .collect();
    // Kind and mixing method come from their serde spellings
    let kind = match str_of(get("kind"), "Linear").to_lowercase().as_str() {
        "radial" => GradientKind::Radial,
        "freeform" => GradientKind::Freeform,
        _ => GradientKind::Linear,
    };
    // Any other method mixes in display RGB
    let perceptual = str_of(get("method"), "Classic").to_lowercase() == "perceptual";
    VGradient { kind, stops, perceptual }
}

/// A paint `{type, …}`; anything unknown paints nothing.
#[must_use]
pub fn read_paint(v: Option<&Json>, ctx: &mut ReadCtx) -> VPaint {
    // No object, no paint
    let Some(v) = v.filter(|v| v.is_object()) else { return VPaint::None };
    match str_of(v.get("type"), "none") {
        "solid" => VPaint::Solid(read_color(v.get("color"))),
        "gradient" => {
            // A freeform gradient is drawn along its stops
            let gradient = read_gradient(v.get("gradient"));
            if gradient.kind == GradientKind::Freeform {
                ctx.notes.insert("freeform-gradient".to_owned());
            }
            // A placement needs both ends
            let geom = v.get("geom").filter(|g| g.is_object()).and_then(|g| {
                let (s, e) = (point(g.get("start"))?, point(g.get("end"))?);
                let aspect = num(g.get("aspect"), 1.0).max(1e-3);
                Some(VGeom { sx: s.0, sy: s.1, ex: e.0, ey: e.1, aspect, focal: point(g.get("focal")) })
            });
            VPaint::Gradient { gradient, geom, angle: num(v.get("angle"), 0.0) }
        }
        "pattern" => VPaint::Pattern { name: str_of(v.get("pattern"), "").into(), xf: matrix(v.get("xf")) },
        _ => VPaint::None,
    }
}

/// The effects list of an appearance or item.
fn read_effects(v: Option<&Json>) -> Arc<[VEffect]> {
    list(v)
        .iter()
        // At most 64 effects
        .take(64)
        .filter_map(|e| {
            // An effect without an id is not one
            let id = e.get("id")?.as_str()?;
            let params = e.get("params").filter(|p| p.is_object()).cloned().unwrap_or(Json::Null);
            Some(VEffect { id: id.into(), params: Arc::new(params), visible: flag(e.get("visible"), true) })
        })
        .collect()
}

/// The settings a stroke item adds. Arrowheads, profiles and brushes are noted (drawn as a plain stroke).
fn read_stroke(v: &Json, ctx: &mut ReadCtx) -> VStroke {
    let dash = v.get("dash").filter(|d| d.is_object());
    // At most twelve finite dash lengths
    let lengths: Vec<f64> = list(dash.and_then(|d| d.get("pattern")))
        .iter()
        .filter_map(|d| match d {
            Json::Num(d) if d.is_finite() => Some(*d),
            _ => None,
        })
        .take(12)
        .collect();
    // A negative or all-zero pattern is solid
    let valid = !lengths.is_empty() && lengths.iter().all(|&d| d >= 0.0) && lengths.iter().any(|&d| d > 0.0);
    // `null` counts as set, as `!== undefined` does
    if ["start_arrow", "end_arrow", "profile", "brush"].iter().any(|k| v.get(k).is_some()) {
        ctx.notes.insert("stroke-decoration".to_owned());
    }
    // Unknown spellings take the first variant
    let which = |key: &str, second: &str, third: &str| match v.get(key).and_then(Json::as_str) {
        Some(s) if s == second => 1,
        Some(s) if s == third => 2,
        _ => 0,
    };
    let align = match str_of(v.get("align"), "Center") {
        "Inside" => StrokeAlign::Inside,
        "Outside" => StrokeAlign::Outside,
        _ => StrokeAlign::Center,
    };
    VStroke {
        width: num(v.get("width"), 1.0).max(0.0),
        cap: which("cap", "Round", "Square"),
        join: which("join", "Round", "Bevel"),
        miter: num(v.get("miter_limit"), 10.0).max(1.0),
        align,
        dash: if valid { lengths.into() } else { Arc::default() },
        dash_offset: num(dash.and_then(|d| d.get("offset")), 0.0),
    }
}

/// One appearance item, tagged `fill` or `stroke`.
fn read_item(v: &Json, ctx: &mut ReadCtx) -> Option<VItem> {
    // Other entries are not items
    let kind = match v.get("kind").and_then(Json::as_str) {
        Some("stroke") => ItemKind::Stroke,
        Some("fill") => ItemKind::Fill,
        _ => return None,
    };
    // Fills and strokes share these; the order fixes the order of the notes
    let paint = read_paint(v.get("paint"), ctx);
    let opacity = num(v.get("opacity"), 1.0).clamp(0.0, 1.0);
    let blend = read_blend(v.get("blend"), ctx);
    let visible = flag(v.get("visible"), true);
    let effects = read_effects(v.get("effects"));
    let stroke = (kind == ItemKind::Stroke).then(|| read_stroke(v, ctx));
    Some(VItem { kind, paint, opacity, blend, visible, effects, stroke })
}

/// The appearance stack (bottom first, at most 64 items) and the object's effects.
fn read_appearance(v: Option<&Json>, ctx: &mut ReadCtx) -> (Arc<[VItem]>, Arc<[VEffect]>) {
    let Some(v) = v.filter(|v| v.is_object()) else { return (Arc::default(), Arc::default()) };
    let items: Vec<VItem> = list(v.get("items")).iter().take(64).filter_map(|i| read_item(i, ctx)).collect();
    (items.into(), read_effects(v.get("effects")))
}

/// A list of nodes; unreadable ones are dropped.
fn read_nodes(v: Option<&Json>, ctx: &mut ReadCtx, depth: u32) -> Result<Vec<VNode>, EngineError> {
    let mut out = Vec::new();
    // Order is paint order
    for c in list(v) {
        out.extend(read_node(c, ctx, depth)?);
    }
    Ok(out)
}

/// The blend options: spacing is externally tagged, the spine is optional path data.
fn read_blend_spec(v: Option<&Json>, ctx: &mut ReadCtx) -> Result<VBlendSpec, EngineError> {
    let get = |k: &str| v.and_then(|v| v.get(k));
    let mut spacing = VSpacing::Smooth;
    // Steps wins over distance; neither means smooth
    if let Some(sp) = get("spacing").filter(|s| s.is_object()) {
        if let Some(Json::Num(_)) = sp.get("steps") {
            spacing = VSpacing::Steps(num(sp.get("steps"), 1.0).floor().max(1.0));
        } else if let Some(Json::Num(_)) = sp.get("distance") {
            spacing = VSpacing::Distance(num(sp.get("distance"), 1.0).max(0.01));
        }
    }
    let ease = get("ease");
    // Easing defaults to "in"
    let kind = match str_of(ease.and_then(|e| e.get("kind")), "in") {
        "out" => Ease::Out,
        "inOut" => Ease::InOut,
        "outIn" => Ease::OutIn,
        _ => Ease::In,
    };
    // The spine's anchors count against the document's
    let spine = match get("spine").filter(|s| s.is_object()) {
        Some(s) => Some(Arc::new(read_path(Some(s), ctx)?)),
        None => None,
    };
    // Numbers are clamped to their ranges
    Ok(VBlendSpec {
        spacing,
        align_to_path: get("orientation").and_then(Json::as_str) == Some("alignToPath"),
        ease: kind,
        ramp: num(ease.and_then(|e| e.get("ramp")), 0.0).clamp(0.0, 1.0),
        color_shift: num(get("colorShift"), 0.0).clamp(-100.0, 100.0),
        spine,
    })
}

/// The repeat kind, tagged by `type`; unknown variants are not repeats.
fn read_repeat(v: Option<&Json>) -> Option<VRepeat> {
    let v = v?;
    // Radial and mirror share the centre
    let c = point(v.get("center")).unwrap_or((0.0, 0.0));
    // A count between 1 and its cap
    let count = |key: &str, d: f64, max: f64| num(v.get(key), d).floor().clamp(1.0, max) as u32;
    // One variant per type
    Some(match str_of(v.get("type"), "") {
        "radial" => VRepeat::Radial {
            instances: count("instances", 1.0, 1000.0),
            radius: num(v.get("radius"), 0.0),
            cx: c.0,
            cy: c.1,
            reverse_overlap: flag(v.get("reverseOverlap"), false),
            start: num(v.get("startAngle"), 0.0),
            end: num(v.get("endAngle"), 360.0),
        },
        "grid" => VRepeat::Grid {
            h: num(v.get("hSpacing"), 0.0),
            v: num(v.get("vSpacing"), 0.0),
            rows: count("rows", 3.0, 200.0),
            cols: count("cols", 3.0, 200.0),
            flip_rows: flag(v.get("flipRows"), false),
            flip_cols: flag(v.get("flipCols"), false),
        },
        "mirror" => VRepeat::Mirror { angle: num(v.get("angle"), 0.0), cx: c.0, cy: c.1 },
        _ => return None,
    })
}

/// A gradient mesh; one whose point count does not match its size draws nothing (and is noted).
fn read_mesh(v: &Json, ctx: &mut ReadCtx) -> VKind {
    let (rows, cols) = (num(v.get("rows"), 0.0).floor(), num(v.get("cols"), 0.0).floor());
    let points = list(v.get("points"));
    // The size is bounded before the points are read
    let sized = rows >= 1.0 && cols >= 1.0 && rows <= MAX_MESH_SIDE && cols <= MAX_MESH_SIDE;
    if !sized || points.len() as f64 != (rows + 1.0) * (cols + 1.0) {
        ctx.notes.insert("mesh-invalid".to_owned());
        return VKind::Other { kind: "mesh".into(), children: Arc::default() };
    }
    // Row by row
    let points = points
        .iter()
        .map(|q| {
            let (x, y) = point(q.get("p")).unwrap_or((0.0, 0.0));
            // Right, left, down, up
            let handles = list(q.get("handles"));
            VMeshPoint {
                x,
                y,
                color: read_color(q.get("color")),
                opacity: num(q.get("opacity"), 1.0).clamp(0.0, 1.0),
                h: [0, 1, 2, 3].map(|i| point(handles.get(i)).unwrap_or((0.0, 0.0))),
            }
        })
        .collect();
    VKind::Mesh(Arc::new(VMesh { rows: rows as usize, cols: cols as usize, points }))
}

/// The kind of a node (`type` tag and fields).
fn read_kind(v: &Json, ctx: &mut ReadCtx, depth: u32) -> Result<VKind, EngineError> {
    let kind = str_of(v.get("type"), "");
    // Fields several kinds share
    let even_odd = v.get("rule").and_then(Json::as_str) == Some("EvenOdd");
    let below = depth.saturating_add(1);
    let clip = flag(v.get("clip"), false);
    let name = |key: &str| -> Arc<str> { str_of(v.get(key), "").into() };
    let frame_of = |key: &str| matrix(v.get(key));
    Ok(match kind {
        // Containers recurse one level deeper
        "layer" => {
            let children = read_nodes(v.get("children"), ctx, below)?.into();
            VKind::Layer { children, clip, template: flag(v.get("template"), false) }
        }
        "group" => VKind::Group { children: read_nodes(v.get("children"), ctx, below)?.into(), clip },
        "path" => VKind::Path {
            path: Arc::new(read_path(v.get("path"), ctx)?),
            even_odd,
            clipping: flag(v.get("clipping"), false),
            guide: flag(v.get("guide"), false),
        },
        "compound" => VKind::Compound { children: read_nodes(v.get("children"), ctx, below)?.into(), even_odd },
        // The text record is read when it is drawn
        "text" => VKind::Text { raw: Arc::new(v.clone()) },
        // A side below one unit is raised to one
        "image" => VKind::Image {
            key: name("key"),
            width: num(v.get("width"), 1.0).max(1.0),
            height: num(v.get("height"), 1.0).max(1.0),
            xf: frame_of("xf"),
        },
        "symbolinstance" => VKind::Symbol { name: name("symbol"), xf: frame_of("xf") },
        "blend" => VKind::Blend {
            children: read_nodes(v.get("children"), ctx, below)?.into(),
            spec: read_blend_spec(v.get("spec"), ctx)?,
        },
        "envelope" => VKind::Envelope {
            content: read_nodes(v.get("content"), ctx, below)?.into(),
            kind: Arc::new(v.get("kind").filter(|k| k.is_object()).cloned().unwrap_or(Json::Null)),
            frame: frame_of("frame"),
        },
        // A repeat's "kind" is its repeat settings, not a node kind
        "repeat" => VKind::Repeat {
            source: read_nodes(v.get("source"), ctx, below)?.into(),
            repeat: read_repeat(v.get("kind")),
        },
        "mesh" => read_mesh(v, ctx),
        // Placed documents and intertwines carry other data; their members, if any, still show
        _ => VKind::Other { kind: kind.into(), children: read_nodes(v.get("children"), ctx, below)?.into() },
    })
}

/// One node, or `None` when it is not a node.
///
/// # Errors
/// Above the object, anchor or nesting caps.
pub fn read_node(v: &Json, ctx: &mut ReadCtx, depth: u32) -> Result<Option<VNode>, EngineError> {
    // Guards first: the object budget and the nesting depth
    if !v.is_object() {
        return Ok(None);
    }
    if depth > MAX_DEPTH {
        return Err(corrupt("nesting too deep"));
    }
    ctx.nodes = ctx.nodes.saturating_add(1);
    if ctx.nodes > MAX_NODES {
        return Err(corrupt("too many objects"));
    }
    // The kind is required; the rest has defaults
    let Some(tagged) = v.get("kind").filter(|k| k.is_object()) else { return Ok(None) };
    let kind = read_kind(tagged, ctx, depth)?;
    let (items, effects) = read_appearance(v.get("appearance"), ctx);
    // The mask's art is a node of its own, one level down
    let m = v.get("mask");
    let art = match m.and_then(|m| m.get("art")).filter(|a| a.is_object()) {
        Some(art) => read_node(art, ctx, depth.saturating_add(1))?,
        None => None,
    };
    // A mask without art is no mask
    let mask = art.map(|art| {
        let get = |k: &str| m.and_then(|m| m.get(k));
        Arc::new(VMask {
            art,
            clip: flag(get("clip"), true),
            invert: flag(get("invert"), false),
            disabled: flag(get("disabled"), false),
        })
    });
    // Opacity is clamped, visibility defaults to shown
    Ok(Some(VNode {
        visible: flag(v.get("visible"), true),
        opacity: num(v.get("opacity"), 1.0).clamp(0.0, 1.0),
        blend: read_blend(v.get("blend"), ctx),
        isolate: flag(v.get("isolate"), false),
        items,
        effects,
        mask,
        kind,
        measured: OnceLock::new(),
    }))
}

/// The artboards: each needs a rectangle with positive extent; a reversed one is normalised.
fn read_artboards(v: Option<&Json>) -> Vec<VArtboard> {
    let mut out: Vec<VArtboard> = Vec::new();
    // Only the first thousand are looked at
    for a in list(v).iter().take(MAX_ARTBOARDS) {
        let Some(r) = a.get("rect").filter(|r| r.is_object()) else { continue };
        let [x0, y0, x1, y1] = ["x0", "y0", "x1", "y1"].map(|k| num(r.get(k), 0.0));
        let (w, h) = ((x1 - x0).abs(), (y1 - y0).abs());
        // Empty and absurdly large ones are skipped
        if !(w > 0.0 && h > 0.0 && w <= MAX_ARTBOARD_SIDE && h <= MAX_ARTBOARD_SIDE) {
            continue;
        }
        // Numbered by the boards kept so far
        let fallback = format!("Artboard {}", out.len().saturating_add(1));
        out.push(VArtboard {
            name: str_of(a.get("name"), &fallback).to_owned(),
            x0: x0.min(x1),
            y0: y0.min(y1),
            x1: x0.max(x1),
            y1: y0.max(y1),
            color: a.get("color").map(|c| read_color(Some(c))),
        });
    }
    out
}

/// A name-keyed list of the document: at most 10 000 entries, each with a string name.
fn named(v: Option<&Json>) -> impl Iterator<Item = (&str, &Json)> {
    list(v).iter().take(10_000).filter_map(|s| Some((s.get("name")?.as_str()?, s)))
}

/// Builds the document model from the parsed header object.
///
/// # Errors
/// A missing document object, or a cap exceeded.
pub fn read_document(root: &Json, images: HashMap<String, VImage>) -> Result<VDocument, EngineError> {
    let Some(d) = root.get("document").filter(|d| d.is_object()) else { return Err(corrupt("no document")) };
    let mut ctx = ReadCtx::default();
    // Layers are the top-level nodes
    let layers = read_nodes(d.get("layers"), &mut ctx, 0)?;
    let artboards = read_artboards(d.get("artboards"));
    // A later name replaces an earlier one
    let mut symbols = HashMap::new();
    for (name, s) in named(d.get("symbols")) {
        if let Some(art) = s.get("art").map(|a| read_node(a, &mut ctx, 1)).transpose()?.flatten() {
            symbols.insert(name.to_owned(), art);
        }
    }
    // A pattern needs its tile rectangle
    let mut patterns = HashMap::new();
    for (name, p) in named(d.get("patterns")) {
        let Some(t) = p.get("tile").filter(|t| t.is_object()) else { continue };
        let [x0, y0, x1, y1] = ["x0", "y0", "x1", "y1"].map(|k| num(t.get(k), 0.0));
        let art = read_nodes(p.get("art"), &mut ctx, 1)?;
        patterns.insert(name.to_owned(), VPattern { x0, y0, x1, y1, art });
    }
    // The notes collected while reading travel with the document
    Ok(VDocument {
        title: str_of(d.get("title"), "").to_owned(),
        units: str_of(d.get("units"), "Points").to_owned(),
        color_mode: str_of(d.get("color_mode"), "Rgb").to_owned(),
        generator: str_of(root.get("generator"), "").to_owned(),
        version: num(root.get("version"), 0.0),
        artboards,
        layers,
        symbols,
        patterns,
        images,
        node_count: ctx.nodes,
        notes: ctx.notes,
    })
}
