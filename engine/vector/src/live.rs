//! Live objects evaluated when drawn: blends (steps interpolated between key objects), repeats (placed copies of source
//! art) and envelope warps (paths bent by a warp style).
// Ported: $SRC packages/engine-ts/src/vector/live.ts
// Engine: $VECTORCRAFT doc::blend, doc::pattern (repeat_transforms, reflect_about), doc::live::{envelope, warp}

use std::sync::{Arc, OnceLock};

use vd_engine_base::js;
use vd_engine_pdf::geometry::{IDENTITY, Matrix, apply_matrix, invert_matrix, multiply};

use crate::budget::Budget;
use crate::color::{Rgb01, mix_colors};
use crate::json::Json;
use crate::model::{
    BoxPt, Ease, ItemKind, VAnchor, VBlendSpec, VGeom, VGradient, VItem, VKind, VNode, VPaint, VPath, VRepeat,
    VSpacing, VStop, VSubPath,
};
use crate::paths::{cubic_at, high, low, map_path, path_bounds, segments, union_box};

/// Most blend steps drawn in one blend object.
pub const MAX_BLEND_STEPS: usize = 2_000;
/// Most repeat instances drawn on one artboard.
pub const MAX_REPEAT_INSTANCES: usize = 5_000;
/// Anchors `grow` may insert into one subpath.
const MAX_GROWN: u32 = 20_000;

/// Records an approximated feature.
pub type Note<'a> = dyn FnMut(&str) + 'a;

// ---- path interpolation -------------------------------------------------------------------------------------------

/// Splits the segment between two anchors at its middle: both ends with their handles cut, and the new anchor.
fn split_middle(a: VAnchor, b: VAnchor) -> (VAnchor, VAnchor, VAnchor) {
    let mid = |p: f64, q: f64| (p + q) / 2.0;
    // De Casteljau at one half
    let (ax, ay) = (mid(a.x, a.ox), mid(a.y, a.oy));
    let (bx, by) = (mid(a.ox, b.ix), mid(a.oy, b.iy));
    let (cx, cy) = (mid(b.ix, b.x), mid(b.iy, b.y));
    let (ix, iy, ox, oy) = (mid(ax, bx), mid(ay, by), mid(bx, cx), mid(by, cy));
    // The new anchor is the curve's middle point
    let new = VAnchor { x: mid(ix, ox), y: mid(iy, oy), ix, iy, ox, oy };
    (VAnchor { ox: ax, oy: ay, ..a }, new, VAnchor { ix: cx, iy: cy, ..b })
}

/// The longest segment by chord.
fn longest(anchors: &[VAnchor], segs: usize) -> usize {
    let (mut best, mut best_len) = (0, -1.0);
    // Chord length, not arc length
    for (i, (a, b)) in anchors.iter().zip(anchors.iter().cycle().skip(1)).take(segs).enumerate() {
        let len = js::hypot(b.x - a.x, b.y - a.y);
        // The first of equal chords wins
        if len > best_len {
            (best, best_len) = (i, len);
        }
    }
    best
}

/// The subpath with anchors inserted (halving the longest chord) until it has `n` anchors.
fn grow(sp: &VSubPath, n: usize) -> VSubPath {
    let mut anchors = sp.anchors.clone();
    let mut guard = 0u32;
    while anchors.len() < n && guard < MAX_GROWN {
        guard = guard.saturating_add(1);
        let segs = if sp.closed { anchors.len() } else { anchors.len().saturating_sub(1) };
        // A lone anchor is repeated
        if segs == 0 {
            let Some(&last) = anchors.last() else { break };
            anchors.push(last);
            continue;
        }
        let best = longest(&anchors, segs);
        // The closing segment goes back to the first anchor
        let next = if best.saturating_add(1) < anchors.len() { best.saturating_add(1) } else { 0 };
        let (Some(&a), Some(&b)) = (anchors.get(best), anchors.get(next)) else { break };
        let (a2, m, b2) = split_middle(a, b);
        if let Some(slot) = anchors.get_mut(best) {
            *slot = a2;
        }
        if let Some(slot) = anchors.get_mut(next) {
            *slot = b2;
        }
        // The new anchor goes between them (at the end for the closing segment)
        anchors.insert(best.saturating_add(1), m);
    }
    VSubPath { anchors, closed: sp.closed }
}

/// Signed area of the anchor polygon (its sign tells the winding).
fn area(sp: &VSubPath) -> f64 {
    let pairs = sp.anchors.iter().zip(sp.anchors.iter().cycle().skip(1));
    pairs.fold(0.0, |a, (p, q)| a + (p.x * q.y - q.x * p.y)) / 2.0
}

/// The subpath walked the other way, the first anchor kept first.
fn reverse_closed(sp: &VSubPath) -> VSubPath {
    let mut anchors: Vec<VAnchor> =
        sp.anchors.iter().rev().map(|a| VAnchor { x: a.x, y: a.y, ix: a.ox, iy: a.oy, ox: a.ix, oy: a.iy }).collect();
    // Reversing swaps the handles; the old first anchor goes back to the front
    if !anchors.is_empty() {
        anchors.rotate_right(1);
    }
    VSubPath { anchors, closed: sp.closed }
}

/// Anchors scaled into the unit box around their centre.
fn normalised(sp: &VSubPath) -> Vec<(f64, f64)> {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    // The anchors' own box
    for a in &sp.anchors {
        let [x0, y0, x1, y1] = b;
        b = [low(x0, a.x), low(y0, a.y), high(x1, a.x), high(y1, a.y)];
    }
    let [x0, y0, x1, y1] = b;
    // Size and place are taken out so only the shape is compared
    let (cx, cy, s) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, high(high(x1 - x0, y1 - y0), 1e-9));
    sp.anchors.iter().map(|a| ((a.x - cx) / s, (a.y - cy) / s)).collect()
}

/// The rotation of `b`'s anchors that best matches `a`'s.
fn best_rotation(a: &VSubPath, b: &VSubPath) -> usize {
    let (qa, qb) = (normalised(a), normalised(b));
    let m = qa.len().min(qb.len());
    // A single anchor has one rotation
    if m < 2 {
        return 0;
    }
    // Sum of squared distances at one rotation
    let cost = |s: usize| {
        let turned = qb.iter().take(m).cycle().skip(s);
        qa.iter().take(m).zip(turned).fold(0.0, |c, (p, q)| c + ((p.0 - q.0) * (p.0 - q.0) + (p.1 - q.1) * (p.1 - q.1)))
    };
    // Very long paths try every few rotations only
    let stride = m.div_ceil(512).max(1);
    let (mut best, mut best_cost) = (0, f64::INFINITY);
    for s in (0..m).step_by(stride) {
        let c = cost(s);
        if c < best_cost {
            (best, best_cost) = (s, c);
        }
    }
    best
}

/// Two paths matched anchor to anchor, ready to interpolate.
#[derive(Debug, Default)]
pub struct PathPair {
    pub a: Vec<VSubPath>,
    pub b: Vec<VSubPath>,
}

/// The centre of a path's box.
fn centre(p: &VPath) -> (f64, f64) {
    path_bounds(p, &IDENTITY).map_or((0.0, 0.0), |[x0, y0, x1, y1]| ((x0 + x1) / 2.0, (y0 + y1) / 2.0))
}

/// A subpath collapsed to one point, with as many anchors as `like`.
fn collapsed(like: &VSubPath, (x, y): (f64, f64)) -> VSubPath {
    let a = VAnchor { x, y, ix: x, iy: y, ox: x, oy: y };
    VSubPath { anchors: vec![a; like.anchors.len().max(1)], closed: like.closed }
}

/// Matches the subpaths of two paths: equal anchor counts, same winding, best-aligned start.
#[must_use]
pub fn path_pair(a: &VPath, b: &VPath) -> PathPair {
    let (ca, cb) = (centre(a), centre(b));
    let mut pair = PathPair::default();
    for i in 0..a.subpaths.len().max(b.subpaths.len()) {
        // A missing partner is a point at the other path's centre
        let (mut sa, mut sb) = match (a.subpaths.get(i), b.subpaths.get(i)) {
            (Some(x), Some(y)) => (x.clone(), y.clone()),
            (Some(x), None) => (x.clone(), collapsed(x, cb)),
            (None, Some(y)) => (collapsed(y, ca), y.clone()),
            (None, None) => continue,
        };
        // Closed pairs walk the same way round and start at the best-matching anchor
        let closed = sa.closed && sb.closed && sa.anchors.len() > 2 && sb.anchors.len() > 2;
        if closed && area(&sa) * area(&sb) < 0.0 {
            sb = reverse_closed(&sb);
        }
        // Anchors are inserted into the shorter one
        let m = sa.anchors.len().max(sb.anchors.len());
        (sa, sb) = (grow(&sa, m), grow(&sb, m));
        if closed {
            let r = best_rotation(&sa, &sb);
            let turn = r.min(sb.anchors.len());
            sb.anchors.rotate_left(turn);
        }
        pair.a.push(sa);
        pair.b.push(sb);
    }
    pair
}

/// The interpolated path at `t` (0 is `a`, 1 is `b`).
#[must_use]
pub fn lerp_pair(p: &PathPair, t: f64) -> VPath {
    let l = |x: f64, y: f64| x + (y - x) * t;
    // Point and both handles move together
    let anchor = |(x, y): (&VAnchor, &VAnchor)| VAnchor {
        x: l(x.x, y.x),
        y: l(x.y, y.y),
        ix: l(x.ix, y.ix),
        iy: l(x.iy, y.iy),
        ox: l(x.ox, y.ox),
        oy: l(x.oy, y.oy),
    };
    // The closed flag follows the nearer key
    let sub = |(sa, sb): (&VSubPath, &VSubPath)| VSubPath {
        closed: if t < 0.5 { sa.closed } else { sb.closed },
        anchors: sa.anchors.iter().zip(&sb.anchors).map(anchor).collect(),
    };
    VPath { subpaths: p.a.iter().zip(&p.b).map(sub).collect() }
}

// ---- appearance interpolation -------------------------------------------------------------------------------------

/// Two gradients of one kind and stop count, mixed stop by stop; the placement interpolates when both have one.
fn lerp_gradient(a: (&VGradient, Option<VGeom>, f64), b: (&VGradient, Option<VGeom>, f64), t: f64, tc: f64) -> VPaint {
    // Stops follow the colour easing
    let stops: Vec<VStop> =
        a.0.stops
            .iter()
            .zip(b.0.stops.iter())
            .map(|(s, o)| VStop {
                offset: s.offset + (o.offset - s.offset) * tc,
                color: mix_colors(s.color, o.color, tc, false),
                opacity: s.opacity + (o.opacity - s.opacity) * tc,
                midpoint: s.midpoint + (o.midpoint - s.midpoint) * tc,
            })
            .collect();
    let l = |p: f64, q: f64| p + (q - p) * t;
    // The placement follows the position; a focal point is not carried
    let geom = a.1.zip(b.1).map(|(g, h)| VGeom {
        sx: l(g.sx, h.sx),
        sy: l(g.sy, h.sy),
        ex: l(g.ex, h.ex),
        ey: l(g.ey, h.ey),
        aspect: l(g.aspect, h.aspect),
        focal: None,
    });
    // Kind and mixing method are the first key's
    let gradient = VGradient { stops: stops.into(), ..a.0.clone() };
    VPaint::Gradient { gradient, geom, angle: a.2 + (b.2 - a.2) * tc }
}

/// Solid with solid and like gradient with like gradient interpolate; anything else takes the nearer key's paint.
fn lerp_paint(a: &VPaint, b: &VPaint, t: f64, tc: f64) -> VPaint {
    // Like pairs with like
    match (a, b) {
        (VPaint::Solid(x), VPaint::Solid(y)) => VPaint::Solid(mix_colors(*x, *y, tc, false)),
        (
            VPaint::Gradient { gradient: g, geom: gg, angle: ga },
            VPaint::Gradient { gradient: h, geom: hg, angle: ha },
        ) if g.kind == h.kind && g.stops.len() == h.stops.len() => lerp_gradient((g, *gg, *ga), (h, *hg, *ha), t, tc),
        // No common form to mix
        _ => if tc < 0.5 { a } else { b }.clone(),
    }
}

/// Appearance stacks item by item; items of another kind or missing on one side come from the nearer key.
fn lerp_items(a: &[VItem], b: &[VItem], t: f64, tc: f64) -> Vec<VItem> {
    let mut out = Vec::new();
    // Stacks are matched by position, bottom first
    for i in 0..a.len().max(b.len()) {
        let nearer = if tc < 0.5 { a.get(i) } else { b.get(i) };
        let (Some(x), Some(y)) = (a.get(i), b.get(i)) else {
            out.extend(nearer.cloned());
            continue;
        };
        let Some(pick) = nearer else { continue };
        // A fill cannot turn into a stroke
        if x.kind != y.kind {
            out.push(pick.clone());
            continue;
        }
        let l = |p: f64, q: f64| p + (q - p) * tc;
        let mut item = pick.clone();
        // Paint, opacity and stroke width interpolate
        item.paint = lerp_paint(&x.paint, &y.paint, t, tc);
        item.opacity = l(x.opacity, y.opacity);
        if let (Some(p), Some(q), Some(s)) = (&x.stroke, &y.stroke, item.stroke.as_mut()) {
            s.width = l(p.width, q.width);
        }
        out.push(item);
    }
    out
}

// ---- nodes: path of a key, bounds, step counts --------------------------------------------------------------------

/// The path and fill rule of a path or compound key; compound members are merged.
fn node_path(n: &VNode) -> Option<(VPath, bool)> {
    // Only shapes have an outline to interpolate
    match &n.kind {
        VKind::Path { path, even_odd, .. } => Some(((**path).clone(), *even_odd)),
        // Every member's subpaths, in order
        VKind::Compound { children, even_odd } => {
            let subpaths = children.iter().flat_map(|c| match &c.kind {
                VKind::Path { path, .. } => path.subpaths.clone(),
                _ => Vec::new(),
            });
            Some((VPath { subpaths: subpaths.collect() }, *even_odd))
        }
        _ => None,
    }
}

/// Bounds of a node's geometry (paths, compounds, groups, layers) in the frame `m` leads to.
#[must_use]
pub fn node_box_in(n: &VNode, m: &Matrix) -> Option<BoxPt> {
    // Images, text and live objects have no geometry here
    match &n.kind {
        VKind::Path { path, .. } => path_bounds(path, m),
        // A container covers its members
        VKind::Compound { children, .. } | VKind::Group { children, .. } | VKind::Layer { children, .. } => {
            children.iter().fold(None, |acc, c| union_box(acc, node_box_in(c, m)))
        }
        _ => None,
    }
}

/// Bounds of a node's geometry in document space.
#[must_use]
pub fn node_box(n: &VNode) -> Option<BoxPt> {
    node_box_in(n, &IDENTITY)
}

/// `node_box_in` for the live objects, which symbols and repeats visit again and again: every node and anchor passed is
/// paid for, and a spent budget ends the walk (noted).
fn box_within(n: &VNode, m: &Matrix, budget: &mut Budget, note: &mut Note) -> Option<BoxPt> {
    // The node itself first
    if !budget.visit(1) {
        note("ops-capped");
        return None;
    }
    // Then what it holds
    match &n.kind {
        VKind::Path { path, .. } => {
            let anchors =
                path.subpaths.iter().map(|s| (s.anchors.len() as u64).saturating_add(1)).fold(0, u64::saturating_add);
            if !budget.geometry(anchors) {
                note("ops-capped");
                return None;
            }
            path_bounds(path, m)
        }
        // A container covers its members
        VKind::Compound { children, .. } | VKind::Group { children, .. } | VKind::Layer { children, .. } => {
            children.iter().fold(None, |acc, c| union_box(acc, box_within(c, m, budget, note)))
        }
        _ => None,
    }
}

/// Largest difference between two paints' colours (0..1); `None` when they cannot be compared.
fn paint_difference(a: &VPaint, b: &VPaint) -> Option<f64> {
    // The widest channel difference
    let d = |p: Rgb01, q: Rgb01| p.iter().zip(q).fold(0.0, |m, (p, q)| high(m, (p - q).abs()));
    // Patterns and mixed kinds cannot be measured
    match (a, b) {
        (VPaint::None, VPaint::None) => Some(0.0),
        (VPaint::Solid(x), VPaint::Solid(y)) => Some(d(*x, *y)),
        (VPaint::Gradient { gradient: g, .. }, VPaint::Gradient { gradient: h, .. })
            if g.stops.len() == h.stops.len() =>
        {
            Some(g.stops.iter().zip(h.stops.iter()).fold(0.0, |m, (s, o)| high(m, d(s.color, o.color))))
        }
        _ => None,
    }
}

/// The colour distance between two key objects over their top fill and stroke.
fn color_distance(a: &VNode, b: &VNode) -> Option<f64> {
    // The topmost visible item of a kind is what shows
    let top = |n: &VNode, kind: ItemKind| {
        let found = n.items.iter().rev().find(|i| i.kind == kind && i.visible);
        found.map_or(VPaint::None, |i| i.paint.clone())
    };
    // Both layers must be comparable
    let fill = paint_difference(&top(a, ItemKind::Fill), &top(b, ItemKind::Fill))?;
    let stroke = paint_difference(&top(a, ItemKind::Stroke), &top(b, ItemKind::Stroke))?;
    Some(high(fill, stroke))
}

/// Steps from how far the boxes of two same-coloured keys are apart relative to their size.
fn spatial_steps([a0, a1, a2, a3]: BoxPt, [b0, b1, b2, b3]: BoxPt) -> f64 {
    // The mean size of the two boxes
    let (w0, h0) = ((a2 - a0 + b2 - b0) / 2.0, (a3 - a1 + b3 - b1) / 2.0);
    // A flat box borrows its other side
    let w = if w0 > 1e-9 {
        w0
    } else if h0 > 1e-9 {
        h0
    } else {
        1.0
    };
    let h = if h0 > 1e-9 {
        h0
    } else if w0 > 1e-9 {
        w0
    } else {
        1.0
    };
    // How many sizes apart the edges are
    let q = high(high((a0 - b0).abs(), (a2 - b2).abs()) / w, high((a1 - b1).abs(), (a3 - b3).abs()) / h);
    if q.is_finite() { ((q + 0.5).floor() - 1.0).clamp(1.0, 1000.0) } else { 1.0 }
}

/// Steps between two keys by spacing. `len` is the distance between the key centres or along the spine.
fn step_count(a: &VNode, b: &VNode, spacing: VSpacing, len: f64, budget: &mut Budget, note: &mut Note) -> f64 {
    // A fixed count or a spacing needs no colours
    match spacing {
        VSpacing::Steps(n) => return n.clamp(1.0, 1000.0),
        VSpacing::Distance(d) => return high(0.0, js::round(len / high(0.01, d)) - 1.0).min(1000.0),
        VSpacing::Smooth => {}
    }
    // Smooth colour: one step per level of colour difference, never denser than the objects' spacing
    let boxes = box_within(a, &IDENTITY, budget, note).zip(box_within(b, &IDENTITY, budget, note));
    let distance = color_distance(a, b).filter(|d| d * 255.0 > 1e-3);
    let Some(d) = distance else { return boxes.map_or(1.0, |(ba, bb)| spatial_steps(ba, bb)) };
    let levels = (255.0 * d - 0.5 - 1e-4).ceil().clamp(1.0, 254.0);
    let Some((ba, bb)) = boxes else { return levels };
    let ([a0, a1, a2, a3], [b0, b1, b2, b3]) = (ba, bb);
    let apart = high(((a0 + a2) / 2.0 - (b0 + b2) / 2.0).abs(), ((a1 + a3) / 2.0 - (b1 + b3) / 2.0).abs());
    let reach = [a2 - a0, a3 - a1, b2 - b0, b3 - b1].into_iter().fold(apart, high);
    low(levels, (8.0 * reach + 0.5).floor().clamp(1.0, 254.0))
}

/// The easing of positions: a monotone curve blended with even spacing by the ramp.
fn ease(spec: &VBlendSpec, u: f64) -> f64 {
    let x = u.clamp(0.0, 1.0);
    // The monotone curves of the four kinds
    let e = match spec.ease {
        Ease::In => x * x,
        Ease::Out => x * (2.0 - x),
        Ease::InOut => x * x * (3.0 - 2.0 * x),
        Ease::OutIn if x < 0.5 => 2.0 * x * (1.0 - x),
        Ease::OutIn => 0.5 + 2.0 * (x - 0.5) * (x - 0.5),
    };
    // No ramp leaves the spacing even
    x + spec.ramp * (e - x)
}

// ---- spines -------------------------------------------------------------------------------------------------------

/// A polyline with cumulative lengths, to place steps by arc length.
struct Rail {
    pts: Vec<(f64, f64)>,
    cum: Vec<f64>,
}

/// Flattens the first subpath of a path, 16 points per segment.
fn rail_of(path: &VPath, budget: &mut Budget) -> Option<Rail> {
    let sp = path.subpaths.first().filter(|s| s.anchors.len() >= 2)?;
    if !budget.geometry((sp.anchors.len() as u64).saturating_mul(16)) {
        return None;
    }
    let mut pts: Vec<(f64, f64)> = sp.anchors.first().map(|a| (a.x, a.y)).into_iter().collect();
    // Sixteen chords per curve
    for (a, b) in segments(sp) {
        pts.extend((1..=16u32).map(|k| cubic_at(a, b, f64::from(k) / 16.0)));
    }
    let mut cum = vec![0.0];
    let mut total = 0.0;
    // Running length at each point
    for (p, q) in pts.iter().zip(pts.iter().skip(1)) {
        total += js::hypot(q.0 - p.0, q.1 - p.1);
        cum.push(total);
    }
    Some(Rail { pts, cum })
}

impl Rail {
    fn total(&self) -> f64 {
        self.cum.last().copied().unwrap_or(0.0)
    }

    /// The point and tangent angle at arc length `s`, clamped to the ends.
    fn at(&self, s: f64) -> (f64, f64, f64) {
        let target = low(self.total(), high(0.0, s));
        // The first piece whose end reaches the target
        let last = self.cum.len().saturating_sub(1);
        let i = self.cum.partition_point(|&c| c < target).clamp(1, last.max(1));
        // Between the two points around the target, with that chord's direction
        let before = i.saturating_sub(1);
        let (Some(&a), Some(&b)) = (self.pts.get(before), self.pts.get(i)) else { return (0.0, 0.0, 0.0) };
        let (c0, c1) = (self.cum.get(before).copied().unwrap_or(0.0), self.cum.get(i).copied().unwrap_or(0.0));
        let u = (target - c0) / high(1e-9, c1 - c0);
        (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u, js::atan2(b.1 - a.1, b.0 - a.0))
    }
}

// ---- blend --------------------------------------------------------------------------------------------------------

/// A node made by a live object: fresh geometry, no mask and no effects.
fn made(path: VPath, even_odd: bool, items: Vec<VItem>, opacity: f64, like: &VNode) -> VNode {
    VNode {
        visible: true,
        opacity,
        blend: like.blend,
        isolate: like.isolate,
        items: items.into(),
        // A step carries the key's blend and isolation only
        effects: Arc::default(),
        mask: None,
        kind: VKind::Path { path: Arc::new(path), even_odd, clipping: false, guide: false },
        // Its box is measured afresh
        measured: OnceLock::new(),
    }
}

/// Moves and turns a path so its box centre sits at (x, y).
fn place_path(p: &VPath, x: f64, y: f64, turn: f64) -> VPath {
    let Some([x0, y0, x1, y1]) = path_bounds(p, &IDENTITY) else { return p.clone() };
    let (cx, cy, c, s) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, js::cos(turn), js::sin(turn));
    map_path(p, |px, py| (x + (px - cx) * c - (py - cy) * s, y + (px - cx) * s + (py - cy) * c))
}

/// The rail steps are placed on, with each key's position on it.
struct Spine {
    rail: Rail,
    keys: Vec<f64>,
}

/// An explicit spine spreads the keys evenly; the line through the key centres places them by their distances.
fn spine_of(spec: &VBlendSpec, centres: &[(f64, f64)], budget: &mut Budget, note: &mut Note) -> Option<Spine> {
    // Without a spine or alignment the steps stay where they interpolate to
    if spec.spine.is_none() && !spec.align_to_path {
        return None;
    }
    let through = || {
        let anchors = centres.iter().map(|&(x, y)| VAnchor { x, y, ix: x, iy: y, ox: x, oy: y }).collect();
        VPath { subpaths: vec![VSubPath { anchors, closed: false }] }
    };
    let rail = match &spec.spine {
        Some(spine) => rail_of(spine, budget),
        None => rail_of(&through(), budget),
    };
    // A spine of fewer than two points places nothing
    let Some(rail) = rail else {
        if spec.spine.is_some() {
            note("blend-spine");
        }
        return None;
    };
    // The first key sits at the start
    let mut keys = vec![0.0];
    let gaps = centres.len().saturating_sub(1);
    let mut along = 0.0;
    // One position for each key
    for (i, (c, next)) in centres.iter().zip(centres.iter().skip(1)).enumerate() {
        along += js::hypot(next.0 - c.0, next.1 - c.1);
        let even = (rail.total() * (i.saturating_add(1) as f64)) / (gaps as f64);
        keys.push(if spec.spine.is_some() { even } else { along });
    }
    Some(Spine { rail, keys })
}

/// The work matching two paths may take: inserting anchors, then trying rotations.
fn pair_work(a: &VPath, b: &VPath) -> u64 {
    let mut work = 0u64;
    // Subpath by subpath
    for i in 0..a.subpaths.len().max(b.subpaths.len()) {
        let len = |p: &VPath| p.subpaths.get(i).map_or(0, |s| s.anchors.len()) as u64;
        let (x, y) = (len(a), len(b));
        let m = x.max(y);
        // Each inserted anchor rescans the chords
        let inserted = if x == 0 || y == 0 { 0 } else { x.abs_diff(y).min(u64::from(MAX_GROWN)) };
        work = work.saturating_add(inserted.saturating_mul(m)).saturating_add(m.saturating_mul(m.min(512)));
    }
    work
}

/// The stops an item's paint holds; a flat paint counts as one.
fn stop_count(i: &VItem) -> u64 {
    // Only a gradient holds a list
    match &i.paint {
        VPaint::Gradient { gradient, .. } => gradient.stops.len() as u64,
        _ => 1,
    }
}

/// What one gap's steps cost: anchors and gradient stops.
fn step_cost(pair: &PathPair, a: &VNode, b: &VNode) -> u64 {
    // Every step holds this many anchors
    let anchors = pair.a.iter().map(|s| s.anchors.len() as u64).fold(0, u64::saturating_add);
    // and its own copy of the stops
    let stops = |n: &VNode| n.items.iter().map(stop_count).fold(0, u64::saturating_add);
    anchors.saturating_add(stops(a)).saturating_add(stops(b)).saturating_add(1)
}

/// One gap of a blend: its two keys and where they sit.
struct Gap<'a> {
    a: &'a VNode,
    b: &'a VNode,
    index: usize,
    steps: usize,
    spec: &'a VBlendSpec,
    spine: Option<&'a Spine>,
}

/// The steps between two neighbouring keys, appended to `out`.
fn gap_steps(gap: &Gap, budget: &mut Budget, note: &mut Note, out: &mut Vec<VNode>) {
    let &Gap { a, b, index, steps, spec, spine } = gap;
    let has_path = |n: &VNode| matches!(n.kind, VKind::Path { .. } | VKind::Compound { .. });
    if !has_path(a) || !has_path(b) {
        note(&format!("blend-key:{}", a.kind.tag()));
        return;
    }
    // `$SRC` matches the paths even when no step follows; nothing is drawn from it then, so nothing is copied
    if steps == 0 {
        return;
    }
    // A spent budget answers before two compounds are merged into copies
    if budget.blend_work == 0 {
        note("ops-capped");
        return;
    }
    let (Some((pa, even_odd)), Some((pb, _))) = (node_path(a), node_path(b)) else { return };
    if !budget.blend_work(pair_work(&pa, &pb)) {
        note("ops-capped");
        return;
    }
    // Matched once for the whole gap
    let pair = path_pair(&pa, &pb);
    let cost = step_cost(&pair, a, b);
    let key = |k: usize| spine.and_then(|s| s.keys.get(k)).copied().unwrap_or(0.0);
    let (from, to) = (key(index), key(index.saturating_add(1)));
    let turn0 = spine.map_or(0.0, |s| s.rail.at(from).2);
    // Steps lie strictly between the keys
    for j in 1..=steps {
        if !budget.geometry(cost) {
            note("ops-capped");
            return;
        }
        // Positions ease along a rail; colours ease by the colour shift
        let u = j as f64 / (steps.saturating_add(1) as f64);
        let t = if spine.is_some() { ease(spec, u) } else { u };
        let shift = spec.color_shift / 100.0;
        let tc = if shift == 0.0 {
            u
        } else if shift > 0.0 {
            js::pow(u, 1.0 / (1.0 + shift * 2.0))
        } else {
            js::pow(u, 1.0 - shift * 2.0)
        };
        let mut path = lerp_pair(&pair, t);
        if let Some(s) = spine {
            // Centred on the rail; "align to path" turns the step with the rail's direction
            let (x, y, angle) = s.rail.at(from + (to - from) * t);
            path = place_path(&path, x, y, if spec.align_to_path { angle - turn0 } else { 0.0 });
        }
        let like = if t < 0.5 { a } else { b };
        let items = lerp_items(&a.items, &b.items, t, tc);
        out.push(made(path, even_odd, items, a.opacity + (b.opacity - a.opacity) * tc, like));
    }
}

/// Expands a blend: the keys, and between each neighbouring pair the interpolated steps. Keys that are not paths or
/// compounds stay as keys only. The total number of steps is capped.
pub fn expand_blend(keys: &[VNode], spec: &VBlendSpec, budget: &mut Budget, note: &mut Note) -> Vec<VNode> {
    // Nothing to blend with
    if keys.len() < 2 {
        return keys.to_vec();
    }
    // Where each key sits
    let centres: Vec<(f64, f64)> = keys
        .iter()
        .map(|k| {
            let found = box_within(k, &IDENTITY, budget, note);
            found.map_or((0.0, 0.0), |[x0, y0, x1, y1]| ((x0 + x1) / 2.0, (y0 + y1) / 2.0))
        })
        .collect();
    let spine = spine_of(spec, &centres, budget, note);
    // Steps per gap, then scaled down together to fit the cap
    let want: Vec<f64> = keys
        .iter()
        .zip(keys.iter().skip(1))
        .enumerate()
        .map(|(i, (a, b))| {
            let len = match (&spine, centres.get(i), centres.get(i.saturating_add(1))) {
                (Some(s), ..) => {
                    let key = |k: usize| s.keys.get(k).copied().unwrap_or(0.0);
                    key(i.saturating_add(1)) - key(i)
                }
                (None, Some(c), Some(d)) => js::hypot(d.0 - c.0, d.1 - c.1),
                _ => 0.0,
            };
            // Smooth spacing compares the colours and boxes, which is paid for
            if spec.spacing == VSpacing::Smooth {
                let stops = |n: &VNode| n.items.iter().map(stop_count).fold(0, u64::saturating_add);
                if !budget.geometry(stops(a).saturating_add(stops(b))) {
                    note("ops-capped");
                    return 0.0;
                }
            }
            step_count(a, b, spec.spacing, len, budget, note)
        })
        .collect();
    // All gaps share one cap
    let sum = want.iter().fold(0.0, |s, n| s + n);
    let room = MAX_BLEND_STEPS.saturating_sub(keys.len()) as f64;
    if sum > room {
        note("blend-steps-capped");
    }
    // Keys and steps in order
    let mut out = Vec::new();
    for (index, a) in keys.iter().enumerate() {
        out.push(a.clone());
        let Some(b) = keys.get(index.saturating_add(1)) else { break };
        let wanted = want.get(index).copied().unwrap_or(0.0);
        let steps = if sum <= room { wanted } else { ((wanted * room) / sum).floor() } as usize;
        gap_steps(&Gap { a, b, index, steps, spec, spine: spine.as_ref() }, budget, note, &mut out);
    }
    out
}

// ---- repeat -------------------------------------------------------------------------------------------------------

fn translate(x: f64, y: f64) -> Matrix {
    [1.0, 0.0, 0.0, 1.0, x, y]
}

fn rotate(a: f64) -> Matrix {
    [js::cos(a), js::sin(a), -js::sin(a), js::cos(a), 0.0, 0.0]
}

/// The reflection about the line through (cx, cy) at `deg` degrees.
fn reflect_about(cx: f64, cy: f64, deg: f64) -> Matrix {
    let t = (2.0 * deg * std::f64::consts::PI) / 180.0;
    let (c2, s2) = (js::cos(t), js::sin(t));
    multiply(&multiply(&translate(-cx, -cy), &[c2, s2, s2, -c2, 0.0, 0.0]), &translate(cx, cy))
}

/// Copies on a grid of the source box plus spacing; alternate rows and columns can be flipped.
fn grid_transforms(b: BoxPt, spacing: (f64, f64), rows: u32, cols: u32, flip: (bool, bool)) -> Vec<Matrix> {
    let [x0, y0, x1, y1] = b;
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    // One step is the source's size plus the spacing
    let (w, h) = (high(1e-3, x1 - x0 + spacing.0), high(1e-3, y1 - y0 + spacing.1));
    let mut out = Vec::new();
    // Row by row, as `$SRC` draws them
    for j in 0..rows {
        for i in 0..cols {
            let mut m = IDENTITY;
            // Every other column, then every other row, is mirrored about the source's centre
            if flip.1 && i % 2 == 1 {
                m = multiply(&m, &reflect_about(cx, cy, 90.0));
            }
            if flip.0 && j % 2 == 1 {
                m = multiply(&m, &reflect_about(cx, cy, 0.0));
            }
            out.push(multiply(&m, &translate(f64::from(i) * w, f64::from(j) * h)));
        }
    }
    out
}

/// The placement of every copy of a repeat's source (document space to document space).
#[must_use]
pub fn repeat_transforms(r: &VRepeat, source: Option<BoxPt>) -> Vec<Matrix> {
    // A source without geometry counts as a unit box
    let b = source.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let [x0, y0, x1, y1] = b;
    let (c0x, c0y) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    match *r {
        // The original and its reflection
        VRepeat::Mirror { angle, cx, cy } => vec![IDENTITY, reflect_about(cx, cy, angle)],
        VRepeat::Grid { h, v, rows, cols, flip_rows, flip_cols } => {
            grid_transforms(b, (h, v), rows, cols, (flip_rows, flip_cols))
        }
        VRepeat::Radial { instances, radius, cx, cy, reverse_overlap, start, end } => {
            // The source's centre is kept `radius` from the centre, then rotated step by step
            let (mut dx, mut dy) = (c0x - cx, c0y - cy);
            let len = js::hypot(dx, dy);
            (dx, dy) = if len < 1e-9 { (0.0, -1.0) } else { (dx / len, dy / len) };
            let pre = translate(cx + dx * high(0.0, radius) - c0x, cy + dy * high(0.0, radius) - c0y);
            let sweep = end - start;
            let full = (sweep.abs() - 360.0).abs() < 1e-9;
            // A full turn does not repeat the first place; an arc includes both ends
            let gaps = if full || instances == 1 { instances } else { instances.saturating_sub(1) };
            let step = sweep / f64::from(gaps);
            let mut out: Vec<Matrix> = (0..instances)
                .map(|k| {
                    let a = ((start + step * f64::from(k)) * std::f64::consts::PI) / 180.0;
                    multiply(&multiply(&multiply(&pre, &translate(-cx, -cy)), &rotate(a)), &translate(cx, cy))
                })
                .collect();
            if reverse_overlap {
                out.reverse();
            }
            out
        }
    }
}

// ---- envelope -----------------------------------------------------------------------------------------------------

/// The warp styles and their displacement of a point in the box [-1, 1]².
fn warp_style(style: &str, b: f64, aspect: f64, x: f64, y: f64) -> (f64, f64) {
    // t runs down the box, par is the parabola across it
    let (t, par, pi) = ((y + 1.0) / 2.0, 1.0 - x * x, std::f64::consts::PI);
    match style {
        // The centre line bends into a circular arc of equal length, in the box's real proportions
        "arc" if b.abs() >= 1e-6 => {
            let k = if aspect.is_finite() && aspect > 0.0 { aspect } else { 1.0 };
            let r0 = 2.0 / (b.abs() * pi);
            let (yy, a) = ((if b > 0.0 { y } else { -y }) * k, x / r0);
            let r = high(0.0, r0 - yy);
            let ny = (r0 - r * js::cos(a)) / k;
            (r * js::sin(a), if b > 0.0 { ny } else { -ny })
        }
        // One edge or both move by the parabola
        "arcLower" => (x, y + b * par * t),
        "arcUpper" => (x, y - b * par * (1.0 - t)),
        "arch" => (x, y - b * par),
        "bulge" => (x, y + b * par * y),
        "shellLower" => (x * (1.0 - 0.5 * b * (1.0 - t)), y + b * par * t),
        "shellUpper" => (x * (1.0 - 0.5 * b * t), y - b * par * (1.0 - t)),
        "flag" => (x, y + 0.5 * b * js::sin(pi * x)),
        "wave" => (x + 0.1 * b * js::sin(pi * y), y + 0.3 * b * js::sin(2.0 * pi * x) * (0.5 + 0.5 * t)),
        "fish" => (x, y * (1.0 + 0.5 * b * js::sin(0.75 * pi * (x + 1.0)))),
        "rise" => (x, y - b * js::pow((x + 1.0) / 2.0, 2.0) * 2.0 + b),
        // Only inside the unit circle
        "fisheye" => {
            let r2 = x * x + y * y;
            let s = if r2 < 1.0 { 1.0 + 0.5 * b * (1.0 - r2) } else { 1.0 };
            (x * s, y * s)
        }
        // These two scale each side by the other's parabola
        "inflate" => (x * (1.0 + 0.5 * b * (1.0 - y * y)), y * (1.0 + 0.5 * b * par)),
        "squeeze" => (x * (1.0 - 0.5 * b * (1.0 - y * y)), y * (1.0 + 0.3 * b * par)),
        "twist" => {
            let r = js::hypot(x, y);
            let a = -b * pi * 0.5 * high(0.0, 1.0 - r / std::f64::consts::SQRT_2);
            (x * js::cos(a) - y * js::sin(a), x * js::sin(a) + y * js::cos(a))
        }
        _ => (x, y),
    }
}

/// The settings of a warp envelope.
struct Warp {
    style: String,
    bend: f64,
    dh: f64,
    dv: f64,
}

impl Warp {
    /// The style, then the perspective-like distortion: horizontal narrows one side, vertical one end.
    fn point(&self, aspect: f64, x: f64, y: f64) -> (f64, f64) {
        // The style's own movement first
        let (mut x2, mut y2) = warp_style(&self.style, self.bend, aspect, x, y);
        if self.dh != 0.0 {
            y2 *= high(0.0, 1.0 + self.dh * x2 * 0.5);
        }
        // The vertical distortion reads the already distorted y
        if self.dv != 0.0 {
            x2 *= high(0.0, 1.0 + self.dv * y2 * 0.5);
        }
        (x2, y2)
    }
}

/// The function a `warp` envelope applies to document points; `None` for the other kinds.
fn warp_map(kind: &Json, src: BoxPt, frame: Matrix) -> Option<impl Fn(f64, f64) -> (f64, f64)> {
    // Mesh and top-object envelopes are not warped
    if kind.get("type").and_then(Json::as_str) != Some("warp") {
        return None;
    }
    let percent = |key: &str| crate::model::num(kind.get(key), 0.0).clamp(-100.0, 100.0) / 100.0;
    let style = kind.get("style").and_then(Json::as_str).unwrap_or("arc").to_owned();
    let warp = Warp { style, bend: percent("bend"), dh: percent("h"), dv: percent("v") };
    // Vertical warps run the same maths with the axes swapped
    let horizontal = kind.get("horizontal") != Some(&Json::Bool(false));
    let inv = invert_matrix(&frame).unwrap_or(IDENTITY);
    let [x0, y0, x1, y1] = src;
    let (w, h, cx, cy) = (high(1e-9, x1 - x0), high(1e-9, y1 - y0), (x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (hw, hh) = (w / 2.0, h / 2.0);
    Some(move |px: f64, py: f64| {
        // Into the frame, normalised over the content box, warped, and back
        let (qx, qy) = apply_matrix(&inv, px, py);
        let (x, y) = ((2.0 * (qx - x0)) / w - 1.0, (2.0 * (qy - y0)) / h - 1.0);
        let (rx, ry) = if horizontal {
            warp.point(hh / high(1e-9, hw), x, y)
        } else {
            let (a, b) = warp.point(hw / high(1e-9, hh), y, x);
            (b, a)
        };
        apply_matrix(&frame, cx + rx * hw, cy + ry * hh)
    })
}

/// The restriction of a cubic to [t0, t1]: its four control points.
fn sub_cubic(a: &VAnchor, b: &VAnchor, t0: f64, t1: f64) -> [(f64, f64); 4] {
    // Position and derivative at both ends
    let d = |t: f64| {
        let u = 1.0 - t;
        let along = |p0: f64, p1: f64, p2: f64, p3: f64| {
            3.0 * (u * u * (p1 - p0) + 2.0 * u * t * (p2 - p1) + t * t * (p3 - p2))
        };
        (along(a.x, a.ox, b.ix, b.x), along(a.y, a.oy, b.iy, b.y))
    };
    let (p0, p3, d0, d1) = (cubic_at(a, b, t0), cubic_at(a, b, t1), d(t0), d(t1));
    // Hermite to Bezier
    let k = (t1 - t0) / 3.0;
    [p0, (p0.0 + d0.0 * k, p0.1 + d0.1 * k), (p3.0 - d1.0 * k, p3.1 - d1.1 * k), p3]
}

/// Pieces a segment is cut into, by the length of its control polygon (1 to 64).
fn piece_count(a: &VAnchor, b: &VAnchor, piece: f64) -> u32 {
    let (first, middle) = (js::hypot(a.ox - a.x, a.oy - a.y), js::hypot(b.ix - a.ox, b.iy - a.oy));
    let k = ((first + middle + js::hypot(b.x - b.ix, b.y - b.iy)) / piece).ceil();
    // A NaN length gives no piece in either language
    if k.is_nan() { 0 } else { k.clamp(1.0, 64.0) as u32 }
}

/// One subpath with every segment cut into pieces and every point mapped.
fn map_sub_path(
    sp: &VSubPath,
    piece: f64,
    f: &impl Fn(f64, f64) -> (f64, f64),
    budget: &mut Budget,
) -> Option<VSubPath> {
    let mut res: Vec<VAnchor> = Vec::new();
    let mut pending: Option<(f64, f64)> = None;
    let mut next = segments(sp);
    // One anchor and the segment leaving it at a time
    for a in &sp.anchors {
        // The incoming handle may come from the previous segment's last piece
        let ((x, y), (ox, oy)) = (f(a.x, a.y), f(a.ox, a.oy));
        let (ix, iy) = pending.take().unwrap_or_else(|| f(a.ix, a.iy));
        if !budget.geometry(1) {
            return None;
        }
        res.push(VAnchor { x, y, ix, iy, ox, oy });
        let Some((a, b)) = next.next() else { continue };
        let k = piece_count(a, b, piece);
        if !budget.geometry(u64::from(k)) {
            return None;
        }
        // Each piece is mapped by its control points
        for j in 0..k {
            let [_, c1, c2, to] =
                sub_cubic(a, b, f64::from(j) / f64::from(k), f64::from(j.saturating_add(1)) / f64::from(k));
            if let Some(last) = res.last_mut() {
                (last.ox, last.oy) = f(c1.0, c1.1);
            }
            if j.saturating_add(1) < k {
                let ((x, y), (ix, iy)) = (f(to.0, to.1), f(c2.0, c2.1));
                res.push(VAnchor { x, y, ix, iy, ox: x, oy: y });
            } else {
                pending = Some(f(c2.0, c2.1));
            }
        }
    }
    // A closed subpath takes the last piece's incoming handle on the first anchor
    if let (Some((ix, iy)), true, Some(first)) = (pending, sp.closed, res.first_mut()) {
        (first.ix, first.iy) = (ix, iy);
    }
    Some(VSubPath { anchors: res, closed: sp.closed })
}

/// A node with its geometry bent; `None` when the budget runs out.
fn warped(n: &VNode, piece: f64, f: &impl Fn(f64, f64) -> (f64, f64), budget: &mut Budget) -> Option<VNode> {
    // Every node revisited counts
    if !budget.visit(1) {
        return None;
    }
    // A copy with a box of its own
    let mut out = n.clone();
    out.measured = OnceLock::new();
    // Paths are bent, containers recurse, everything else is kept
    match &mut out.kind {
        VKind::Path { path, .. } => {
            let subpaths: Option<Vec<VSubPath>> =
                path.subpaths.iter().map(|s| map_sub_path(s, piece, f, budget)).collect();
            *path = Arc::new(VPath { subpaths: subpaths? });
        }
        VKind::Group { children, .. } | VKind::Layer { children, .. } | VKind::Compound { children, .. } => {
            let bent: Option<Vec<VNode>> = children.iter().map(|c| warped(c, piece, f, budget)).collect();
            *children = bent?.into();
        }
        _ => {}
    }
    Some(out)
}

/// `String(v ?? "unknown")` for a JSON value.
fn js_string(v: Option<&Json>) -> String {
    // As the note text spells it
    match v {
        None | Some(Json::Null) => "unknown".to_owned(),
        Some(Json::Bool(b)) => b.to_string(),
        Some(Json::Num(n)) => js::number_to_string(*n),
        Some(Json::Str(s)) => s.to_string(),
        // Arrays and objects only need to be told apart from the rest
        Some(Json::Arr(_)) => "[array]".to_owned(),
        Some(Json::Obj(_)) => "[object Object]".to_owned(),
    }
}

/// Applies a warp envelope to its content (text already turned into outlines). Envelopes of other kinds leave it as it
/// is (noted).
pub fn expand_envelope(
    content: Vec<VNode>,
    kind: &Json,
    frame: Matrix,
    budget: &mut Budget,
    note: &mut Note,
) -> Vec<VNode> {
    let inv = invert_matrix(&frame).unwrap_or(IDENTITY);
    // The content's box in the envelope's frame
    let found = content.iter().fold(None, |acc, n| union_box(acc, box_within(n, &inv, budget, note)));
    let Some(b) = found else { return content };
    let Some(map) = warp_map(kind, b, frame) else {
        note(&format!("envelope:{}", js_string(kind.get("type"))));
        return content;
    };
    let [x0, y0, x1, y1] = b;
    let piece = high(1e-6, js::hypot(x1 - x0, y1 - y0)) / 36.0;
    // A warp over budget draws nothing rather than half
    let bent: Option<Vec<VNode>> = content.iter().map(|n| warped(n, piece, &map, budget)).collect();
    bent.unwrap_or_else(|| {
        note("ops-capped");
        Vec::new()
    })
}
