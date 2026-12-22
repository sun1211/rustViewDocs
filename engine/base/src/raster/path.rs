//! SVG path data flattened into polylines in device space (`$SRC` `raster/path.ts`). Curves and arcs are subdivided.

// Pixel loops over sizes that are checked first: indexes stay inside the buffers they were computed from
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use std::f64::consts::PI;

use super::{jmax, jmin};
use crate::js;
use crate::scene::{number_len, tokens};

/// Scene units to device pixels: x' = a·x + c·y + e, y' = b·x + d·y + f.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Transform {
    #[must_use]
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }
}

/// A flattened subpath, x and y in turn, in device pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Polyline {
    pub pts: Vec<f64>,
    pub closed: bool,
}

/// Most command tokens a path may have (paths come from documents).
const MAX_TOKENS: usize = 200_000;

/// Line segments for a curve whose control polygon is `len` device pixels long: about one per 3 px, bounded so a
/// hostile curve cannot explode. NaN gives NaN, and no segments.
fn segments_for(len: f64) -> f64 {
    jmax(2.0, jmin(64.0, (len / 3.0).ceil()))
}

/// The state of one flattening.
struct Pen<'a> {
    t: Transform,
    tokens: Vec<&'a str>,
    next: usize,
    out: Vec<Polyline>,
    current: Vec<f64>,
    /// The current point, the start of the subpath and the last control point, in path units.
    at: (f64, f64),
    start: (f64, f64),
    control: (f64, f64),
}

impl Pen<'_> {
    /// The next argument; a missing or unusable one is 0.
    fn number(&mut self) -> f64 {
        let v = self.tokens.get(self.next).map_or(f64::NAN, |t| js::to_number(t));
        self.next += 1;
        if v.is_finite() { v } else { 0.0 }
    }

    /// A point given relative to `origin`.
    fn point(&mut self, origin: (f64, f64)) -> (f64, f64) {
        let x = origin.0 + self.number();
        (x, origin.1 + self.number())
    }

    fn emit(&mut self) {
        let (x, y) = self.t.apply(self.at.0, self.at.1);
        self.current.extend([x, y]);
    }

    /// Keeps the current subpath when it has at least two points.
    fn flush(&mut self, closed: bool) {
        // A single point draws nothing
        let pts = std::mem::take(&mut self.current);
        if pts.len() >= 4 {
            self.out.push(Polyline { pts, closed });
        }
    }

    fn cubic(&mut self, c1: (f64, f64), c2: (f64, f64), end: (f64, f64)) {
        // The segment count comes from the device length of the control polygon
        let p0 = self.t.apply(self.at.0, self.at.1);
        let p1 = self.t.apply(c1.0, c1.1);
        let p2 = self.t.apply(c2.0, c2.1);
        let p3 = self.t.apply(end.0, end.1);
        let side = |a: (f64, f64), b: (f64, f64)| js::hypot(b.0 - a.0, b.1 - a.1);
        let n = segments_for(side(p0, p1) + side(p1, p2) + side(p2, p3));
        let mut k = 1.0;
        // Points at equal steps of the curve parameter
        while k <= n {
            let s = k / n;
            let u = 1.0 - s;
            let x = u * u * u * p0.0 + 3.0 * u * u * s * p1.0 + 3.0 * u * s * s * p2.0 + s * s * s * p3.0;
            let y = u * u * u * p0.1 + 3.0 * u * u * s * p1.1 + 3.0 * u * s * s * p2.1 + s * s * s * p3.1;
            self.current.extend([x, y]);
            k += 1.0;
        }
    }

    /// A quadratic, raised to a cubic.
    fn quad(&mut self, c: (f64, f64), end: (f64, f64)) {
        let (x, y) = self.at;
        // Both controls are two thirds of the way to the quadratic one
        let c1 = (x + (2.0 / 3.0) * (c.0 - x), y + (2.0 / 3.0) * (c.1 - y));
        let c2 = (end.0 + (2.0 / 3.0) * (c.0 - end.0), end.1 + (2.0 / 3.0) * (c.1 - end.1));
        self.cubic(c1, c2, end);
    }

    /// The reflection of the last control point, for the smooth commands.
    fn reflected(&self) -> (f64, f64) {
        (2.0 * self.at.0 - self.control.0, 2.0 * self.at.1 - self.control.1)
    }

    /// SVG endpoint arc to cubic Béziers (W3C implementation notes F.6).
    fn arc(&mut self, radii: (f64, f64), rotation: f64, large: bool, sweep: bool, end: (f64, f64)) {
        let ((x1, y1), (x2, y2)) = (self.at, end);
        let (mut rx, mut ry) = radii;
        // A zero radius is a straight line
        if rx == 0.0 || ry == 0.0 {
            self.cubic((x1, y1), end, end);
            self.at = end;
            return;
        }
        let phi = (rotation * PI) / 180.0;
        let (cos, sin) = (js::cos(phi), js::sin(phi));
        let (dx, dy) = ((x1 - x2) / 2.0, (y1 - y2) / 2.0);
        let (x1p, y1p) = (cos * dx + sin * dy, -sin * dx + cos * dy);
        // Radii too small to span the end points are scaled up
        let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
        if lambda > 1.0 {
            rx *= lambda.sqrt();
            ry *= lambda.sqrt();
        }
        let sign = if large == sweep { -1.0 } else { 1.0 };
        let num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
        let coef = sign * jmax(0.0, num / (rx * rx * y1p * y1p + ry * ry * x1p * x1p)).sqrt();
        let (cxp, cyp) = ((coef * rx * y1p) / ry, (-coef * ry * x1p) / rx);
        let cx = cos * cxp - sin * cyp + (x1 + x2) / 2.0;
        let cy = sin * cxp + cos * cyp + (y1 + y2) / 2.0;
        // Start angle and sweep
        let angle = |ux: f64, uy: f64, vx: f64, vy: f64| js::atan2(ux * vy - uy * vx, ux * vx + uy * vy);
        let t1 = angle(1.0, 0.0, (x1p - cxp) / rx, (y1p - cyp) / ry);
        let mut dt = angle((x1p - cxp) / rx, (y1p - cyp) / ry, (-x1p - cxp) / rx, (-y1p - cyp) / ry);
        if !sweep && dt > 0.0 {
            dt -= 2.0 * PI;
        } else if sweep && dt < 0.0 {
            dt += 2.0 * PI;
        }
        // Pieces of at most a quarter turn, one cubic each
        let n = jmax(1.0, (dt.abs() / (PI / 2.0)).ceil());
        let step = dt / n;
        let k = (4.0 / 3.0) * js::tan(step / 4.0);
        let mut a = t1;
        let mut s = 0.0;
        // A sweep is at most a full turn, so n is at most 4
        // One cubic for each piece
        while s < n {
            let a2 = a + step;
            let p = |ang: f64| {
                let (c, s) = (js::cos(ang), js::sin(ang));
                (cx + rx * c * cos - ry * s * sin, cy + rx * c * sin + ry * s * cos)
            };
            let d = |ang: f64| {
                let (c, s) = (js::cos(ang), js::sin(ang));
                (-rx * s * cos - ry * c * sin, -rx * s * sin + ry * c * cos)
            };
            let ((ax, ay), (bx, by), (dax, day), (dbx, dby)) = (p(a), p(a2), d(a), d(a2));
            // Each piece starts where the one before ended
            self.cubic((ax + k * dax, ay + k * day), (bx - k * dbx, by - k * dby), (bx, by));
            self.at = (bx, by);
            a = a2;
            s += 1.0;
        }
        self.at = end;
    }

    /// Runs one command; false for an unknown one.
    fn command(&mut self, letter: char, relative: bool) -> bool {
        let origin = if relative { self.at } else { (0.0, 0.0) };
        match letter {
            // A moveto starts a new subpath
            'M' => {
                self.flush(false);
                self.at = self.point(origin);
                self.start = self.at;
                self.emit();
            }
            // Lines: to a point, across or down
            'L' => {
                self.at = self.point(origin);
                self.emit();
            }
            // H and V move one coordinate only
            'H' => {
                self.at.0 = origin.0 + self.number();
                self.emit();
            }
            'V' => {
                self.at.1 = origin.1 + self.number();
                self.emit();
            }
            // Cubics, the second with its first control point reflected
            'C' | 'S' => {
                let c1 = if letter == 'C' { self.point(origin) } else { self.reflected() };
                let c2 = self.point(origin);
                let end = self.point(origin);
                self.cubic(c1, c2, end);
                self.control = c2;
                self.at = end;
            }
            // Quadratics, the smooth one with a reflected control point
            'Q' | 'T' => {
                let c = if letter == 'Q' { self.point(origin) } else { self.reflected() };
                let end = self.point(origin);
                self.quad(c, end);
                self.control = c;
                self.at = end;
            }
            // Arcs: radii, rotation, two flags and the end
            'A' => {
                let radii = (self.number().abs(), self.number().abs());
                let rotation = self.number();
                let (large, sweep) = (self.number() != 0.0, self.number() != 0.0);
                let end = self.point(origin);
                self.arc(radii, rotation, large, sweep, end);
            }
            _ => return false,
        }
        true
    }
}

/// Parses path data and flattens it under `t`. An unknown command ends the path.
#[must_use]
pub fn flatten_path(d: &str, t: Transform) -> Vec<Polyline> {
    let tokens = tokens(d);
    // A path with too many tokens is dropped
    if tokens.len() > MAX_TOKENS {
        return Vec::new();
    }
    let zero = (0.0, 0.0);
    let mut pen =
        Pen { t, tokens, next: 0, out: Vec::new(), current: Vec::new(), at: zero, start: zero, control: zero };
    let mut command = "";
    // A letter switches the command; numbers repeat the one before
    while let Some(&token) = pen.tokens.get(pen.next) {
        // `$SRC` takes a number with an exponent for a command too, which ends the path
        if token.bytes().any(|b| b.is_ascii_alphabetic()) {
            command = token;
            pen.next += 1;
            if command == "Z" || command == "z" {
                pen.flush(true);
                pen.at = pen.start;
                continue;
            }
        }
        let relative = command == command.to_lowercase();
        let mut letters = command.chars();
        // Only a single letter is a command
        let letter = match (letters.next(), letters.next()) {
            (Some(one), None) => one.to_ascii_uppercase(),
            _ => return pen.out,
        };
        if !pen.command(letter, relative) {
            return pen.out;
        }
        // Further pairs after a moveto are linetos
        if letter == 'M' {
            command = if relative { "l" } else { "L" };
        }
        // Without a curve there is no control point to reflect
        if !command.chars().any(|c| "CSQTcsqt".contains(c)) {
            pen.control = pen.at;
        }
    }
    pen.flush(false);
    pen.out
}

/// The numbers of path data, without the commands: every pair is a point.
#[must_use]
pub(crate) fn numbers(d: &str) -> Vec<f64> {
    let bytes = d.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    // A byte that starts no number is skipped
    // The same number pattern as the path tokens
    while i < bytes.len() {
        let len = number_len(bytes.get(i..).unwrap_or_default());
        if len == 0 {
            i += 1;
            continue;
        }
        out.extend(d.get(i..i + len).map(js::to_number));
        i += len;
    }
    out
}
