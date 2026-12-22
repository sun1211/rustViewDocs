//! SVG path data to polylines, for the commands the icon set uses: M L H V C S A Z, absolute and relative.

use std::f32::consts::{PI, TAU};

/// Straight pieces per cubic curve; at icon size one is under a pixel long.
const CURVE_STEPS: u16 = 16;
/// Straight pieces per full turn of an arc.
const TURN_STEPS: f32 = 48.0;

type Point = [f32; 2];

/// Reads the numbers and command letters of path data.
struct Scanner<'a> {
    rest: &'a str,
}

impl Scanner<'_> {
    /// Drops the separators before the next token.
    fn skip(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', ',']);
    }

    /// The next command letter, if one comes next.
    fn command(&mut self) -> Option<char> {
        // A letter is consumed; anything else is left for the number reader
        self.skip();
        let letter = self.rest.chars().next().filter(char::is_ascii_alphabetic)?;
        self.rest = self.rest.get(1..)?;
        Some(letter)
    }

    /// The next number. A sign or a second `.` starts a new one, so `1-1.73` and `-.43.25` are two numbers each.
    fn number(&mut self) -> Option<f32> {
        self.skip();
        // An optional sign, digits and at most one dot
        let mut dot = false;
        let end = self.rest.char_indices().find(|&(at, c)| {
            let sign = at == 0 && (c == '-' || c == '+');
            let first_dot = c == '.' && !dot;
            dot |= c == '.';
            !(sign || first_dot || c.is_ascii_digit())
        });
        // Cut at the first character that cannot belong to this number
        let (number, rest) = self.rest.split_at(end.map_or(self.rest.len(), |(at, _)| at));
        self.rest = rest;
        number.parse().ok()
    }

    /// An arc flag: one character, `0` or `1`.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        // Read one character: flags may be written without a separator
        let flag = match self.rest.chars().next()? {
            '0' => false,
            '1' => true,
            _ => return None,
        };
        // Consume it only when it was a flag
        self.rest = self.rest.get(1..)?;
        Some(flag)
    }

    /// A coordinate pair, relative to `origin`.
    fn point(&mut self, origin: Point) -> Option<Point> {
        let x = self.number()?;
        let y = self.number()?;
        Some([origin[0] + x, origin[1] + y])
    }
}

/// Appends a cubic curve from the end of `line`.
fn cubic(line: &mut Vec<Point>, from: Point, c1: Point, c2: Point, to: Point) {
    for step in 1..=CURVE_STEPS {
        // The Bernstein form at t
        let t = f32::from(step) / f32::from(CURVE_STEPS);
        let u = 1.0 - t;
        let weights = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        // Each coordinate is the weighted sum of the four points
        let mix = |axis: usize| {
            [from, c1, c2, to].iter().zip(weights).map(|(p, w)| p.get(axis).copied().unwrap_or_default() * w).sum()
        };
        line.push([mix(0), mix(1)]);
    }
}

/// The parameters of an `A` command.
struct Arc {
    radius: Point,
    rotation_deg: f32,
    large: bool,
    sweep: bool,
}

/// Appends an elliptical arc: the endpoint-to-centre conversion of SVG 1.1 appendix F.6.
fn arc(line: &mut Vec<Point>, from: Point, to: Point, shape: &Arc) {
    let [mut rx, mut ry] = [shape.radius[0].abs(), shape.radius[1].abs()];
    // A zero radius or a zero-length arc is a straight line
    if rx == 0.0 || ry == 0.0 || from == to {
        line.push(to);
        return;
    }
    // Step 1: half the chord, in the ellipse's own axes
    let (sin, cos) = shape.rotation_deg.to_radians().sin_cos();
    let (dx, dy) = ((from[0] - to[0]) / 2.0, (from[1] - to[1]) / 2.0);
    let (x1, y1) = (cos * dx + sin * dy, cos * dy - sin * dx);
    // Radii too small to reach are scaled up (F.6.6)
    let lambda = (x1 / rx).powi(2) + (y1 / ry).powi(2);
    let grow = lambda.sqrt().max(1.0);
    rx *= grow;
    ry *= grow;
    // Step 2: the centre, on the side the two flags choose
    let denominator = (rx * y1).powi(2) + (ry * x1).powi(2);
    let factor = (((rx * ry).powi(2) - denominator) / denominator).max(0.0).sqrt();
    let factor = if shape.large == shape.sweep { -factor } else { factor };
    let (cx1, cy1) = (factor * rx * y1 / ry, -factor * ry * x1 / rx);
    let cx = cos * cx1 - sin * cy1 + (from[0] + to[0]) / 2.0;
    let cy = sin * cx1 + cos * cy1 + (from[1] + to[1]) / 2.0;
    // Step 3: the start angle and the swept angle
    let start = ((y1 - cy1) / ry).atan2((x1 - cx1) / rx);
    let end = ((-y1 - cy1) / ry).atan2((-x1 - cx1) / rx);
    let mut swept = (end - start).rem_euclid(TAU);
    if !shape.sweep && swept > 0.0 {
        swept -= TAU;
    }
    let steps = (swept.abs() / PI * TURN_STEPS / 2.0).ceil().max(1.0);
    let mut step = 1.0;
    while step < steps {
        let angle = start + swept * step / steps;
        let (px, py) = (rx * angle.cos(), ry * angle.sin());
        line.push([cos * px - sin * py + cx, sin * px + cos * py + cy]);
        step += f32::from(1u8);
    }
    // The exact end point, so the next command starts where the data says
    line.push(to);
}

/// The polylines of path data, in grid units. `None` for data that is not understood.
pub fn outline(data: &str) -> Option<Vec<Vec<Point>>> {
    let mut scan = Scanner { rest: data };
    let mut lines: Vec<Vec<Point>> = Vec::new();
    let mut line: Vec<Point> = Vec::new();
    let (mut at, mut start): (Point, Point) = ([0.0; 2], [0.0; 2]);
    // The second control point of the last curve, which `S` mirrors
    let mut control: Option<Point> = None;
    // The command in force; extra numbers repeat it
    let mut command = None;
    loop {
        // A letter starts a command; without one the last command repeats
        match scan.command() {
            Some(letter) => command = Some(letter),
            None if scan.rest.is_empty() => break,
            None => {}
        }
        let letter = command?;
        let origin = if letter.is_ascii_lowercase() { at } else { [0.0; 2] };
        let mut next_control = None;
        // Drawing after `Z` starts a new line at the sub-path start
        if line.is_empty() && !matches!(letter, 'M' | 'm') {
            line.push(at);
        }
        match letter.to_ascii_uppercase() {
            'M' => {
                lines.extend(Some(std::mem::take(&mut line)).filter(|l| l.len() > 1));
                at = scan.point(origin)?;
                start = at;
                line.push(at);
                // Further pairs after a move are lines
                command = Some(if letter == 'm' { 'l' } else { 'L' });
            }
            // Straight lines: to a point, horizontal, vertical
            'L' => {
                at = scan.point(origin)?;
                line.push(at);
            }
            'H' => {
                at = [origin[0] + scan.number()?, at[1]];
                line.push(at);
            }
            'V' => {
                at = [at[0], origin[1] + scan.number()?];
                line.push(at);
            }
            // Cubic curves, the second form with a mirrored first control point
            'C' | 'S' => {
                let c1 = if letter.eq_ignore_ascii_case(&'C') {
                    scan.point(origin)?
                } else {
                    // Mirror of the last control point, or the current point after a non-curve
                    control.map_or(at, |c| [2.0 * at[0] - c[0], 2.0 * at[1] - c[1]])
                };
                let c2 = scan.point(origin)?;
                let to = scan.point(origin)?;
                cubic(&mut line, at, c1, c2, to);
                next_control = Some(c2);
                at = to;
            }
            'A' => {
                let radius = scan.point([0.0; 2])?;
                let rotation_deg = scan.number()?;
                let large = scan.flag()?;
                let sweep = scan.flag()?;
                let to = scan.point(origin)?;
                arc(&mut line, at, to, &Arc { radius, rotation_deg, large, sweep });
                at = to;
            }
            'Z' => {
                // Close back to the sub-path start
                line.push(start);
                lines.push(std::mem::take(&mut line));
                at = start;
                command = None;
            }
            _ => return None,
        }
        control = next_control;
    }
    // The last sub-path; a lone move draws nothing
    lines.extend(Some(line).filter(|l| l.len() > 1));
    Some(lines)
}
