//! Lowering: a screen (a top-level node) becomes a display list in page space (points, origin top-left, y down) for the
//! PDF engine's rasteriser. Nodes are walked with a transform stack; a node with opacity, a blend mode or effects
//! becomes a group op; frames clip their children; masks mask the siblings above them; booleans combine their operands'
//! coverage; fills, strokes and text become fill and stroke ops.
// Ported: $SRC packages/engine-ts/src/design/lower.ts
// Engine: $FIGCRAFT render::draw, render::paint, render::shadow, render::backdrop, render::boolean

use std::sync::Arc;

use vd_engine_base::image::image_size;
use vd_engine_pdf::display::{
    BlendMode, Clip, DisplayOp, GroupFilter, ImageData, ImageRef, OpKind, PageDisplay, Paint, SoftMask,
};
use vd_engine_pdf::geometry::{Matrix, PdfPath, mean_scale, multiply};

use crate::context::{Box4, Env, State, blend_of, bytes, op, page_box, paint_of};
use crate::model::{Align, DEffect, DNetwork, DNode, DPaint, DStoredText, DText, Join, MAX_DEPTH, id_key};
use crate::shapes::{ellipse_path, high, line_path, low, network_fills, network_stroke, rect, rounded_rect, star_path};
use crate::text::{MAX_CHARS, layout_text, text_outline, text_runs};

/// Most display ops one screen may produce.
pub const MAX_OPS: usize = 300_000;

/// An outline of a node in node space with its fill rule.
#[derive(Clone)]
struct Outline {
    path: Arc<PdfPath>,
    even_odd: bool,
}

impl Outline {
    fn new(path: PdfPath, even_odd: bool) -> Self {
        Self { path: Arc::new(path), even_odd }
    }

    /// The same outline in page space.
    fn placed(&self, m: &Matrix) -> Self {
        Self::new(self.path.transform(m), self.even_odd)
    }
}

/// What walking a network costs: every record and every loop entry.
fn weight(net: &DNetwork) -> usize {
    let entries = net.regions.iter().flat_map(|r| &r.loops).map(|l| l.len().saturating_add(1));
    let records = net.vertices.len().saturating_add(net.segments.len()).saturating_add(net.regions.len());
    entries.fold(records, usize::saturating_add)
}

/// The fill outlines of a shape node in node space; none for nodes without a shape.
fn fill_outlines(env: &mut Env, n: &DNode) -> Vec<Outline> {
    // Outlines stored in the file (Figma) are the shape as the editor resolved it
    if let Some(stored) = n.fill_paths.as_ref().filter(|p| !p.is_empty()) {
        return stored.iter().map(|p| Outline { path: p.path.clone(), even_odd: p.even_odd }).collect();
    }
    let one = |path| vec![Outline::new(path, false)];
    // Boxes, ellipses, stars and polygons have one outline each; vectors one per stored region
    match n.node_type.as_str() {
        "rectangle" | "frame" | "component" | "componentSet" | "instance" | "section" => {
            one(rounded_rect(n.width, n.height, n.radii))
        }
        "ellipse" => one(ellipse_path(n.width, n.height, n.arc)),
        "star" | "polygon" => one(star_path(n.width, n.height, n.points)),
        // A network fills only through its stored regions
        "vector" => match &n.network {
            Some(net) if env.geometry(weight(net)) => {
                let fills = network_fills(net, env.budget.cancel.as_ref());
                fills.into_iter().map(|(p, even_odd)| Outline::new(p, even_odd)).collect()
            }
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The outline strokes follow: the fill outline, or for lines and vectors the open path itself.
fn stroke_outline(env: &mut Env, n: &DNode, outlines: &[Outline]) -> Option<Arc<PdfPath>> {
    // A line has no fill, so its path comes from its width
    match n.node_type.as_str() {
        "line" => Some(Arc::new(line_path(n.width))),
        "vector" => {
            // A network is stroked along all its segments, not only the filled loops
            let net = n.network.as_ref().filter(|net| env.geometry(weight(net)))?;
            Some(Arc::new(network_stroke(net, env.budget.cancel.as_ref())))
        }
        _ => outlines.first().map(|o| o.path.clone()),
    }
}

/// True for shapes whose strokes can sit inside or outside (a closed outline).
fn closed_shape(n: &DNode) -> bool {
    let open = n.node_type == "vector" && n.network.as_ref().is_none_or(|net| net.regions.is_empty());
    n.node_type != "line" && !open
}

/// `Math.min` and `Math.max` over two boxes.
fn union(a: Box4, b: Box4) -> Box4 {
    [low(a[0], b[0]), low(a[1], b[1]), high(a[2], b[2]), high(a[3], b[3])]
}

/// Box of a node's drawn content in its own space: its box and what its children cover.
fn local_box(env: &mut Env, n: &DNode, depth: u32) -> Option<Box4> {
    let own = (n.node_type != "group" && n.node_type != "booleanOp").then_some([0.0, 0.0, n.width, n.height]);
    // Groups and booleans have no box of their own
    if depth > MAX_DEPTH || n.children.is_empty() {
        return own;
    }
    // Measured once for each depth it is met at
    let key = (id_key(n.id), depth);
    if let Some(known) = env.boxes.get(&key) {
        return *known;
    }
    if !env.visit(n.children.len()) {
        return own;
    }
    let doc = env.doc;
    let mut found = own;
    // Each visible child box goes through the child transform
    for c in n.children.iter().filter_map(|&id| doc.nodes.get(id)).filter(|c| c.visible) {
        let Some(inner) = local_box(env, c, depth.saturating_add(1)) else { continue };
        let t = page_box(inner, &c.transform);
        found = Some(found.map_or(t, |b| union(b, t)));
    }
    env.boxes.insert(key, found);
    found
}

/// Counts an op against the screen's budget; false (noted) when it is spent.
fn room(env: &mut Env) -> bool {
    // The count goes on past the limit, which stops the walk
    env.ops = env.ops.saturating_add(1);
    if env.ops <= MAX_OPS {
        return true;
    }
    env.note("ops-capped");
    false
}

/// Appends a fill of a page-space path when the budgets allow it.
fn push_fill(
    env: &mut Env,
    out: &mut Vec<DisplayOp>,
    s: &State,
    o: &Outline,
    (paint, alpha, blend): (Paint, f64, BlendMode),
) {
    // Each op is charged with the verbs it will rasterise
    if room(env) && env.geometry(o.path.verbs().len()) {
        let kind = OpKind::Fill { path: o.path.clone(), even_odd: o.even_odd, paint };
        out.push(op(s, alpha, blend, None, kind));
    }
}

/// The decoded image of a hash; `None` (noted) when it is missing or its size cannot be read.
fn image_ref(env: &mut Env, hash: &str) -> Option<ImageRef> {
    // One lookup, and one note, for each hash on a screen
    if let Some(known) = env.images.get(hash) {
        return known.clone();
    }
    let Ok(data) = (env.doc.image)(hash) else {
        // A damaged member stops the walk and blanks the screen, without a note of its own
        env.failed = true;
        return None;
    };
    // Only the header is read here; pixels are decoded when painted
    let found = match data.as_ref().and_then(|d| image_size(d).map(|size| (d, size))) {
        Some((d, (w, h))) => {
            let id = env.blobs.len();
            env.blobs.push(d.clone());
            let data = ImageData::Deferred(id);
            Some(ImageRef { width: f64::from(w), height: f64::from(h), reducible: false, data })
        }
        None => {
            env.note(if data.is_some() { "image-undecodable" } else { "image-missing" });
            None
        }
    };
    env.images.insert(hash.to_owned(), found.clone());
    found
}

/// An image paint over a shape: the picture placed in the node's box (fill covers, fit contains, anything else
/// stretches), clipped to the shape.
fn image_ops(env: &mut Env, p: &DPaint, n: &DNode, outlines: &[Outline], s: &State, out: &mut Vec<DisplayOp>) {
    // A picture that cannot be used draws nothing
    let DPaint::Image { hash, mode, opacity, blend } = p else { return };
    let Some(image) = image_ref(env, hash) else { return };
    if n.width <= 0.0 || n.height <= 0.0 {
        return;
    }
    // 1. Scale: cover for fill, contain for fit, the box itself otherwise; centred
    let cover = matches!(mode.as_str(), "fill" | "crop" | "tile");
    if matches!(mode.as_str(), "tile" | "crop") {
        env.note(&format!("image-mode:{mode}"));
    }
    let (wide, tall) = (n.width / image.width, n.height / image.height);
    let k = match () {
        () if cover => high(wide, tall),
        () if mode == "fit" => low(wide, tall),
        () => 0.0,
    };
    let (sx, sy) = if k > 0.0 { (image.width * k, image.height * k) } else { (n.width, n.height) };
    // 2. Unit square (v = 1 on top) to the node, then to the page; clipped to the shape (one op per outline)
    let unit = multiply(&[sx, 0.0, 0.0, -sy, (n.width - sx) / 2.0, (n.height - sy) / 2.0 + sy], &s.m);
    // The clip is the outline in page space
    for o in outlines {
        if !(room(env) && env.geometry(o.path.verbs().len())) {
            continue;
        }
        let page = o.placed(&s.m);
        let clip = Clip { path: page.path, even_odd: o.even_odd, parent: s.clip.clone() };
        let inside = State { m: s.m, clip: Some(Arc::new(clip)) };
        let kind = OpKind::Image { image: image.clone(), matrix: unit, color: [0, 0, 0], interpolate: true };
        out.push(op(&inside, *opacity, *blend, None, kind));
    }
}

/// Appends the fills of a node: every visible paint over every outline, in paint order (the first is the bottom one).
fn fill_ops(env: &mut Env, n: &DNode, outlines: &[Outline], s: &State, out: &mut Vec<DisplayOp>) {
    // Outlines are placed once, however many paints they take
    let mut placed: Option<Vec<Outline>> = None;
    // Images are placed, other paints become fill ops
    for p in &n.fills {
        if matches!(p, DPaint::Image { .. }) {
            image_ops(env, p, n, outlines, s, out);
            continue;
        }
        let Some((paint, alpha)) = paint_of(env, p, (n.width, n.height), &s.m) else { continue };
        for o in placed.get_or_insert_with(|| outlines.iter().map(|o| o.placed(&s.m)).collect()) {
            push_fill(env, out, s, o, (paint.clone(), alpha, blend_of(p)));
        }
    }
}

/// The cap of the display list (butt 0, round 1, square 2); arrows and other decorations draw as butt and are noted.
fn cap_of(env: &mut Env, name: &str) -> f64 {
    // Names the display list knows
    match name {
        "round" => 1.0,
        "square" => 2.0,
        "none" => 0.0,
        // Everything else is reported by name
        _ => {
            env.note(&format!("stroke-cap:{name}"));
            0.0
        }
    }
}

/// The rectangles of a box's side strokes (`[top, right, bottom, left]`), inside the box.
fn side_rects(w: f64, h: f64, [t, r, b, l]: [f64; 4]) -> PdfPath {
    let mut p = PdfPath::default();
    // Only sides with a weight are drawn
    if t > 0.0 {
        rect(&mut p, 0.0, 0.0, w, t);
    }
    if b > 0.0 {
        rect(&mut p, 0.0, h - b, w, h);
    }
    // The left and right sides run between the top and bottom ones
    if l > 0.0 {
        rect(&mut p, 0.0, t, l, h - b);
    }
    if r > 0.0 {
        rect(&mut p, w - r, t, w, h - b);
    }
    p
}

/// The stroke outline stored in the file (alignment, caps, joins and dashes are already in it), filled with each paint.
fn stored_stroke_ops(env: &mut Env, n: &DNode, s: &State, out: &mut Vec<DisplayOp>) {
    // The outlines are placed once for all the paints
    let stored = n.stroke_paths.iter().flatten();
    let placed: Vec<Outline> =
        stored.map(|p| Outline { path: p.path.clone(), even_odd: p.even_odd }.placed(&s.m)).collect();
    // Each visible stroke paint over every stored outline
    for p in &n.strokes {
        let Some((paint, alpha)) = paint_of(env, p, (n.width, n.height), &s.m) else { continue };
        for o in &placed {
            push_fill(env, out, s, o, (paint.clone(), alpha, blend_of(p)));
        }
    }
}

/// The clip of an inside or outside stroke: the outline, or everything but the outline.
fn stroke_clip(n: &DNode, outlines: &[Outline], page: &Arc<PdfPath>, s: &State) -> Option<Arc<Clip>> {
    // An open outline has no inside
    let align = if closed_shape(n) { n.stroke.align } else { Align::Center };
    let (path, even_odd) = match align {
        Align::Center => return s.clip.clone(),
        Align::Inside => (page.clone(), outlines.first().is_some_and(|o| o.even_odd)),
        // The outline itself in a huge square, so the even-odd rule leaves only what lies outside it
        Align::Outside => {
            let mut outside = PdfPath::default();
            rect(&mut outside, -1e5, -1e5, 1e5, 1e5);
            outside.append(page);
            (Arc::new(outside), true)
        }
    };
    Some(Arc::new(Clip { path, even_odd, parent: s.clip.clone() }))
}

/// A stroke outline in page space and the clip that keeps it to its side.
type Placement = (Arc<PdfPath>, Option<Arc<Clip>>);

/// Appends the strokes of a node: each visible stroke paint along the outline, aligned inside, centred or outside;
/// per-side weights on boxes.
fn stroke_ops(env: &mut Env, n: &DNode, outlines: &[Outline], s: &State, out: &mut Vec<DisplayOp>) {
    // A stored stroke outline is filled, not stroked
    if n.stroke_paths.is_some() && !n.strokes.is_empty() {
        stored_stroke_ops(env, n, s, out);
        return;
    }
    let st = &n.stroke;
    // Nothing to paint, or no width anywhere
    if n.strokes.is_empty() || (st.weight <= 0.0 && st.sides.is_none()) {
        return;
    }
    let k = mean_scale(&s.m);
    let boxed = matches!(n.node_type.as_str(), "rectangle" | "frame" | "component" | "instance" | "section");
    let sides = st.sides.filter(|_| boxed);
    // The page-space path and clip, made once for all the paints
    let mut made: Option<Option<Placement>> = None;
    for p in &n.strokes {
        let Some((paint, alpha)) = paint_of(env, p, (n.width, n.height), &s.m) else { continue };
        // 1. Per-side weights on a box: four filled rectangles
        if let Some(sides) = sides {
            let o = Outline::new(side_rects(n.width, n.height, sides).transform(&s.m), false);
            push_fill(env, out, s, &o, (paint, alpha, blend_of(p)));
            continue;
        }
        let ready = made.get_or_insert_with(|| {
            let path = stroke_outline(env, n, outlines).filter(|p| !p.is_empty())?;
            let page = Arc::new(path.transform(&s.m));
            let clip = stroke_clip(n, outlines, &page, s);
            Some((page, clip))
        });
        let Some((page, clip)) = ready.clone() else { continue };
        // 2. Inside and outside strokes use twice the weight, clipped to their side of the outline
        if !(room(env) && env.geometry(page.verbs().len())) {
            continue;
        }
        // The same choice of side as the clip made
        let align = if closed_shape(n) { st.align } else { Align::Center };
        let kind = OpKind::Stroke {
            path: page,
            width: st.weight * k * if align == Align::Center { 1.0 } else { 2.0 },
            cap: cap_of(env, &st.cap_start),
            join: match st.join {
                Join::Miter => 0.0,
                Join::Round => 1.0,
                Join::Bevel => 2.0,
            },
            miter: st.miter,
            dash: st.dashes.iter().map(|d| d * k).collect(),
            phase: 0.0,
            paint,
        };
        out.push(op(&State { m: s.m, clip }, alpha, blend_of(p), None, kind));
    }
}

/// The group filters of a node's effects under `m`, in the order they apply: inner shadows, layer blur, drop shadows,
/// background blur.
fn filters_of(env: &mut Env, n: &DNode, m: &Matrix, shape: Option<&Outline>) -> Vec<GroupFilter> {
    // Distances are node units, the filters take page units
    let k = mean_scale(m);
    // One list for each stage
    let (mut inner, mut layer, mut drop, mut back) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // The radius of the file is twice the Gaussian sigma
    for e in &n.effects {
        match *e {
            DEffect::InnerShadow(d) => inner.push(GroupFilter::InnerShadow {
                dx: d.dx * k,
                dy: d.dy * k,
                sigma: (d.radius / 2.0) * k,
                spread: d.spread * k,
                color: bytes(d.color),
                opacity: d.color.a,
                blend: d.blend,
            }),
            DEffect::LayerBlur { radius } => layer.push(GroupFilter::Blur { sigma: (radius / 2.0) * k }),
            DEffect::DropShadow(d) => drop.push(GroupFilter::Shadow {
                dx: d.dx * k,
                dy: d.dy * k,
                sigma: (d.radius / 2.0) * k,
                color: bytes(d.color),
                opacity: d.color.a,
                blend: d.blend,
                spread: d.spread * k,
                knockout: !d.show_behind,
            }),
            // What is behind the shape is blurred
            DEffect::BackgroundBlur { radius: r } | DEffect::Glass { frost: r } => {
                if let Some(shape) = shape.filter(|o| env.geometry(o.path.verbs().len())) {
                    let path = Arc::new(shape.path.transform(m));
                    let sigma = (r / 2.0) * k;
                    back.push(GroupFilter::BackdropBlur { sigma, shape: path, even_odd: shape.even_odd });
                }
            }
            DEffect::Other => {}
        }
    }
    // The order the reference applies them in
    [inner, layer, drop, back].concat()
}

/// Black fills of a node's silhouette (its shape, or its children's for groups and booleans), for coverage planes.
fn silhouette(env: &mut Env, n: &DNode, s: &State, out: &mut Vec<DisplayOp>, depth: u32) {
    // Hidden, already on the path, too deep or over budget
    let key = id_key(n.id);
    if !n.visible || env.path.contains(&key) || depth > MAX_DEPTH || env.ops > MAX_OPS || !env.visit(1) {
        return;
    }
    let here = State { m: multiply(&n.transform, &s.m), clip: s.clip.clone() };
    let stored = n.fill_paths.as_ref().is_some_and(|p| !p.is_empty());
    // A nested boolean makes its combined shape (black); a group is the union of its members
    if n.node_type == "booleanOp" && !stored {
        env.path.push(key);
        boolean_op(env, n, &here, out, depth, true);
        env.path.pop();
        return;
    }
    // The members are drawn under the group transform
    if n.node_type == "group" {
        if !env.visit(n.children.len()) {
            return;
        }
        env.path.push(key);
        let doc = env.doc;
        for c in n.children.iter().filter_map(|&id| doc.nodes.get(id)) {
            silhouette(env, c, &here, out, depth.saturating_add(1));
        }
        env.path.pop();
        return;
    }
    // A plain shape is its own silhouette, whatever its paints
    for o in fill_outlines(env, n) {
        push_fill(env, out, s, &o.placed(&here.m), (Paint::Rgb([0, 0, 0]), 1.0, BlendMode::Normal));
    }
}

/// A boolean node: its operands' coverage combined, the node's fills drawn through it. `black` draws the result as black
/// (for an enclosing boolean).
fn boolean_op(env: &mut Env, n: &DNode, s: &State, out: &mut Vec<DisplayOp>, depth: u32, black: bool) {
    // The operands are charged before they are walked
    if !env.visit(n.children.len()) {
        return;
    }
    let doc = env.doc;
    let bare = State { m: s.m, clip: None };
    // 1. Operands: the children, each as black silhouette ops under the boolean's own matrix
    let mut operands = Vec::new();
    for c in n.children.iter().filter_map(|&id| doc.nodes.get(id)).filter(|c| c.visible) {
        let mut ops = Vec::new();
        silhouette(env, c, &bare, &mut ops, depth.saturating_add(1));
        if !ops.is_empty() {
            operands.push(ops);
        }
    }
    // Without operands there is nothing to show
    if operands.is_empty() {
        return;
    }
    // 2. Content: the node's fills over its box (or black for a nested boolean)
    let lb = local_box(env, n, depth).unwrap_or([0.0, 0.0, n.width, n.height]);
    let mut whole = PdfPath::default();
    rect(&mut whole, lb[0], lb[1], lb[2], lb[3]);
    let whole = Outline::new(whole.transform(&s.m), false);
    let mut content = Vec::new();
    if black {
        let kind = OpKind::Fill { path: whole.path.clone(), even_odd: false, paint: Paint::Rgb([0, 0, 0]) };
        content.push(op(&bare, 1.0, BlendMode::Normal, None, kind));
    } else {
        // Image paints are not used on a boolean
        for p in &n.fills {
            let size = (lb[2] - lb[0], lb[3] - lb[1]);
            let Some((paint, alpha)) = paint_of(env, p, size, &s.m) else { continue };
            let kind = OpKind::Fill { path: whole.path.clone(), even_odd: false, paint };
            content.push(op(&bare, alpha, blend_of(p), None, kind));
        }
    }
    // Without a paint the result is invisible
    if content.is_empty() {
        return;
    }
    if room(env) {
        let kind = OpKind::Boolean { op: n.op, operands, content, bounds: Some(page_box(lb, &s.m)) };
        out.push(op(s, 1.0, BlendMode::Normal, None, kind));
    }
}

/// Lowers the children of `n` in order; a mask child masks the siblings above it.
fn lower_children(env: &mut Env, n: &DNode, s: &State, out: &mut Vec<DisplayOp>, depth: u32) {
    if !env.visit(n.children.len()) {
        return;
    }
    // Ids that lead nowhere are passed over
    let doc = env.doc;
    let kids: Vec<&DNode> = n.children.iter().filter_map(|&id| doc.nodes.get(id)).collect();
    let next = depth.saturating_add(1);
    let mut rest = kids.into_iter();
    // Bottom to top
    while let Some(c) = rest.next() {
        if !c.is_mask {
            lower_node(env, c, s, out, next);
            continue;
        }
        // A mask node: everything above it in this parent is drawn through its alpha
        let bare = State { m: s.m, clip: None };
        let mut mask_ops = Vec::new();
        if c.visible {
            silhouette(env, c, &bare, &mut mask_ops, next);
        }
        let mut inner = Vec::new();
        for above in rest.by_ref() {
            lower_node(env, above, &bare, &mut inner, next);
        }
        // The mask applies only where something lies above it
        if !inner.is_empty() {
            let mask = SoftMask { luminosity: false, ops: mask_ops, backdrop: [0, 0, 0], invert: false, bounds: None };
            let kind = OpKind::Group { ops: inner, filters: Vec::new(), bounds: None };
            out.push(op(s, 1.0, BlendMode::Normal, Some(Arc::new(mask)), kind));
        }
    }
}

/// Text as the file laid it out: the lines as text runs, then each part's glyph outlines filled with its paints.
fn stored_text(env: &mut Env, n: &DNode, t: &DStoredText, s: &State, out: &mut Vec<DisplayOp>) {
    let [a, b, c, d, e, f] = s.m;
    // 1. Runs for search and copy (only for placements without rotation or mirroring)
    if b.abs() <= 1e-6 && c.abs() <= 1e-6 && a > 0.0 && d > 0.0 {
        for l in &t.lines {
            // The edges are copied for every screen that shows the line
            if !env.geometry(l.edges.len().saturating_add(l.text.len())) {
                break;
            }
            let edges: Vec<f64> = l.edges.iter().map(|x| x * a + e).collect();
            let x0 = edges.first().copied().unwrap_or(l.x * a + e);
            let x1 = edges.last().copied().unwrap_or(x0);
            let rect = vd_contracts::RectPt { x: x0, y: l.y * d + f, w: x1 - x0, h: l.h * d };
            env.runs.push(vd_contracts::TextRun { rect, turn: None, text: l.text.clone(), edges_pt: edges });
        }
    }
    // 2. Outlines: every part under the node's matrix, one fill op per paint
    for part in &t.parts {
        if part.path.is_empty() || !env.geometry(part.path.verbs().len()) {
            continue;
        }
        let page = Outline::new(part.path.transform(&s.m), false);
        for p in part.fills.as_ref().unwrap_or(&n.fills) {
            if let Some((paint, alpha)) = paint_of(env, p, (n.width, n.height), &s.m) {
                push_fill(env, out, s, &page, (paint, alpha, blend_of(p)));
            }
        }
    }
}

/// Glyph outlines as one path per fill paint, with the lines as text runs.
fn drawn_text(env: &mut Env, n: &DNode, t: &DText, s: &State, out: &mut Vec<DisplayOp>) {
    // Each character costs a layout step
    if !env.geometry(t.characters.len().min(MAX_CHARS)) {
        return;
    }
    // Laid out once for the runs and the outlines
    let lines = layout_text(env.fonts, t, n.width, n.height);
    env.runs.extend(text_runs(t, &lines, n.width, &s.m));
    let path = text_outline(env.fonts, t, &lines, n.width);
    if path.is_empty() {
        return;
    }
    let page = Outline::new(path.transform(&s.m), false);
    for p in &n.fills {
        if let Some((paint, alpha)) = paint_of(env, p, (n.width, n.height), &s.m) {
            push_fill(env, out, s, &page, (paint, alpha, blend_of(p)));
        }
    }
}

/// The body of a node: shape fills, children (clipped for frames that clip), strokes; text and booleans have their own.
fn lower_body(env: &mut Env, n: &DNode, outlines: &[Outline], s: &State, out: &mut Vec<DisplayOp>, depth: u32) {
    // A group is only its members
    if n.node_type == "group" {
        lower_children(env, n, s, out, depth);
        return;
    }
    let stored = n.fill_paths.as_ref().is_some_and(|p| !p.is_empty());
    if n.node_type == "booleanOp" && !stored {
        boolean_op(env, n, s, out, depth, false);
        return;
    }
    // Text is drawn as glyphs, not as its box
    if let Some(t) = n.text.as_ref().filter(|_| n.node_type == "text") {
        match &t.stored {
            Some(laid) => stored_text(env, n, laid, s, out),
            None => drawn_text(env, n, t, s, out),
        }
        return;
    }
    fill_ops(env, n, outlines, s, out);
    // Children draw over the fills; a clipping frame cuts them to its shape (the operands of a stored boolean are inside
    // its shape already)
    if !n.children.is_empty() && !(n.node_type == "booleanOp" && stored) {
        let mut inner = s.clone();
        if let Some(first) = outlines.first().filter(|_| n.clip) {
            let path = Arc::new(first.path.transform(&s.m));
            inner.clip = Some(Arc::new(Clip { path, even_odd: first.even_odd, parent: s.clip.clone() }));
        }
        lower_children(env, n, &inner, out, depth);
    }
    stroke_ops(env, n, outlines, s, out);
}

/// Lowers one node (and its subtree) into `out`.
fn lower_node(env: &mut Env, n: &DNode, s: &State, out: &mut Vec<DisplayOp>, depth: u32) {
    // 1. Skipped: hidden, export slices, pages, fully transparent, a node already on the path (a cycle), too deep,
    //    over budget
    let key = id_key(n.id);
    let kind = n.node_type.as_str();
    if !n.visible || kind == "slice" || kind == "page" || n.opacity <= 0.0 {
        return;
    }
    if env.path.contains(&key) || depth > MAX_DEPTH || env.failed || env.ops > MAX_OPS || !env.visit(1) {
        return;
    }
    env.path.push(key);
    let here = State { m: multiply(&n.transform, &s.m), clip: s.clip.clone() };
    let outlines = fill_outlines(env, n);
    let filters = filters_of(env, n, &here.m, outlines.first());
    // 2. Plain nodes draw straight into the list; opacity, a blend mode or effects make an isolated group
    if n.opacity >= 1.0 && n.blend == BlendMode::Normal && filters.is_empty() {
        lower_body(env, n, &outlines, &here, out, depth);
    } else {
        let mut inner = Vec::new();
        lower_body(env, n, &outlines, &State { m: here.m, clip: None }, &mut inner, depth);
        if !inner.is_empty() {
            let bounds = local_box(env, n, depth).map(|b| page_box(b, &here.m));
            let group = OpKind::Group { ops: inner, filters, bounds };
            out.push(op(s, n.opacity, n.blend, None, group));
        }
    }
    env.path.pop();
}

/// The box of a screen on its canvas: the node's box under its own transform.
pub(crate) fn screen_box(n: &DNode) -> Box4 {
    page_box([0.0, 0.0, n.width, n.height], &n.transform)
}

/// Lowers a screen: the page's canvas colour, then the node under a matrix that puts its box's corner at the origin.
pub(crate) fn lower_screen(env: &mut Env, page: &DNode, node: &DNode) -> PageDisplay {
    let b = screen_box(node);
    let (width, height) = (b[2] - b[0], b[3] - b[1]);
    // The screen corner moves to the origin
    let s = State { m: [1.0, 0.0, 0.0, 1.0, -b[0], -b[1]], clip: None };
    let mut ops = Vec::new();
    // The canvas colour first (frames with rounded corners show it), then the screen itself
    if let Some(bg) = page.background.filter(|c| c.a > 0.0) {
        let mut r = PdfPath::default();
        rect(&mut r, 0.0, 0.0, width, height);
        let kind = OpKind::Fill { path: Arc::new(r), even_odd: false, paint: Paint::Rgb(bytes(bg)) };
        ops.push(op(&s, bg.a, BlendMode::Normal, None, kind));
    }
    lower_node(env, node, &s, &mut ops, 0);
    PageDisplay { width, height, ops }
}
