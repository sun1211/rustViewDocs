//! Preset shapes of worksheets that need their adjust values (`$SRC` `sheet/geometry.ts`): cylinders, arcs, callouts
//! with a movable pointer, elbow and curved connectors. Everything is drawn in an unturned rectangle; the caller
//! applies flips and rotation.

use std::collections::HashMap;
use std::f64::consts::PI;

use vd_engine_base::js;

use crate::drawing::{coord as n, ellipse_path};

/// An unturned rectangle in drawing px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    fn right(self) -> f64 {
        self.x + self.w
    }

    fn bottom(self) -> f64 {
        self.y + self.h
    }

    fn center(self) -> Point {
        [self.x + self.w / 2.0, self.y + self.h / 2.0]
    }
}

pub type Point = [f64; 2];
/// Adjust values by name, as the file states them: 25000 is 25 %.
pub type Adjusts = HashMap<String, f64>;

/// One path of a preset, and whether it is filled, outlined or both.
#[derive(Clone, Debug, PartialEq)]
pub struct GeoPart {
    pub d: String,
    pub fill: bool,
    pub stroke: bool,
}

impl GeoPart {
    fn both(d: String) -> Self {
        Self { d, fill: true, stroke: true }
    }

    fn outline(d: String) -> Self {
        Self { d, fill: false, stroke: true }
    }
}

/// An adjust value as a fraction, or the preset's default.
fn frac(a: &Adjusts, name: &str, default: f64) -> f64 {
    a.get(name).copied().unwrap_or(default) / 100_000.0
}

/// JavaScript's `value || 1`: a divisor that is never 0.
fn or_one(value: f64) -> f64 {
    if value == 0.0 || value.is_nan() { 1.0 } else { value }
}

/// Straight lines through the points.
fn lines(points: &[Point]) -> String {
    let step = |(i, [x, y]): (usize, &Point)| format!("{}{} {}", if i == 0 { "M" } else { "L" }, n(*x), n(*y));
    points.iter().enumerate().map(step).collect::<Vec<_>>().join(" ")
}

/// A cylinder: a body with an elliptical top and bottom. The height of the top comes from `adj`.
fn can(r: Rect, a: &Adjusts) -> Vec<GeoPart> {
    // Never more than half the height
    let ry = (r.h / 2.0).min(r.w.min(r.h) * frac(a, "adj", 25_000.0) / 2.0);
    let (left, right, rx) = (n(r.x), n(r.right()), n(r.w / 2.0));
    let (top, bottom, ry) = (n(r.y + ry), n(r.bottom() - ry), n(ry));
    vec![
        // Over the top, down the right side, under the bottom and up the left side
        GeoPart::both(format!(
            "M{left} {top} A{rx} {ry} 0 0 1 {right} {top} L{right} {bottom} A{rx} {ry} 0 0 1 {left} {bottom} Z"
        )),
        // The front edge of the top face
        GeoPart::outline(format!("M{left} {top} A{rx} {ry} 0 0 0 {right} {top}")),
    ]
}

/// The point at an angle in degrees on the ellipse in a rectangle, clockwise from 3 o'clock.
fn on_ellipse(r: Rect, degrees: f64) -> Point {
    let t = degrees * PI / 180.0;
    let [cx, cy] = r.center();
    [cx + r.w / 2.0 * js::cos(t), cy + r.h / 2.0 * js::sin(t)]
}

/// The part of the ellipse from `adj1` to `adj2` (60000ths of a degree), clockwise.
fn arc(r: Rect, a: &Adjusts) -> Vec<GeoPart> {
    let angle = |name, default: f64| a.get(name).copied().unwrap_or(default) / 60_000.0;
    let (from, to) = (angle("adj1", 16_200_000.0), angle("adj2", 0.0));
    // In (0, 360]
    let sweep = ((to - from) % 360.0 + 360.0) % 360.0;
    let sweep = if sweep == 0.0 || sweep.is_nan() { 360.0 } else { sweep };
    let ([x1, y1], [x2, y2]) = (on_ellipse(r, from), on_ellipse(r, to));
    let (rx, ry) = (n(r.w / 2.0), n(r.h / 2.0));
    let start = format!("M{} {}", n(x1), n(y1));
    let path = if sweep >= 359.99 {
        // One arc cannot draw the whole ellipse, so it takes two halves
        let (x, y) = (n(r.right() - (x1 - r.x)), n(r.bottom() - (y1 - r.y)));
        format!("{start} A{rx} {ry} 0 1 1 {x} {y} A{rx} {ry} 0 1 1 {} {}", n(x1), n(y1))
    } else {
        format!("{start} A{rx} {ry} 0 {} 1 {} {}", if sweep > 180.0 { 1 } else { 0 }, n(x2), n(y2))
    };
    let [cx, cy] = r.center();
    // Filled is the wedge through the centre, outlined the arc alone
    let wedge = GeoPart { d: format!("{path} L{} {} Z", n(cx), n(cy)), fill: true, stroke: false };
    vec![wedge, GeoPart::outline(path)]
}

/// Where a callout points, from the centre.
fn pointer(r: Rect, a: &Adjusts) -> (f64, f64) {
    (r.w * frac(a, "adj1", -20_833.0), r.h * frac(a, "adj2", 62_500.0))
}

/// A rectangle with a triangular pointer.
fn wedge(r: Rect, a: &Adjusts) -> Vec<GeoPart> {
    let (dx, dy) = pointer(r, a);
    let [cx, cy] = r.center();
    let tip = [cx + dx, cy + dy];
    // It leaves from the edge the tip is closest to
    let upright = dy.abs() > (dx * r.h / or_one(r.w)).abs();
    let (right, bottom) = (r.right(), r.bottom());
    // Its base spans 3/12 of the edge, on the side the tip is on
    let base = |at: f64, length: f64, d: f64| {
        let first = if d > 0.0 { 7.0 } else { 2.0 };
        (at + length * first / 12.0, at + length * (first + 3.0) / 12.0)
    };
    let ((x1, x2), (y1, y2)) = (base(r.x, r.w, dx), base(r.y, r.h, dy));
    // The outline starts at the top left corner
    let mut p = vec![[r.x, r.y]];
    // Clockwise from the top left: each edge, with the pointer where it belongs
    if upright && dy < 0.0 {
        p.extend([[x1, r.y], tip, [x2, r.y]]);
    }
    p.push([right, r.y]);
    if !upright && dx > 0.0 {
        p.extend([[right, y1], tip, [right, y2]]);
    }
    p.push([right, bottom]);
    if upright && dy > 0.0 {
        p.extend([[x2, bottom], tip, [x1, bottom]]);
    }
    p.push([r.x, bottom]);
    if !upright && dx < 0.0 {
        p.extend([[r.x, y2], tip, [r.x, y1]]);
    }
    vec![GeoPart::both(lines(&p) + " Z")]
}

/// A rectangle and a leader line of one to three segments; only the bordered kinds outline the box.
fn line_callout(r: Rect, a: &Adjusts, segments: usize, bordered: bool) -> Vec<GeoPart> {
    // Defaults as (y, x), in thousandths of a percent of the height and width
    let defaults: &[Point] = match segments {
        1 => &[[18_750.0, -8_333.0], [112_500.0, -38_333.0]],
        2 => &[[18_750.0, -8_333.0], [18_750.0, -16_667.0], [112_500.0, -46_667.0]],
        _ => &[[18_750.0, -8_333.0], [18_750.0, -16_667.0], [112_500.0, -16_667.0], [112_500.0, -46_667.0]],
    };
    // adj1 and adj2 are y and x of the first point, and so on
    let names = [["adj1", "adj2"], ["adj3", "adj4"], ["adj5", "adj6"], ["adj7", "adj8"]];
    let leader: Vec<Point> = names
        .iter()
        .zip(defaults)
        .map(|([ny, nx], [dy, dx])| [r.x + r.w * frac(a, nx, *dx), r.y + r.h * frac(a, ny, *dy)])
        .collect();
    let corners = [[r.x, r.y], [r.right(), r.y], [r.right(), r.bottom()], [r.x, r.bottom()]];
    let body = GeoPart { d: lines(&corners) + " Z", fill: true, stroke: bordered };
    vec![body, GeoPart::outline(lines(&leader))]
}

/// A cloud, drawn as an ellipse, with three shrinking bubbles towards the pointer.
fn cloud(r: Rect, a: &Adjusts) -> Vec<GeoPart> {
    let mut parts = vec![GeoPart::both(ellipse_path(r.x, r.y, r.w, r.h))];
    let ([cx, cy], (dx, dy)) = (r.center(), pointer(r, a));
    // Where the line to the tip leaves the ellipse, as a share of it; from 1 on the tip is inside
    let (u, v) = (dx / or_one(r.w / 2.0), dy / or_one(r.h / 2.0));
    let edge = 1.0 / or_one(u * u + v * v).sqrt();
    if edge >= 1.0 {
        return parts;
    }
    // From the edge to the tip, smaller and smaller
    for (at, size) in [(0.3, 0.1), (0.65, 0.065), (1.0, 0.04)] {
        let (t, radius) = (edge + (1.0 - edge) * at, r.w.min(r.h) * size);
        let (x, y) = (cx + dx * t - radius, cy + dy * t - radius * 0.8);
        parts.push(GeoPart::both(ellipse_path(x, y, radius * 2.0, radius * 1.6)));
    }
    parts
}

/// The parts of a preset that needs its adjust values; `None` for one that a polygon, ellipse or rectangle draws.
#[must_use]
pub fn preset_parts(preset: &str, r: Rect, a: &Adjusts) -> Option<Vec<GeoPart>> {
    // The accent kinds share the geometry of their plain kind
    Some(match preset {
        "can" => can(r, a),
        "arc" => arc(r, a),
        "wedgeRectCallout" | "wedgeRoundRectCallout" => wedge(r, a),
        "cloudCallout" => cloud(r, a),
        "borderCallout1" | "accentBorderCallout1" => line_callout(r, a, 1, true),
        "callout1" | "accentCallout1" => line_callout(r, a, 1, false),
        // Two and three segments
        "borderCallout2" | "accentBorderCallout2" => line_callout(r, a, 2, true),
        "callout2" | "accentCallout2" => line_callout(r, a, 2, false),
        "borderCallout3" | "accentBorderCallout3" => line_callout(r, a, 3, true),
        "callout3" | "accentCallout3" => line_callout(r, a, 3, false),
        _ => return None,
    })
}

/// A connector's path, with its first two and last two points for the arrowheads.
#[derive(Clone, Debug, PartialEq)]
pub struct ConnectorGeo {
    pub d: String,
    pub start: [Point; 2],
    pub end: [Point; 2],
}

/// Bent and curved connectors from the top left to the bottom right; `None` for straight and unknown ones.
#[must_use]
pub fn connector_geo(preset: &str, r: Rect, a: &Adjusts) -> Option<ConnectorGeo> {
    let (l, t, right, b) = (r.x, r.y, r.right(), r.bottom());
    // Bends sit at a share of the width or height
    let across = |name| l + r.w * frac(a, name, 50_000.0);
    let down = |name| t + r.h * frac(a, name, 50_000.0);
    let elbow = |points: &[Point]| match points {
        [p0, p1, .., q1, q0] | [p0, p1 @ q1, q0] => {
            Some(ConnectorGeo { d: lines(points), start: [*p0, *p1], end: [*q1, *q0] })
        }
        _ => None,
    };
    // One to three of them, as the number in the name says
    let (x1, y2, x3) = (across("adj1"), down("adj2"), across("adj3"));
    match preset {
        "bentConnector2" => elbow(&[[l, t], [right, t], [right, b]]),
        "bentConnector3" => elbow(&[[l, t], [x1, t], [x1, b], [right, b]]),
        "bentConnector4" => elbow(&[[l, t], [x1, t], [x1, y2], [right, y2], [right, b]]),
        "bentConnector5" => elbow(&[[l, t], [x1, t], [x1, y2], [x3, y2], [x3, b], [right, b]]),
        // A quarter curve leaves level and arrives upright
        "curvedConnector2" => {
            let (p1, q1) = ([l + r.w / 2.0, t], [right, t + r.h / 2.0]);
            let curve = [p1, q1, [right, b]].map(|[x, y]| format!("{} {}", n(x), n(y))).join(" ");
            Some(ConnectorGeo { d: format!("M{} {} C{curve}", n(l), n(t)), start: [[l, t], p1], end: [q1, [right, b]] })
        }
        // An S through the middle, at adj1 of the width
        "curvedConnector3" => {
            let (p1, q1) = ([(l + x1) / 2.0, t], [(right + x1) / 2.0, b]);
            let half = |points: [Point; 3]| points.map(|[x, y]| format!("{} {}", n(x), n(y))).join(" ");
            let first = half([p1, [x1, t + r.h / 4.0], [x1, t + r.h / 2.0]]);
            let second = half([[x1, t + r.h * 3.0 / 4.0], q1, [right, b]]);
            let d = format!("M{} {} C{first} C{second}", n(l), n(t));
            Some(ConnectorGeo { d, start: [[l, t], p1], end: [q1, [right, b]] })
        }
        _ => None,
    }
}
