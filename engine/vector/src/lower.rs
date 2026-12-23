//! Lowering: a `VectorCraft` artboard becomes a display list (artboard space: points, origin top left, y down). Containers
//! with opacity, blend, isolation, a mask or object effects become group ops; clip groups become clip chains; appearance
//! items become fill and stroke ops; live objects are expanded first.
// Ported: $SRC packages/engine-ts/src/vector/lower.ts
// Engine: $VECTORCRAFT render::renderer::{nodes, paint}, render::group, render::paint

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexSet;
use vd_contracts::{CancelToken, EngineError};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::image_size;
use vd_engine_pdf::display::{
    BlendMode, Clip, DisplayOp, GroupFilter, ImageData, ImageRef, MeshShading, OpKind, PageDisplay, Paint, Shading,
    SoftMask, TilingPattern,
};
use vd_engine_pdf::geometry::{IDENTITY, Matrix, PdfPath, apply_matrix, mean_scale, multiply};

use crate::budget::{Budget, cells_within_budget, drop_tiled};
use crate::context::{Env, State, box_of, bytes, op, page_box, paint_of};
use crate::effects::effect_filters;
use crate::live::{MAX_REPEAT_INSTANCES, expand_blend, expand_envelope, repeat_transforms};
use crate::mesh::{mesh_triangles, triangle_count};
use crate::model::{BoxPt, ItemKind, StrokeAlign, VArtboard, VDocument, VEffect, VItem, VKind, VNode, VPaint, VPath};
use crate::paths::{high, low, path_bounds, to_pdf_path, union_box};
use crate::text::{lower_text, text_outlines};

/// Most display ops one artboard may produce.
pub(crate) const MAX_OPS: usize = 300_000;
/// Deepest symbol-in-symbol nesting drawn.
const MAX_SYMBOL_DEPTH: u32 = 8;

type Ops = Vec<DisplayOp>;
type Lowering = Result<(), EngineError>;

/// Box of a node's geometry with its strokes' half width (measured once); `None` without measurable geometry.
fn box_for(n: &VNode) -> Option<BoxPt> {
    *n.measured.get_or_init(|| {
        // Hidden members add nothing to a container's box
        let mut b = match &n.kind {
            VKind::Path { path, .. } => path_bounds(path, &IDENTITY),
            VKind::Compound { children, .. } | VKind::Group { children, .. } | VKind::Layer { children, .. } => {
                children.iter().filter(|c| c.visible).fold(None, |acc, c| union_box(acc, box_for(c)))
            }
            VKind::Image { width, height, xf, .. } => Some(image_box(xf, *width, *height)),
            _ => None,
        };
        // Stroke half widths and a miter allowance grow a shape's box
        if matches!(n.kind, VKind::Path { .. } | VKind::Compound { .. }) {
            let w = n.items.iter().fold(0.0, |m, i| match &i.stroke {
                Some(st) if i.paint != VPaint::None => {
                    // An aligned stroke shows wholly on one side
                    let half = if st.align == StrokeAlign::Center { 0.5 } else { 1.0 };
                    high(m, st.width * half * low(st.miter, 4.0))
                }
                _ => m,
            });
            b = b.map(|[x0, y0, x1, y1]| [x0 - w, y0 - w, x1 + w, y1 + w]);
        }
        b
    })
}

/// The document-space box of an image placed by `xf` over its pixel rectangle.
fn image_box(xf: &Matrix, w: f64, h: f64) -> BoxPt {
    box_of([(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(x, y)| apply_matrix(xf, x, y)))
}

/// Whether the node's page box, grown by its effects' reach, misses the artboard.
fn is_culled(env: &Env, n: &VNode, s: &State) -> bool {
    let Some(b) = box_for(n) else { return false };
    // A shadow of something just outside may still show inside
    let reach = effect_filters(&n.effects, 1.0).reach * mean_scale(&s.m);
    let [x0, y0, x1, y1] = page_box(b, &s.m);
    x1 + reach < 0.0 || y1 + reach < 0.0 || x0 - reach > env.width || y0 - reach > env.height
}

/// Counts an op against the page budget; false (noted) when it is spent.
fn has_room(env: &mut Env) -> bool {
    // Counted before the op is built
    env.ops = env.ops.saturating_add(1);
    if env.ops <= MAX_OPS {
        return true;
    }
    env.note("ops-capped");
    false
}

/// Takes path points from the geometry budget; false (noted) when it is spent.
fn has_geometry(env: &mut Env, n: u64) -> bool {
    // Taken before the points are copied
    let enough = env.budget.geometry(n);
    if !enough {
        env.note("ops-capped");
    }
    enough
}

// ---- shapes -------------------------------------------------------------------------------------------------------

/// The tiling paint of a pattern: its art lowered once in pattern space, repeated under the pattern's placement.
fn pattern_paint(env: &mut Env, name: &str, xf: &Matrix, s: &State) -> Result<Option<Paint>, EngineError> {
    // The name is copied into the key at every use
    if !env.affords_name(name) {
        return Ok(None);
    }
    // -0 and 0 are one placement, as in the text `$SRC` keys on
    let numbers: Vec<String> = s.m.iter().chain(xf).map(|v| (v + 0.0).to_bits().to_string()).collect();
    let key = format!("{name}|{}", numbers.join(","));
    if let Some(known) = env.patterns.get(&key) {
        return Ok(known.clone());
    }
    // Not seen at this placement before
    let doc = env.doc;
    let mut paint = None;
    match doc.patterns.get(name) {
        None => env.note("pattern-missing"),
        Some(pat) => {
            let (w, h) = (pat.x1 - pat.x0, pat.y1 - pat.y0);
            // Patterns inside patterns stop at the symbol depth
            if !(w > 0.0 && h > 0.0) || env.symbol_depth >= MAX_SYMBOL_DEPTH {
                env.note("pattern-tile");
            } else {
                let mut ops = Vec::new();
                env.symbol_depth = env.symbol_depth.saturating_add(1);
                let done = lower_nodes(env, &pat.art, &State { m: IDENTITY, clip: None }, &mut ops);
                env.symbol_depth = env.symbol_depth.saturating_sub(1);
                done?;
                let pattern = TilingPattern {
                    bbox: [pat.x0, pat.y0, pat.x1, pat.y1],
                    xstep: w,
                    ystep: h,
                    matrix: multiply(xf, &s.m),
                    ops,
                    uncolored: false,
                };
                paint = Some(Paint::Tiling { pattern: Arc::new(pattern), color: [0, 0, 0] });
            }
        }
    }
    // A pattern that paints nothing is remembered too
    env.patterns.insert(key, paint.clone());
    Ok(paint)
}

/// A shape ready to paint: its path in page space, its rule and its document box.
struct Shape {
    path: Arc<PdfPath>,
    even_odd: bool,
    closed: bool,
    object: Option<BoxPt>,
}

/// The complement of a path: a huge rectangle and the path, filled even-odd.
fn outside_of(path: &PdfPath) -> PdfPath {
    let mut out = PdfPath::default();
    // Far beyond any artboard
    out.move_to(-1e5, -1e5);
    out.line_to(1e5, -1e5);
    out.line_to(1e5, 1e5);
    out.line_to(-1e5, 1e5);
    out.close();
    // Even-odd then leaves the inside of the path out
    out.append(path);
    out
}

/// Appends the ops of one appearance item for a shape. `outer` is the object's alpha and blend.
fn item_ops(env: &mut Env, item: &VItem, shape: &Shape, s: &State, outer: (f64, BlendMode), out: &mut Ops) -> Lowering {
    // A pattern needs its tile lowered; other paints do not
    let paint = match &item.paint {
        VPaint::Pattern { name, xf } => pattern_paint(env, name, xf, s)?,
        other => paint_of(env, other, shape.object, s),
    };
    let Some(paint) = paint else { return Ok(()) };
    // The item's opacity multiplies the object's; its blend mode wins over the object's
    let alpha = item.opacity * outer.0;
    let blend = if item.blend == BlendMode::Normal { outer.1 } else { item.blend };
    // A fill is one op
    if item.kind == ItemKind::Fill {
        if has_room(env) {
            let kind = OpKind::Fill { path: shape.path.clone(), even_odd: shape.even_odd, paint };
            out.push(op(s, alpha, blend, None, kind));
        }
        return Ok(());
    }
    let Some(st) = &item.stroke else { return Ok(()) };
    if st.width <= 0.0 {
        return Ok(());
    }
    // Width and dashes are in document units
    let k = mean_scale(&s.m);
    // An open path has no inside
    let align = if shape.closed { st.align } else { StrokeAlign::Center };
    let width = st.width * k * if align == StrokeAlign::Center { 1.0 } else { 2.0 };
    // Inside and outside are a double width under a clip
    let mut under = s.clone();
    match align {
        StrokeAlign::Center => {}
        StrokeAlign::Inside => {
            let clip = Clip { path: shape.path.clone(), even_odd: shape.even_odd, parent: s.clip.clone() };
            under.clip = Some(Arc::new(clip));
        }
        StrokeAlign::Outside => {
            if !has_geometry(env, shape.path.verbs().len() as u64) {
                return Ok(());
            }
            let clip = Clip { path: Arc::new(outside_of(&shape.path)), even_odd: true, parent: s.clip.clone() };
            under.clip = Some(Arc::new(clip));
        }
    }
    if has_room(env) {
        // Scaled to page units here
        let kind = OpKind::Stroke {
            path: shape.path.clone(),
            width,
            cap: f64::from(st.cap),
            join: f64::from(st.join),
            miter: st.miter,
            dash: st.dash.iter().map(|d| d * k).collect(),
            phase: st.dash_offset * k,
            paint,
        };
        out.push(op(&under, alpha, blend, None, kind));
    }
    Ok(())
}

/// The group filters of a list of effects at the matrix scale; unsupported effects are noted.
fn filters_of(env: &mut Env, effects: &[VEffect], s: &State) -> Vec<GroupFilter> {
    let found = effect_filters(effects, mean_scale(&s.m));
    // Every effect left out is reported
    for id in &found.skipped {
        env.note(&format!("effect:{id}"));
    }
    found.filters
}

/// Lowers the fills and strokes of a path or compound with the object's own composite settings.
fn lower_shape(env: &mut Env, n: &VNode, shape: &Shape, s: &State, out: &mut Ops) -> Lowering {
    // Nothing to paint without a path
    if shape.path.is_empty() {
        return Ok(());
    }
    // Only items that leave a mark
    let visible: Vec<&VItem> = n
        .items
        .iter()
        .filter(|i| {
            let painted = i.visible && i.paint != VPaint::None;
            painted && (i.kind == ItemKind::Fill || i.stroke.as_ref().is_some_and(|st| st.width > 0.0))
        })
        .collect();
    // A single painted item takes the object's alpha and blend; several composite as a group
    let filters = filters_of(env, &n.effects, s);
    let composite = n.opacity < 1.0 || n.blend != BlendMode::Normal;
    let grouped = !filters.is_empty() || n.isolate || (visible.len() > 1 && composite);
    let direct = if grouped { (1.0, BlendMode::Normal) } else { (n.opacity, n.blend) };
    let bounds = shape.object.map(|b| page_box(b, &s.m));
    let mut inner = Vec::new();
    let target = if grouped { &mut inner } else { &mut *out };
    // Bottom of the stack first
    for item in visible {
        // An item with effects of its own composites as a group of its own
        let own = filters_of(env, &item.effects, s);
        if own.is_empty() {
            item_ops(env, item, shape, s, direct, target)?;
            continue;
        }
        let mut ops = Vec::new();
        item_ops(env, item, shape, s, (1.0, BlendMode::Normal), &mut ops)?;
        if !ops.is_empty() {
            target.push(op(s, direct.0, direct.1, None, OpKind::Group { ops, filters: own, bounds }));
        }
    }
    if grouped && !inner.is_empty() {
        out.push(op(s, n.opacity, n.blend, None, OpKind::Group { ops: inner, filters, bounds }));
    }
    Ok(())
}

/// The soft mask of a node's opacity mask: the luminosity of the mask art; Clip decides the outside, Invert flips.
fn mask_of(env: &mut Env, n: &VNode, s: &State) -> Result<Option<Arc<SoftMask>>, EngineError> {
    let Some(m) = n.mask.as_ref().filter(|m| !m.disabled) else { return Ok(None) };
    let mut ops = Vec::new();
    // The mask art is lowered like any art, without the object's clip
    lower_node(env, &m.art, &State { m: s.m, clip: None }, &mut ops)?;
    let backdrop = if m.clip { [0, 0, 0] } else { [255, 255, 255] };
    Ok(Some(Arc::new(SoftMask { luminosity: true, ops, backdrop, invert: m.invert, bounds: None })))
}

// ---- nodes --------------------------------------------------------------------------------------------------------

/// The path of a path-like node in document space: a path as it is, a compound's visible members merged. `None` also
/// when the geometry budget is already spent, before anything is copied.
fn path_of<'a>(env: &mut Env, n: &'a VNode) -> Option<(Cow<'a, VPath>, bool)> {
    if env.budget.geometry == 0 {
        env.note("ops-capped");
        return None;
    }
    // Other kinds have no outline
    match &n.kind {
        VKind::Path { path, even_odd, .. } => Some((Cow::Borrowed(&**path), *even_odd)),
        // Hidden members do not cut holes
        VKind::Compound { children, even_odd } => {
            let subpaths = children.iter().filter(|c| c.visible).flat_map(|c| match &c.kind {
                VKind::Path { path, .. } => path.subpaths.clone(),
                _ => Vec::new(),
            });
            Some((Cow::Owned(VPath { subpaths: subpaths.collect() }), *even_odd))
        }
        _ => None,
    }
}

/// The shape of a document-space path under the state's matrix; `None` when the geometry budget is spent.
fn shape_of(env: &mut Env, path: &VPath, even_odd: bool, s: &State) -> Option<Shape> {
    // Charged by the anchors to be converted
    let points =
        path.subpaths.iter().map(|sp| (sp.anchors.len() as u64).saturating_add(1)).fold(0, u64::saturating_add);
    if !has_geometry(env, points) {
        return None;
    }
    // Strokes aligned inside or outside apply only when every subpath is closed
    let closed = !path.subpaths.is_empty() && path.subpaths.iter().all(|sp| sp.closed);
    let object = path_bounds(path, &IDENTITY);
    Some(Shape { path: Arc::new(to_pdf_path(path, &s.m)), even_odd, closed, object })
}

/// An image placed by its matrix: the display list wants the unit square with row 0 on top.
fn image_ops(env: &mut Env, n: &VNode, s: &State, out: &mut Ops) {
    let VKind::Image { key, width, height, xf } = &n.kind else { return };
    let doc = env.doc;
    // The key is looked up and copied at every use
    if !env.affords_name(key) {
        return;
    }
    // A dropped or absent image has no bytes
    let data = doc.images.get(&**key).and_then(|i| i.bytes.as_ref());
    if !env.images.contains_key(key) {
        // The picture is decoded when first painted
        let image = data.and_then(|bytes| {
            let (w, h) = image_size(bytes)?;
            let id = env.blobs.len();
            env.blobs.push(bytes.clone());
            let data = ImageData::Deferred(id);
            Some(ImageRef { width: f64::from(w), height: f64::from(h), reducible: false, data })
        });
        env.images.insert(key.clone(), image);
    }
    let Some(image) = env.images.get(key).and_then(Clone::clone) else {
        env.note(if data.is_some() { "image-undecodable" } else { "image-missing" });
        return;
    };
    // Unit square (v = 1 on top) to pixels, then the image's own matrix, then the walk's
    let m = multiply(&multiply(&[*width, 0.0, 0.0, -*height, 0.0, *height], xf), &s.m);
    if has_room(env) {
        let kind = OpKind::Image { image, matrix: m, color: [0, 0, 0], interpolate: true };
        out.push(op(s, n.opacity, n.blend, None, kind));
    }
}

/// A gradient mesh as Gouraud triangles in document space; its mean opacity is the op's alpha.
fn mesh_ops(env: &mut Env, mesh: &crate::model::VMesh, s: &State, out: &mut Ops) {
    if !has_geometry(env, triangle_count(mesh)) || !has_room(env) {
        return;
    }
    // Charged above, before the triangles exist
    let (triangles, opacity) = mesh_triangles(mesh);
    let shading = Shading::Mesh(Arc::new(MeshShading { triangles, bbox: None, background: None }));
    out.push(op(s, opacity, BlendMode::Normal, None, OpKind::Shade { shading, matrix: s.m }));
}

/// The symbol's art under the instance matrix; nesting is bounded.
fn symbol_ops(env: &mut Env, name: &str, xf: &Matrix, s: &State, out: &mut Ops) -> Lowering {
    let doc = env.doc;
    if !env.affords_name(name) {
        return Ok(());
    }
    // A missing symbol draws nothing
    let Some(art) = doc.symbols.get(name) else {
        env.note("symbol-missing");
        return Ok(());
    };
    // Nesting stops at a fixed depth
    if env.symbol_depth >= MAX_SYMBOL_DEPTH {
        env.note("symbol-depth");
        return Ok(());
    }
    // A symbol may hold itself
    env.symbol_depth = env.symbol_depth.saturating_add(1);
    let done = lower_node(env, art, &State { m: multiply(xf, &s.m), clip: s.clip.clone() }, out);
    env.symbol_depth = env.symbol_depth.saturating_sub(1);
    done
}

/// One copy of the source per placement; the copies on one artboard are bounded.
fn repeat_ops(env: &mut Env, n: &VNode, s: &State, out: &mut Ops) -> Lowering {
    let VKind::Repeat { source, repeat } = &n.kind else { return Ok(()) };
    // An unknown kind shows the source once
    let Some(repeat) = repeat else {
        env.note("repeat-kind");
        return lower_nodes(env, source, s, out);
    };
    // With no copy left to draw, none is worked out
    if env.repeats >= MAX_REPEAT_INSTANCES {
        env.note("repeat-capped");
        return Ok(());
    }
    // The copies are placed from the source's box
    let found = source.iter().fold(None, |acc, c| union_box(acc, box_for(c)));
    let all = repeat_transforms(repeat, found);
    // What is left of the artboard's share
    let take = all.len().min(MAX_REPEAT_INSTANCES.saturating_sub(env.repeats));
    if take < all.len() {
        env.note("repeat-capped");
    }
    env.repeats = env.repeats.saturating_add(take);
    for m in all.iter().take(take) {
        lower_nodes(env, source, &State { m: multiply(m, &s.m), clip: s.clip.clone() }, out)?;
    }
    Ok(())
}

/// Text in an envelope's content (also inside groups and layers) becomes outlines, so its letters bend too.
fn outlined(env: &mut Env, n: &VNode, into: &mut Vec<VNode>) -> Lowering {
    // This walk is bounded like the drawing one
    if !env.budget.visit(1) {
        env.note("ops-capped");
        return Ok(());
    }
    let mut copy = n.clone();
    match &mut copy.kind {
        // One path per run takes the text's place
        VKind::Text { .. } => into.extend(text_outlines(env, n)?),
        VKind::Group { children, .. } | VKind::Layer { children, .. } => {
            let mut inner = Vec::new();
            for c in children.iter() {
                outlined(env, c, &mut inner)?;
            }
            *children = inner.into();
            // Its members changed, so its box does too
            copy.measured = std::sync::OnceLock::new();
            into.push(copy);
        }
        _ => into.push(copy),
    }
    Ok(())
}

/// A blend's keys and steps, drawn like any list of art.
fn blend_ops(env: &mut Env, n: &VNode, s: &State, out: &mut Ops) -> Lowering {
    let VKind::Blend { children, spec } = &n.kind else { return Ok(()) };
    // Hidden keys take no part
    let keys: Vec<VNode> = children.iter().filter(|c| c.visible).cloned().collect();
    // The blend's notes join the document's
    let notes = &mut *env.notes;
    let steps = expand_blend(&keys, spec, &mut env.budget, &mut |w| {
        notes.insert(w.to_owned());
    });
    lower_nodes(env, &steps, s, out)
}

/// An envelope's content, its text outlined, bent and drawn.
fn envelope_ops(env: &mut Env, n: &VNode, s: &State, out: &mut Ops) -> Lowering {
    let VKind::Envelope { content, kind, frame } = &n.kind else { return Ok(()) };
    let mut flat = Vec::new();
    // Text first, then the warp
    for c in content.iter() {
        outlined(env, c, &mut flat)?;
    }
    let notes = &mut *env.notes;
    // The notes of the warp join the document's
    let bent = expand_envelope(flat, kind, *frame, &mut env.budget, &mut |w| {
        notes.insert(w.to_owned());
    });
    lower_nodes(env, &bent, s, out)
}

/// Lowers the body of a node.
fn lower_body(env: &mut Env, n: &VNode, s: &State, out: &mut Ops) -> Lowering {
    // One arm per kind of object
    match &n.kind {
        // A clip group's first child is the clipping path
        VKind::Layer { children, clip: true, .. } | VKind::Group { children, clip: true } => {
            return lower_clipped(env, children, s, out);
        }
        VKind::Layer { children, .. } | VKind::Group { children, .. } => return lower_nodes(env, children, s, out),
        VKind::Path { .. } | VKind::Compound { .. } => {
            if let Some((path, even_odd)) = path_of(env, n)
                && let Some(shape) = shape_of(env, &path, even_odd, s)
            {
                return lower_shape(env, n, &shape, s, out);
            }
        }
        VKind::Image { .. } => image_ops(env, n, s, out),
        VKind::Text { .. } => return lower_text(env, n, s, out),
        VKind::Symbol { name, xf } => return symbol_ops(env, name, xf, s, out),
        VKind::Mesh(mesh) => mesh_ops(env, mesh, s, out),
        VKind::Blend { .. } => return blend_ops(env, n, s, out),
        VKind::Envelope { .. } => return envelope_ops(env, n, s, out),
        VKind::Repeat { .. } => return repeat_ops(env, n, s, out),
        // Kinds this viewer does not know
        VKind::Other { kind, children } => {
            // Their own data is not drawn; any member art is
            if env.affords_name(kind) {
                env.note(&format!("object:{kind}"));
            }
            return lower_nodes(env, children, s, out);
        }
    }
    Ok(())
}

/// Lowers a clip group: the first child's outline clips the rest.
fn lower_clipped(env: &mut Env, children: &[VNode], s: &State, out: &mut Ops) -> Lowering {
    // An empty group draws nothing
    let Some((first, rest)) = children.split_first() else { return Ok(()) };
    let Some((path, even_odd)) = path_of(env, first) else {
        env.note(&format!("clip-source:{}", first.kind.tag()));
        return Ok(());
    };
    // A clip without an outline would hide everything
    let Some(shape) = shape_of(env, &path, even_odd, s) else { return Ok(()) };
    if shape.path.is_empty() {
        return Ok(());
    }
    let clip = Clip { path: shape.path.clone(), even_odd, parent: s.clip.clone() };
    let inner = State { m: s.m, clip: Some(Arc::new(clip)) };
    // The clipping path's fill is drawn inside the clip, its stroke on top and outside it
    let own = |kind: ItemKind| first.items.iter().filter(move |i| i.visible && i.kind == kind);
    for item in own(ItemKind::Fill) {
        item_ops(env, item, &shape, &inner, (1.0, BlendMode::Normal), out)?;
    }
    lower_nodes(env, rest, &inner, out)?;
    for item in own(ItemKind::Stroke) {
        item_ops(env, item, &shape, s, (1.0, BlendMode::Normal), out)?;
    }
    Ok(())
}

/// Lowers a list of nodes in order.
fn lower_nodes(env: &mut Env, nodes: &[VNode], s: &State, out: &mut Ops) -> Lowering {
    // Bottom first
    for n in nodes {
        lower_node(env, n, s, out)?;
    }
    Ok(())
}

/// How a node is composited as one: alpha, blend, filters and mask.
struct Layered {
    alpha: f64,
    blend: BlendMode,
    filters: Vec<GroupFilter>,
    mask: Option<Arc<SoftMask>>,
}

/// What one visit may walk: the members a container passes over (hidden ones too) and every effect looked up.
fn weight(n: &VNode) -> u64 {
    // Members of the containers, and the stored type of an envelope
    let members = match &n.kind {
        VKind::Layer { children, .. } | VKind::Group { children, .. } | VKind::Compound { children, .. } => {
            children.len()
        }
        VKind::Blend { children, .. } | VKind::Other { children, .. } => children.len(),
        VKind::Envelope { content, kind, .. } => {
            content.len().saturating_add(usize::try_from(kind.cost()).unwrap_or(usize::MAX))
        }
        VKind::Repeat { source, .. } => source.len(),
        _ => 0,
    };
    // At most 64 items of 64 effects each, so this walk is short
    let effects = n.items.iter().flat_map(|i| i.effects.iter()).chain(n.effects.iter());
    let looked = effects.fold(0u64, |sum, e| {
        let cost = e.params.cost().saturating_add(e.id.len() as u64 / 64).saturating_add(1);
        sum.saturating_add(cost)
    });
    // Plus one for the node
    looked.saturating_add(members as u64).saturating_add(1)
}

/// Lowers one node, wrapping it in a group when its opacity, blend, isolation, mask or effects need one.
fn lower_node(env: &mut Env, n: &VNode, s: &State, out: &mut Ops) -> Lowering {
    // Checked at every node
    if env.cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(EngineError::Cancelled);
    }
    // Hidden objects, template layers, guides and anything off the artboard are skipped
    if !n.visible || env.ops > MAX_OPS {
        return Ok(());
    }
    if matches!(n.kind, VKind::Layer { template: true, .. } | VKind::Path { guide: true, .. }) {
        return Ok(());
    }
    // A spent budget answers before the node is weighed
    if env.budget.visits == 0 || !env.budget.visit(weight(n)) {
        env.note("ops-capped");
        return Ok(());
    }
    if is_culled(env, n, s) {
        return Ok(());
    }
    // Shapes handle their own composite; a mask wraps all of it
    if matches!(n.kind, VKind::Path { .. } | VKind::Compound { .. }) {
        let Some(mask) = mask_of(env, n, s)? else { return lower_body(env, n, s, out) };
        let layer = Layered { alpha: 1.0, blend: BlendMode::Normal, filters: Vec::new(), mask: Some(mask) };
        return lower_grouped(env, n, s, out, layer);
    }
    // Containers composite as one layer when anything asks for it
    let filters = filters_of(env, &n.effects, s);
    let mask = mask_of(env, n, s)?;
    let plain = n.opacity >= 1.0 && n.blend == BlendMode::Normal && !n.isolate;
    if plain && filters.is_empty() && mask.is_none() {
        return lower_body(env, n, s, out);
    }
    lower_grouped(env, n, s, out, Layered { alpha: n.opacity, blend: n.blend, filters, mask })
}

/// Members go into a layer that is composited as one.
fn lower_grouped(env: &mut Env, n: &VNode, s: &State, out: &mut Ops, layer: Layered) -> Lowering {
    let mut ops = Vec::new();
    // The clip applies to the group, not again inside it
    lower_body(env, n, &State { m: s.m, clip: None }, &mut ops)?;
    // An empty layer is not worth a buffer
    if !ops.is_empty() {
        let bounds = box_for(n).map(|b| page_box(b, &s.m));
        let Layered { alpha, blend, filters, mask } = layer;
        out.push(op(s, alpha, blend, mask, OpKind::Group { ops, filters, bounds }));
    }
    Ok(())
}

/// A fresh lowering environment for one artboard.
pub(crate) fn new_env<'a>(
    doc: &'a VDocument,
    board: &VArtboard,
    fonts: &'a FontDb,
    notes: &'a mut IndexSet<String>,
    cancel: Option<&'a CancelToken>,
) -> Env<'a> {
    // Counters start at zero for each artboard
    Env {
        doc,
        notes,
        fonts,
        cancel,
        ops: 0,
        repeats: 0,
        symbol_depth: 0,
        budget: Budget { cancel: cancel.cloned(), ..Budget::default() },
        texts: HashMap::new(),
        // Caches live as long as the lowering
        images: HashMap::new(),
        blobs: Vec::new(),
        patterns: HashMap::new(),
        ramps: HashMap::new(),
        // For culling
        width: board.x1 - board.x0,
        height: board.y1 - board.y0,
    }
}

/// Lowers one artboard. Its colour (when set) is painted first; geometry moves so its corner is the origin.
pub(crate) fn lower_artboard(env: &mut Env, board: &VArtboard) -> Result<PageDisplay, EngineError> {
    let (width, height) = (board.x1 - board.x0, board.y1 - board.y0);
    // The artboard's corner becomes the origin
    let s = State { m: [1.0, 0.0, 0.0, 1.0, -board.x0, -board.y0], clip: None };
    let mut ops = Vec::new();
    // The artboard's own colour lies under all art
    if let Some(color) = board.color {
        let mut r = PdfPath::default();
        r.move_to(0.0, 0.0);
        r.line_to(width, 0.0);
        r.line_to(width, height);
        r.line_to(0.0, height);
        r.close();
        let kind = OpKind::Fill { path: Arc::new(r), even_odd: false, paint: Paint::Rgb(bytes(color)) };
        ops.push(op(&s, 1.0, BlendMode::Normal, None, kind));
    }
    // Then the layers, bottom first
    let doc = env.doc;
    lower_nodes(env, &doc.layers, &s, &mut ops)?;
    // Patterns nested in layers can cost far more to draw than to describe
    if !cells_within_budget(&ops) {
        env.note("ops-capped");
        drop_tiled(&mut ops);
    }
    Ok(PageDisplay { width, height, ops })
}
