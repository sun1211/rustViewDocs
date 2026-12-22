//! Paths in device space: cubic Béziers of at most 90° per piece.

use std::f64::consts::PI;

use crate::js;

pub(super) type Point = (f64, f64);

/// A path operation.
#[derive(Clone, Copy, Debug)]
pub(super) enum Op {
    Move(Point),
    Line(Point),
    /// Two control points and the end point.
    Cubic(Point, Point, Point),
    Close,
}

pub(super) fn rect(l: f64, t: f64, r: f64, b: f64) -> Vec<Op> {
    // Clockwise from the top left
    vec![Op::Move((l, t)), Op::Line((r, t)), Op::Line((r, b)), Op::Line((l, b)), Op::Close]
}

/// Cubic pieces along an ellipse from parameter `from` over a signed sweep; the current point is at `from`.
fn arc(centre: Point, radii: Point, from: f64, sweep: f64) -> Vec<Op> {
    let ((cx, cy), (rx, ry)) = (centre, radii);
    // A sweep that is not a number draws nothing
    if sweep.is_nan() {
        return Vec::new();
    }
    let n = (sweep.abs() / (PI / 2.0)).ceil().clamp(1.0, 8.0) as u32;
    let step = sweep / f64::from(n);
    // The control distance of a cubic that follows an arc
    let k = (4.0 / 3.0) * js::tan(step / 4.0);
    let point = |t: f64| (cx + rx * js::cos(t), cy + ry * js::sin(t));
    (0..n)
        .map(|i| {
            let t0 = from + step * f64::from(i);
            let t1 = t0 + step;
            let (p0, p3) = (point(t0), point(t1));
            // Control points along the tangents at both ends
            Op::Cubic(
                (p0.0 - k * rx * js::sin(t0), p0.1 + k * ry * js::cos(t0)),
                (p3.0 + k * rx * js::sin(t1), p3.1 - k * ry * js::cos(t1)),
                p3,
            )
        })
        .collect()
}

/// Centre and radii of a bounding box.
fn centre(l: f64, t: f64, r: f64, b: f64) -> (Point, Point) {
    (((l + r) / 2.0, (t + b) / 2.0), ((r - l).abs() / 2.0, (b - t).abs() / 2.0))
}

pub(super) fn ellipse(l: f64, t: f64, r: f64, b: f64) -> Vec<Op> {
    // A full turn from the rightmost point
    let (c, radii) = centre(l, t, r, b);
    let mut ops = vec![Op::Move((c.0 + radii.0, c.1))];
    ops.extend(arc(c, radii, 0.0, 2.0 * PI));
    ops.push(Op::Close);
    ops
}

/// A rounded rectangle; corner radii are half the corner ellipse, clamped so corners never overlap.
pub(super) fn round_rect(box_: [f64; 4], corner_w: f64, corner_h: f64) -> Vec<Op> {
    let [l0, t0, r0, b0] = box_;
    // Reversed corners describe the same rectangle
    let (l, r, t, b) = (l0.min(r0), l0.max(r0), t0.min(b0), t0.max(b0));
    let rx = (corner_w / 2.0).abs().min((r - l) / 2.0);
    let ry = (corner_h / 2.0).abs().min((b - t) / 2.0);
    let (radii, quarter) = ((rx, ry), PI / 2.0);
    // Each edge, then the arc of the next corner, clockwise
    let mut ops = vec![Op::Move((l + rx, t)), Op::Line((r - rx, t))];
    ops.extend(arc((r - rx, t + ry), radii, -quarter, quarter));
    ops.push(Op::Line((r, b - ry)));
    ops.extend(arc((r - rx, b - ry), radii, 0.0, quarter));
    ops.push(Op::Line((l + rx, b)));
    ops.extend(arc((l + rx, b - ry), radii, quarter, quarter));
    ops.push(Op::Line((l, t + ry)));
    ops.extend(arc((l + rx, t + ry), radii, PI, quarter));
    ops.push(Op::Close);
    ops
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ArcKind {
    Arc,
    Chord,
    Pie,
}

/// ARC, CHORD and PIE: the arc runs counter-clockwise on screen from the start to the end point.
pub(super) fn arc_shape(box_: [f64; 4], start: Point, end: Point, kind: ArcKind) -> Vec<Op> {
    let [l, t, r, b] = box_;
    let (c, radii) = centre(l, t, r, b);
    // The smallest positive number stands in for a zero radius
    let tiny = f64::from_bits(1);
    let angle = |p: Point| js::atan2((p.1 - c.1) / radii.1.max(tiny), (p.0 - c.0) / radii.0.max(tiny));
    let (a0, a1) = (angle(start), angle(end));
    // A negative sweep from start to end, a full turn when they meet
    let mut sweep = (((a0 - a1) % (2.0 * PI)) + 2.0 * PI) % (2.0 * PI);
    if sweep < 1e-12 {
        sweep = 2.0 * PI;
    }
    let first = (c.0 + radii.0 * js::cos(a0), c.1 + radii.1 * js::sin(a0));
    // Pies start at the centre, chords and arcs on the curve
    let mut ops = if kind == ArcKind::Pie { vec![Op::Move(c), Op::Line(first)] } else { vec![Op::Move(first)] };
    ops.extend(arc(c, radii, a0, -sweep));
    match kind {
        ArcKind::Arc => {}
        ArcKind::Chord => ops.push(Op::Close),
        ArcKind::Pie => ops.extend([Op::Line(c), Op::Close]),
    }
    ops
}

/// Consecutive subpaths of `counts[i]` points each; counts past the point list are cut short.
pub(super) fn subpaths(points: &[Point], counts: &[usize], close: bool) -> Vec<Op> {
    // An empty group draws nothing
    let mut ops = Vec::new();
    let mut from = 0usize;
    for &count in counts {
        let end = points.len().min(from.saturating_add(count));
        // A group is a move then lines
        if let Some((&first, rest)) = points.get(from..end).and_then(<[Point]>::split_first) {
            ops.push(Op::Move(first));
            ops.extend(rest.iter().map(|&p| Op::Line(p)));
            if close {
                ops.push(Op::Close);
            }
        }
        from = end;
    }
    ops
}

/// Cubic segments from groups of three points; a trailing partial group is dropped.
pub(super) fn cubics(points: &[Point]) -> impl Iterator<Item = Op> + '_ {
    // Control, control, end
    points.as_chunks::<3>().0.iter().map(|&[a, b, c]| Op::Cubic(a, b, c))
}
