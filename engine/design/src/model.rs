//! The read model of a `FigCraft` document: what the viewer draws, built by total readers over the parsed
//! `document.json`. A wrong-typed or missing field takes its default; only a document without the required structure is
//! rejected. Positions, sizes, instance children and resolved paints are stored in the file, so no layout is needed.
// Ported: $SRC packages/engine-ts/src/design/model.ts
// Engine: $FIGCRAFT doc (Document, Node, NodeKind, Paint, Effect, StrokeProps, Corners, TextStyle, VectorNetwork)

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexSet;
use vd_contracts::{CancelToken, EngineError};
use vd_engine_base::js;
use vd_engine_pdf::display::{BlendMode, BooleanOp};
use vd_engine_pdf::geometry::{IDENTITY, Matrix, PdfPath};
use vd_engine_vector::json::Json;
use vd_engine_vector::model::{num, point};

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
pub trait NodeSource: Send {
    fn get(&self, id: f64) -> Option<&DNode>;

    /// Adds the notes met while nodes were made; a source that makes its nodes when asked has some late.
    fn late_notes(&self, _into: &mut IndexSet<String>) {}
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
pub type ImageBytes = Box<dyn Fn(&str) -> Result<Option<Arc<[u8]>>, EngineError> + Send>;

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

fn corrupt(reason: &str) -> EngineError {
    EngineError::CorruptDocument { reason: reason.to_owned() }
}

/// A string, else the default.
pub(crate) fn str_of<'a>(v: Option<&'a Json>, d: &'a str) -> &'a str {
    v.and_then(Json::as_str).unwrap_or(d)
}

/// A boolean, else the default.
fn flag(v: Option<&Json>, d: bool) -> bool {
    // Anything that is not a boolean is absent
    match v {
        Some(Json::Bool(b)) => *b,
        _ => d,
    }
}

/// An array, else empty.
pub(crate) fn list(v: Option<&Json>) -> &[Json] {
    v.map_or(&[], Json::items)
}

/// A number within 0..1.
fn unit(v: Option<&Json>, d: f64) -> f64 {
    num(v, d).clamp(0.0, 1.0)
}

/// A number that is not negative.
fn positive(v: Option<&Json>, d: f64) -> f64 {
    num(v, d).max(0.0)
}

/// Adds a note once.
fn note(notes: &mut IndexSet<String>, what: String) {
    notes.insert(what);
}

/// A blend mode name; unsupported ones (hue, saturation, colour, luminosity) draw as Normal and are noted.
fn read_blend(v: Option<&Json>, notes: &mut IndexSet<String>) -> BlendMode {
    // Both spellings of the two-word names occur
    match str_of(v, "normal") {
        "normal" => BlendMode::Normal,
        "multiply" => BlendMode::Multiply,
        "screen" => BlendMode::Screen,
        "overlay" => BlendMode::Overlay,
        "darken" => BlendMode::Darken,
        "lighten" => BlendMode::Lighten,
        "colorDodge" | "color_dodge" => BlendMode::ColorDodge,
        "colorBurn" | "color_burn" => BlendMode::ColorBurn,
        "hardLight" | "hard_light" => BlendMode::HardLight,
        "softLight" | "soft_light" => BlendMode::SoftLight,
        "difference" => BlendMode::Difference,
        "exclusion" => BlendMode::Exclusion,
        // Pass-through is what Normal does here
        "passThrough" | "pass_through" => BlendMode::Normal,
        // Any other name is reported
        other => {
            note(notes, format!("blend-mode:{other}"));
            BlendMode::Normal
        }
    }
}

/// A colour object `{r, g, b, a}`; missing components are black and opaque.
fn read_color(v: Option<&Json>) -> DColor {
    let part = |name: &str, d: f64| unit(v.and_then(|c| c.get(name)), d);
    DColor { r: part("r", 0.0), g: part("g", 0.0), b: part("b", 0.0), a: part("a", 1.0) }
}

/// A pair of numbers `[x, y]`.
fn pair(v: Option<&Json>, d: (f64, f64)) -> (f64, f64) {
    point(v).unwrap_or(d)
}

/// One paint; `None` when it is hidden or of a kind that does not paint.
fn read_paint(v: &Json, notes: &mut IndexSet<String>) -> Option<DPaint> {
    // The `type` tag decides; invisible paints are dropped here
    if !v.is_object() || !flag(v.get("visible"), true) {
        return None;
    }
    // Opacity and blend are common to every kind
    let opacity = unit(v.get("opacity"), 1.0);
    let blend = read_blend(v.get("blend"), notes);
    match str_of(v.get("type"), "") {
        "solid" => Some(DPaint::Solid { color: read_color(v.get("color")), opacity, blend }),
        "gradient" => {
            // Stops with positions and colours; handles in the node's unit box
            let kind = match str_of(v.get("kind"), "linear") {
                "radial" => GradientKind::Radial,
                "angular" => GradientKind::Angular,
                "diamond" => GradientKind::Diamond,
                _ => GradientKind::Linear,
            };
            let stops = list(v.get("stops")).iter().take(512).filter(|s| s.is_object());
            Some(DPaint::Gradient {
                kind,
                stops: stops.map(|s| (num(s.get("position"), 0.0), read_color(s.get("color")))).collect(),
                from: pair(v.get("from"), (0.5, 0.0)),
                to: pair(v.get("to"), (0.5, 1.0)),
                width: pair(v.get("width"), (0.0, 0.0)),
                opacity,
                blend,
            })
        }
        // An image is named by its hash and placed by its scale mode
        "image" => Some(DPaint::Image {
            hash: str_of(v.get("image"), "").to_owned(),
            mode: str_of(v.get("scale_mode"), "fill").to_owned(),
            opacity,
            blend,
        }),
        // A kind that does not paint is reported by name
        _ => {
            note(notes, format!("paint:{}", str_of(v.get("type"), "unknown")));
            None
        }
    }
}

/// At most 64 paints of a node; paints that cannot be read are dropped.
fn read_paints(v: Option<&Json>, notes: &mut IndexSet<String>) -> Vec<DPaint> {
    list(v).iter().take(64).filter_map(|p| read_paint(p, notes)).collect()
}

/// The stroke settings of a node.
fn read_stroke(v: Option<&Json>) -> DStroke {
    let get = |name: &str| v.and_then(|s| s.get(name));
    // Four side weights, or none
    let sides = list(get("sides"));
    let side = |i: usize| positive(sides.get(i), 0.0);
    let sides = (sides.len() >= 4).then(|| [side(0), side(1), side(2), side(3)]);
    let align = match str_of(get("align"), "inside") {
        "center" => Align::Center,
        "outside" => Align::Outside,
        _ => Align::Inside,
    };
    // Unknown names fall back to the inside and to mitred corners
    let join = match str_of(get("join"), "miter") {
        "round" => Join::Round,
        "bevel" => Join::Bevel,
        _ => Join::Miter,
    };
    // Only finite dash lengths that are not negative count
    let dashes = list(get("dashes")).iter().filter_map(|d| match d {
        Json::Num(n) if n.is_finite() && *n >= 0.0 => Some(*n),
        _ => None,
    });
    // A missing weight is one point and a miter limit below one is one
    DStroke {
        weight: positive(get("weight"), 1.0),
        align,
        sides,
        cap_start: str_of(get("cap_start"), "none").to_owned(),
        cap_end: str_of(get("cap_end"), "none").to_owned(),
        join,
        miter: num(get("miter_limit"), 4.0).max(1.0),
        dashes: dashes.take(12).collect(),
    }
}

/// The effects of a node.
fn read_effects(v: Option<&Json>, notes: &mut IndexSet<String>) -> Vec<DEffect> {
    let mut out = Vec::new();
    // Hidden effects neither draw nor warn
    for e in list(v).iter().take(32) {
        if !e.is_object() || !flag(e.get("visible"), true) {
            continue;
        }
        let kind = str_of(e.get("type"), "");
        let off = pair(e.get("offset"), (0.0, 0.0));
        // Shadows keep their own blend mode
        out.push(match kind {
            "dropShadow" | "innerShadow" => {
                let shadow = DShadow {
                    color: read_color(e.get("color")),
                    dx: off.0,
                    dy: off.1,
                    radius: positive(e.get("radius"), 0.0),
                    spread: num(e.get("spread"), 0.0),
                    blend: read_blend(e.get("blend"), notes),
                    show_behind: flag(e.get("show_behind"), false),
                };
                if kind == "dropShadow" { DEffect::DropShadow(shadow) } else { DEffect::InnerShadow(shadow) }
            }
            // Only uniform blurs are drawn; a progressive one is noted
            "layerBlur" | "backgroundBlur" => {
                let radius = positive(e.get("radius"), 0.0);
                if str_of(e.get("blur_type"), "uniform") != "uniform" {
                    note(notes, "progressive-blur".to_owned());
                }
                if kind == "layerBlur" { DEffect::LayerBlur { radius } } else { DEffect::BackgroundBlur { radius } }
            }
            // The glass shader is drawn as a blur of what is behind
            "glass" => {
                note(notes, "effect:glass".to_owned());
                DEffect::Glass { frost: positive(e.get("frost"), 0.0) }
            }
            // Anything else is reported by its type
            _ => {
                note(notes, format!("effect:{kind}"));
                DEffect::Other
            }
        });
    }
    out
}

/// A vector network; the counts are capped.
fn read_network(v: Option<&Json>) -> Option<DNetwork> {
    let v = v.filter(|n| n.is_object())?;
    let take = |name: &str| list(v.get(name)).iter().take(MAX_NETWORK);
    let records = |name: &str| take(name).filter(|s| s.is_object());
    // A vertex that is not a record stays in place, at the origin, so that segment numbers still hold
    let vertices = take("vertices").map(|p| (num(p.get("x"), 0.0), num(p.get("y"), 0.0))).collect();
    // Segments name their vertices by position; tangents are relative to them
    let segments = records("segments")
        .map(|s| DSegment {
            a: num(s.get("a"), 0.0).floor(),
            b: num(s.get("b"), 0.0).floor(),
            ta: pair(s.get("ta"), (0.0, 0.0)),
            tb: pair(s.get("tb"), (0.0, 0.0)),
        })
        .collect();
    // Loops list segment positions; a value that is none of them is -1
    let numbers = |l: &Json| l.items().iter().take(MAX_NETWORK).map(|i| num(Some(i), -1.0).floor()).collect();
    let regions = records("regions")
        .map(|r| DRegion {
            loops: list(r.get("loops")).iter().take(1024).map(numbers).collect(),
            even_odd: str_of(r.get("winding"), "nonZero") == "evenOdd",
        })
        .collect();
    Some(DNetwork { vertices, segments, regions })
}

/// The text content and style of a text node.
fn read_text(n: &Json) -> DText {
    let style = |name: &str| n.get("style").and_then(|s| s.get(name));
    let measure = |name: &str, d: &str| match style(name).filter(|v| v.is_object()) {
        Some(v) => Measure { unit: str_of(v.get("unit"), d).to_owned(), value: num(v.get("value"), 0.0) },
        None => Measure { unit: d.to_owned(), value: 0.0 },
    };
    // Alignment names are matched without case
    let h = str_of(n.get("align_h"), "left").to_lowercase();
    let align_h = match h.as_str() {
        "center" => AlignH::Center,
        "right" => AlignH::Right,
        _ if h.starts_with("just") => AlignH::Justified,
        _ => AlignH::Left,
    };
    let align_v = match str_of(n.get("align_v"), "top").to_lowercase().as_str() {
        "center" | "middle" => AlignV::Center,
        "bottom" => AlignV::Bottom,
        _ => AlignV::Top,
    };
    // Missing style fields take the editor defaults: Inter Regular 14
    DText {
        // Cut in UTF-16 units, as a JavaScript string is
        characters: js::slice(str_of(n.get("characters"), ""), 0, Some(100_000)),
        family: str_of(style("font_family"), "Inter").to_owned(),
        weight_name: str_of(style("font_style"), "Regular").to_owned(),
        // The size is kept within what can be drawn
        size: num(style("font_size"), 14.0).clamp(0.1, 1000.0),
        line_height: measure("line_height", "auto"),
        letter_spacing: measure("letter_spacing", "percent"),
        decoration: str_of(style("decoration"), "none").to_owned(),
        text_case: str_of(style("case"), "original").to_owned(),
        align_h,
        align_v,
        auto_resize: str_of(n.get("auto_resize"), "none").to_owned(),
        stored: None,
    }
}

/// Six finite numbers, else the identity.
fn read_transform(v: Option<&Json>) -> Matrix {
    let six = list(v).iter().take(6).map(|n| match n {
        Json::Num(n) if n.is_finite() => Some(*n),
        _ => None,
    });
    // Fewer than six numbers is malformed
    let six: Option<Vec<f64>> = six.collect();
    six.and_then(|n| Matrix::try_from(n).ok()).unwrap_or(IDENTITY)
}

/// One node, or `None` when the entry is not a node.
fn read_node(key: &str, v: &Json, notes: &mut IndexSet<String>) -> Option<DNode> {
    if !v.is_object() {
        return None;
    }
    // The id is the record's own, else the number its key spells
    let id = num(v.get("id"), js::to_number(key)).floor();
    if !id.is_finite() {
        return None;
    }
    // Corner radii and smoothing sit in a record of their own
    let corners = v.get("corners");
    let radii = list(corners.and_then(|c| c.get("radii")));
    let radius = |i: usize| positive(radii.get(i), 0.0);
    let node_type = str_of(v.get("type"), "").to_owned();
    let background = v.get("background").filter(|b| b.is_object()).map(|b| read_color(Some(b)));
    let children = list(v.get("children")).iter().map(|c| num(Some(c), -1.0).floor()).filter(|&c| c >= 0.0);
    // The order of the notes is the order the fields are read in
    // Ids that are not a number of 0 or more are dropped
    let blend = read_blend(v.get("blend"), notes);
    let fills = read_paints(v.get("fills"), notes);
    let strokes = read_paints(v.get("strokes"), notes);
    let effects = read_effects(v.get("effects"), notes);
    // Only a star pulls its odd points in
    let star = node_type == "star";
    let ratio = if star { num(v.get("inner_ratio"), 0.5).clamp(0.001, 1.0) } else { 1.0 };
    Some(DNode {
        id,
        name: str_of(v.get("name"), "").to_owned(),
        children: children.take(100_000).collect(),
        visible: flag(v.get("visible"), true),
        opacity: unit(v.get("opacity"), 1.0),
        blend,
        is_mask: flag(v.get("is_mask"), false),
        clip: flag(v.get("clip"), false),
        transform: read_transform(v.get("transform")),
        // Sizes are capped so later arithmetic stays finite
        width: num(v.get("width"), 0.0).clamp(0.0, 1e6),
        height: num(v.get("height"), 0.0).clamp(0.0, 1e6),
        fills,
        strokes,
        stroke: read_stroke(v.get("stroke")),
        effects,
        radii: [radius(0), radius(1), radius(2), radius(3)],
        smoothing: num(corners.and_then(|c| c.get("smoothing")), 0.0),
        arc: [num(v.get("start"), 0.0), num(v.get("sweep"), std::f64::consts::PI * 2.0), unit(v.get("inner"), 0.0)],
        // A polygon or star has 3 to 120 points
        points: (num(v.get("count"), 5.0).floor().clamp(3.0, 120.0), ratio),
        network: (node_type == "vector").then(|| read_network(v.get("network"))).flatten(),
        fill_paths: None,
        stroke_paths: None,
        op: match str_of(v.get("op"), "union") {
            "subtract" => BooleanOp::Subtract,
            "intersect" => BooleanOp::Intersect,
            "exclude" => BooleanOp::Exclude,
            _ => BooleanOp::Union,
        },
        text: (node_type == "text").then(|| Box::new(read_text(v))),
        background,
        node_type,
    })
}

/// The members of an object in the order `Object.keys` gives them: array indices ascending, then the others as written.
fn key_order(members: &[(Box<str>, Json)]) -> Vec<&(Box<str>, Json)> {
    let index = |key: &str| {
        let n = key.parse::<u32>().ok().filter(|&n| n < u32::MAX)?;
        // "01" and "+1" are names, not indices
        (n.to_string() == key).then_some(n)
    };
    // Stable: names keep the order they were written in
    let mut out: Vec<_> = members.iter().collect();
    out.sort_by_cached_key(|m| index(&m.0).map_or((1, 0), |n| (0, n)));
    out
}

/// Builds the document from the parsed `document.json` object; `image` reads an image member by hash.
///
/// # Errors
/// A document with no node table or too many nodes, or a cancelled open.
pub fn read_document(root: &Json, image: ImageBytes, cancel: &CancelToken) -> Result<DDocument, EngineError> {
    // 1. The node table is required
    let Some(Json::Obj(table)) = root.get("nodes") else { return Err(corrupt("no nodes")) };
    if table.len() > MAX_NODES {
        return Err(corrupt("too many nodes"));
    }
    let mut notes = IndexSet::new();
    let mut nodes = HashMap::with_capacity(table.len());
    for (at, (key, value)) in key_order(table).into_iter().enumerate() {
        // Checked now and then: a large document takes a while
        if at % 1024 == 0 && cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        // A later node with the same id replaces the earlier one
        if let Some(n) = read_node(key, value, &mut notes) {
            nodes.insert(id_key(n.id), n);
        }
    }
    // 2. The pages (canvases): the listed ids that are page nodes
    let listed = list(root.get("pages")).iter().map(|p| num(Some(p), -1.0).floor());
    let is_page = |id: &f64| nodes.get(&id_key(*id)).is_some_and(|n| n.node_type == "page");
    let pages = listed.filter(is_page).take(10_000).collect();
    Ok(DDocument {
        source: "figcraft",
        name: str_of(root.get("name"), "").to_owned(),
        version: num(root.get("version"), 0.0),
        pages,
        nodes: Box::new(NodeTable(nodes)),
        image,
        notes,
    })
}
