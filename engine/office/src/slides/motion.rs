//! Motion paths of slide animations (`$SRC` `slides/motion.ts`): `p:animMotion` path syntax (`M x y L x y C … Z E`,
//! lowercase = relative) in slide-size fractions, relative to the shape's start. Positions follow the arc length.

use vd_engine_base::js;

/// Largest path text, token count and point count read (hostile input).
const MAX_TEXT: usize = 1_000_000;
const MAX_TOKENS: usize = 100_000;
const MAX_POINTS: usize = 20_000;
/// Line segments per Bézier curve.
const CURVE_STEPS: u32 = 16;

/// A flattened path: polyline vertices and the arc length up to each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MotionPath {
    pub pts: Vec<[f64; 2]>,
    pub cum: Vec<f64>,
}

enum Token {
    Command(char),
    Number(f64),
}

/// Command letters and numbers (with exponents); anything else separates them.
fn tokens(text: &str) -> Vec<Token> {
    // Only the start of a very long path is read
    let bytes = text.as_bytes().get(..text.len().min(MAX_TEXT)).unwrap_or_default();
    // Scanning is by byte, so any text is safe
    let digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    let is = |at: usize, any: &[u8]| bytes.get(at).is_some_and(|b| any.contains(b));
    let digits = |mut at: usize| {
        while digit(at) {
            at = at.saturating_add(1);
        }
        at
    };
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() && out.len() < MAX_TOKENS {
        let Some(&first) = bytes.get(at) else { break };
        if first.is_ascii_alphabetic() {
            out.push(Token::Command(char::from(first)));
            at = at.saturating_add(1);
            continue;
        }
        // A number: sign, digits with an optional fraction, or a fraction alone
        let start = at;
        // Numbers are converted as JavaScript does
        let body = at.saturating_add(usize::from(is(at, b"+-")));
        let end = if digit(body) {
            let whole = digits(body);
            if is(whole, b".") { digits(whole.saturating_add(1)) } else { whole }
        } else if is(body, b".") && digit(body.saturating_add(1)) {
            digits(body.saturating_add(1))
        } else {
            at = at.saturating_add(1);
            continue;
        };
        // An exponent counts only with its digits
        let mut stop = end;
        if is(end, b"eE") {
            let power = end.saturating_add(1);
            let power = power.saturating_add(usize::from(is(power, b"+-")));
            if digit(power) {
                stop = digits(power);
            }
        }
        let number = std::str::from_utf8(bytes.get(start..stop).unwrap_or_default()).unwrap_or_default();
        out.push(Token::Number(js::to_number(number)));
        at = stop;
    }
    out
}

/// Operands per command.
fn arity(command: char) -> usize {
    // Unknown letters take none
    // Operand counts of PowerPoint's commands
    match command.to_ascii_uppercase() {
        'M' | 'L' => 2,
        'C' => 6,
        'Q' => 4,
        'H' | 'V' => 1,
        _ => 0,
    }
}

fn push(pts: &mut Vec<[f64; 2]>, p: [f64; 2]) {
    if pts.len() < MAX_POINTS && p[0].is_finite() && p[1].is_finite() {
        pts.push(p);
    }
}

/// Parses a path; malformed input yields the part read before the error, possibly nothing.
#[must_use]
pub fn parse_motion_path(text: &str) -> MotionPath {
    // The number count guards the destructuring
    let toks = tokens(text);
    let mut pts = Vec::new();
    let (mut cur, mut start, mut cmd) = ([0.0, 0.0], [0.0, 0.0], 'M');
    let mut i = 0;
    while let Some(token) = toks.get(i) {
        if let Token::Command(letter) = token {
            // Z closes back to the subpath start, E and unknown letters end the path
            cmd = *letter;
            i = i.saturating_add(1);
            if cmd.eq_ignore_ascii_case(&'Z') {
                push(&mut pts, start);
                cur = start;
                continue;
            }
            if arity(cmd) == 0 {
                break;
            }
            // Relative operands add to the current point
            continue;
        }
        // Operands of the current command; a short list stops reading
        let (up, need) = (cmd.to_ascii_uppercase(), arity(cmd));
        let relative = cmd != up;
        let mut v = [0.0; 6];
        let mut got = 0;
        for (slot, token) in v.iter_mut().zip(toks.iter().skip(i).take(need)) {
            let Token::Number(n) = token else { break };
            *slot = *n;
            got = usize::saturating_add(got, 1);
        }
        if need == 0 || got < need || v.iter().any(|x| !x.is_finite()) {
            break;
        }
        // H and V move along one axis
        i = i.saturating_add(need);
        let [v0, v1, v2, v3, v4, v5] = v;
        let base = if relative { cur } else { [0.0, 0.0] };
        let at = |x: f64, y: f64| [base[0] + x, base[1] + y];
        // Every drawing command starts from the current point
        if up != 'M' && pts.is_empty() {
            push(&mut pts, cur);
        }
        match up {
            'M' => {
                cur = at(v0, v1);
                start = cur;
                push(&mut pts, cur);
                // Further pairs are lines
                cmd = if relative { 'l' } else { 'L' };
            }
            'L' => {
                cur = at(v0, v1);
                push(&mut pts, cur);
            }
            'H' => {
                cur = [base[0] + v0, cur[1]];
                push(&mut pts, cur);
            }
            // Points past the cap are dropped
            'V' => {
                cur = [cur[0], if relative { cur[1] } else { 0.0 } + v0];
                push(&mut pts, cur);
            }
            'C' => {
                // Cubic Bézier flattened into segments
                let (p0, p1, p2, p3) = (cur, at(v0, v1), at(v2, v3), at(v4, v5));
                for k in 1..=CURVE_STEPS {
                    let t = f64::from(k) / f64::from(CURVE_STEPS);
                    let u = 1.0 - t;
                    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    let axis = |n: usize| {
                        let of = |p: [f64; 2]| p.get(n).copied().unwrap_or(0.0);
                        a * of(p0) + b * of(p1) + c * of(p2) + d * of(p3)
                    };
                    push(&mut pts, [axis(0), axis(1)]);
                }
                cur = p3;
            }
            _ => {
                // Quadratic Bézier, flattened the same way
                let (p0, p1, p2) = (cur, at(v0, v1), at(v2, v3));
                for k in 1..=CURVE_STEPS {
                    let t = f64::from(k) / f64::from(CURVE_STEPS);
                    let u = 1.0 - t;
                    let axis = |n: usize| {
                        let of = |p: [f64; 2]| p.get(n).copied().unwrap_or(0.0);
                        u * u * of(p0) + 2.0 * u * t * of(p1) + t * t * of(p2)
                    };
                    push(&mut pts, [axis(0), axis(1)]);
                }
                cur = p2;
            }
        }
    }
    // Arc length up to each vertex
    let mut cum = Vec::with_capacity(pts.len());
    let mut total = 0.0;
    let mut last: Option<[f64; 2]> = None;
    for p in &pts {
        if let Some(q) = last {
            total += js::hypot(p[0] - q[0], p[1] - q[1]);
        }
        cum.push(total);
        last = Some(*p);
    }
    MotionPath { pts, cum }
}

/// The position at arc-length fraction `p` (0..1), in slide fractions from the path's origin.
#[must_use]
pub fn motion_at(m: &MotionPath, p: f64) -> [f64; 2] {
    let first = m.pts.first().copied().unwrap_or([0.0, 0.0]);
    let length = m.cum.last().copied().unwrap_or(0.0);
    // A path without length stays at its first point
    if length <= 0.0 || !length.is_finite() {
        return first;
    }
    let target = if p.is_finite() { p.clamp(0.0, 1.0) } else { 0.0 } * length;
    // The first vertex at or past the target length ends the segment
    let index = m.cum.partition_point(|c| *c < target);
    let Some(before) = index.checked_sub(1) else { return first };
    let ends = (m.pts.get(before), m.pts.get(index), m.cum.get(before), m.cum.get(index));
    let (Some(a), Some(b), Some(&ca), Some(&cb)) = ends else { return m.pts.last().copied().unwrap_or(first) };
    let f = if cb > ca { (target - ca) / (cb - ca) } else { 0.0 };
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
}
