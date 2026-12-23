//! Node outlines in the node's own space (the box (0, 0, width, height), y down): rounded rectangles, ellipse arcs and
//! donuts, polygons and stars, lines, and vector networks. Cubic Béziers throughout.
// Ported: $SRC packages/engine-ts/src/design/shapes.ts
// Engine: $FIGCRAFT geom, doc::geometry::shape_path, doc::vector

use std::collections::HashMap;
use std::f64::consts::PI;

use vd_contracts::CancelToken;
use vd_engine_base::js;
use vd_engine_pdf::geometry::PdfPath;

use crate::model::{DNetwork, DSegment, id_key};

/// `Math.min`: NaN wins.
pub(crate) fn low(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

/// `Math.max`: NaN wins.
pub(crate) fn high(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

/// Appends the arc of an ellipse as cubics of at most 90 degrees; the pen is at the arc's start.
fn arc_to(p: &mut PdfPath, (cx, cy): (f64, f64), (rx, ry): (f64, f64), a0: f64, sweep: f64) {
    // A sweep is at most a whole turn, so there are at most four pieces
    let n = (sweep.abs() / (PI / 2.0) - 1e-9).ceil().clamp(1.0, 4.0);
    let d = sweep / n;
    // The standard handle length
    let k = (4.0 / 3.0) * js::tan(d / 4.0);
    for i in 0..n as u32 {
        let a = a0 + d * f64::from(i);
        let b = a + d;
        let (x0, y0) = (cx + rx * js::cos(a), cy + ry * js::sin(a));
        let (x3, y3) = (cx + rx * js::cos(b), cy + ry * js::sin(b));
        let (x1, y1) = (x0 - k * rx * js::sin(a), y0 + k * ry * js::cos(a));
        p.curve_to(x1, y1, x3 + k * rx * js::sin(b), y3 - k * ry * js::cos(b), x3, y3);
    }
}

/// Appends a closed axis-aligned rectangle.
pub(crate) fn rect(p: &mut PdfPath, x0: f64, y0: f64, x1: f64, y1: f64) {
    // Clockwise from the first corner
    p.move_to(x0, y0);
    p.line_to(x1, y0);
    p.line_to(x1, y1);
    p.line_to(x0, y1);
    p.close();
}

/// A rectangle with radii (top-left, top-right, bottom-right, bottom-left), each limited to half the shorter side.
pub(crate) fn rounded_rect(w: f64, h: f64, radii: [f64; 4]) -> PdfPath {
    let mut p = PdfPath::default();
    // A box with neither width nor height has no outline
    if !(w > 0.0 || h > 0.0) {
        return p;
    }
    let max = low(w, h) / 2.0;
    let [tl, tr, br, bl] = radii.map(|r| low(max, high(0.0, r)));
    // Without radii it is a plain rectangle
    if tl + tr + br + bl <= 0.0 {
        rect(&mut p, 0.0, 0.0, w, h);
        return p;
    }
    // Clockwise from the top edge: line, corner arc, line, corner arc, …
    p.move_to(tl, 0.0);
    p.line_to(w - tr, 0.0);
    if tr > 0.0 {
        arc_to(&mut p, (w - tr, tr), (tr, tr), -PI / 2.0, PI / 2.0);
    }
    p.line_to(w, h - br);
    if br > 0.0 {
        arc_to(&mut p, (w - br, h - br), (br, br), 0.0, PI / 2.0);
    }
    // The bottom edge and the two left corners
    p.line_to(bl, h);
    if bl > 0.0 {
        arc_to(&mut p, (bl, h - bl), (bl, bl), PI / 2.0, PI / 2.0);
    }
    p.line_to(0.0, tl);
    if tl > 0.0 {
        arc_to(&mut p, (tl, tl), (tl, tl), PI, PI / 2.0);
    }
    p.close();
    p
}

/// An ellipse in the box; an arc closes to the centre, or to the inner ellipse when `inner` > 0; a full turn with an
/// inner ratio is a ring.
pub(crate) fn ellipse_path(w: f64, h: f64, [start, sweep, inner]: [f64; 3]) -> PdfPath {
    let mut p = PdfPath::default();
    // A negative size is no size
    let (rx, ry) = (high(0.0, w) / 2.0, high(0.0, h) / 2.0);
    let (cx, cy) = (rx, ry);
    // At most one turn, either way
    let sweep = if sweep.is_finite() { sweep } else { 2.0 * PI };
    let s = sweep.clamp(-2.0 * PI, 2.0 * PI);
    if (s.abs() - 2.0 * PI).abs() < 1e-6 {
        // A whole turn: the outer ellipse, and the inner one the other way round for a ring
        p.move_to(cx + rx, cy);
        arc_to(&mut p, (cx, cy), (rx, ry), 0.0, 2.0 * PI);
        p.close();
        if inner > 0.0 {
            p.move_to(cx + rx * inner, cy);
            arc_to(&mut p, (cx, cy), (rx * inner, ry * inner), 0.0, -2.0 * PI);
            p.close();
        }
        return p;
    }
    // An arc: out along the outer edge, back along the inner edge or to the centre
    p.move_to(cx + rx * js::cos(start), cy + ry * js::sin(start));
    arc_to(&mut p, (cx, cy), (rx, ry), start, s);
    if inner > 0.0 {
        let end = start + s;
        p.line_to(cx + rx * inner * js::cos(end), cy + ry * inner * js::sin(end));
        arc_to(&mut p, (cx, cy), (rx * inner, ry * inner), end, -s);
    } else {
        p.line_to(cx, cy);
    }
    p.close();
    p
}

/// A regular polygon (the first point at the top) or, with an inner ratio below 1, a star with `count` points.
pub(crate) fn star_path(w: f64, h: f64, (count, ratio): (f64, f64)) -> PdfPath {
    let mut p = PdfPath::default();
    // The point count is bounded here too, whoever built the node
    let n = count.clamp(3.0, 120.0);
    let (rx, ry) = (w / 2.0, h / 2.0);
    let star = ratio < 1.0;
    let total = if star { n * 2.0 } else { n };
    for i in 0..total.ceil() as u32 {
        // Polygon vertices every 2π/n; star vertices every π/n, odd ones pulled in
        let t = -PI / 2.0 + (if star { PI } else { 2.0 * PI }) * f64::from(i) / n;
        let f = if star && i % 2 == 1 { ratio } else { 1.0 };
        let (x, y) = (rx + rx * f * js::cos(t), ry + ry * f * js::sin(t));
        if i == 0 {
            p.move_to(x, y);
        } else {
            p.line_to(x, y);
        }
    }
    // The outline is closed back to the first point
    p.close();
    p
}

/// A horizontal line along the top edge of its box.
pub(crate) fn line_path(w: f64) -> PdfPath {
    let mut p = PdfPath::default();
    // Only its stroke shows
    p.move_to(0.0, 0.0);
    p.line_to(w, 0.0);
    p
}

/// A number from the file as a place in a list; `None` when there is no such place.
fn place(n: f64) -> Option<usize> {
    (0.0..1e9).contains(&n).then_some(n as usize)
}

fn segment_at(net: &DNetwork, n: f64) -> Option<&DSegment> {
    net.segments.get(place(n)?)
}

fn vertex(net: &DNetwork, n: f64) -> Option<(f64, f64)> {
    net.vertices.get(place(n)?).copied()
}

/// Appends a segment (forward or reversed) as a line or a cubic from its tangents.
fn segment(p: &mut PdfPath, net: &DNetwork, s: &DSegment, forward: bool) {
    let Some((va, vb)) = vertex(net, s.a).zip(vertex(net, s.b)) else { return };
    // Without tangents the segment is straight
    let flat = s.ta.0 == 0.0 && s.ta.1 == 0.0 && s.tb.0 == 0.0 && s.tb.1 == 0.0;
    if flat {
        let t = if forward { vb } else { va };
        p.line_to(t.0, t.1);
        return;
    }
    // The first handle leaves `a` by `ta`, the second leaves `b` by `tb`; a reversed walk swaps them
    let a = (va.0 + s.ta.0, va.1 + s.ta.1);
    let b = (vb.0 + s.tb.0, vb.1 + s.tb.1);
    let (first, second, end) = if forward { (a, b, vb) } else { (b, a, va) };
    p.curve_to(first.0, first.1, second.0, second.1, end.0, end.1);
}

/// The fill of each stored region: its loops as closed subpaths, with the region's winding rule.
pub(crate) fn network_fills(net: &DNetwork, cancel: Option<&CancelToken>) -> Vec<(PdfPath, bool)> {
    let mut out = Vec::new();
    for region in &net.regions {
        // A network can hold millions of loop entries
        if cancel.is_some_and(CancelToken::is_cancelled) {
            break;
        }
        let mut p = PdfPath::default();
        // Each loop is a subpath of its own
        for ring in &region.loops {
            let mut segments = ring.iter().filter_map(|&i| segment_at(net, i));
            let Some(first) = segments.next() else { continue };
            // The walk starts at the end of the first segment that the second one does not touch
            let second = segments.next();
            let touched = second.is_some_and(|s| first.a == s.a || first.a == s.b);
            let mut cur = if touched { first.b } else { first.a };
            let Some(start) = vertex(net, cur) else { continue };
            p.move_to(start.0, start.1);
            // Segment numbers that lead nowhere are passed over
            for s in ring.iter().filter_map(|&i| segment_at(net, i)) {
                let forward = s.a == cur;
                segment(&mut p, net, s, forward);
                cur = if forward { s.b } else { s.a };
            }
            p.close();
        }
        if !p.is_empty() {
            out.push((p, region.even_odd));
        }
    }
    out
}

/// Segments chained into runs through vertices of degree two.
struct Chains<'a> {
    net: &'a DNetwork,
    used: Vec<bool>,
    /// Which segments touch each vertex.
    at: HashMap<u64, Vec<usize>>,
    path: PdfPath,
}

impl Chains<'_> {
    fn degree(&self, v: f64) -> usize {
        self.at.get(&id_key(v)).map_or(0, Vec::len)
    }

    /// Walks a run from vertex `from` along segment `first`; a run that comes back to its start is closed.
    fn run(&mut self, from: f64, first: usize) {
        let net = self.net;
        // A run cannot start at a vertex that is not there
        let Some(start) = vertex(net, from) else { return };
        self.path.move_to(start.0, start.1);
        let (mut cur, mut i, mut closed) = (from, first, false);
        // Never more steps than there are segments
        for _ in 0..=net.segments.len() {
            let Some(s) = net.segments.get(i) else { break };
            if let Some(u) = self.used.get_mut(i) {
                *u = true;
            }
            // The segment is walked from the end the run stands on
            let forward = s.a == cur;
            segment(&mut self.path, net, s, forward);
            cur = if forward { s.b } else { s.a };
            // Only a vertex of two segments carries the run on; a busier one is not searched
            let two = self.degree(cur) == 2;
            let pair = if two { self.at.get(&id_key(cur)).map(Vec::as_slice).unwrap_or_default() } else { &[] };
            let mut next = pair.iter().copied().filter(|&j| !self.used.get(j).copied().unwrap_or(true));
            match (next.next(), next.next()) {
                (Some(j), None) => i = j,
                _ => {
                    closed = cur == from && two;
                    break;
                }
            }
        }
        if closed {
            self.path.close();
        }
    }

    fn is_used(&self, i: usize) -> bool {
        self.used.get(i).copied().unwrap_or(true)
    }
}

/// The strokes of a network: open runs first, then closed loops.
pub(crate) fn network_stroke(net: &DNetwork, cancel: Option<&CancelToken>) -> PdfPath {
    let mut at: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, s) in net.segments.iter().enumerate() {
        for v in [s.a, s.b] {
            at.entry(id_key(v)).or_default().push(i);
        }
    }
    // Every segment is walked once
    let mut chains = Chains { net, used: vec![false; net.segments.len()], at, path: PdfPath::default() };
    // Cancellation is looked for now and then
    let stop = |i: usize| i.is_multiple_of(1024) && cancel.is_some_and(CancelToken::is_cancelled);
    // Open runs start at vertices whose degree is not two
    for (i, s) in net.segments.iter().enumerate() {
        if stop(i) {
            return chains.path;
        }
        if chains.is_used(i) {
            continue;
        }
        for v in [s.a, s.b] {
            if chains.degree(v) != 2 && !chains.is_used(i) {
                chains.run(v, i);
            }
        }
    }
    // What remains are closed loops
    for (i, s) in net.segments.iter().enumerate() {
        if stop(i) {
            break;
        }
        if !chains.is_used(i) {
            chains.run(s.a, i);
        }
    }
    chains.path
}
