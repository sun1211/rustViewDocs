//! Port of `$SRC` `raster/path.ts`: path data → flattened polylines in device pixels (M L H V C Q Z).

use crate::math;

/// x' = a·x + c·y + e, y' = b·x + d·y + f.
#[derive(Clone, Copy, Debug)]
pub struct Transform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Transform {
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }
    /// `self` after `m`.
    pub fn compose(&self, m: &Transform) -> Transform {
        Transform {
            a: self.a * m.a + self.c * m.b,
            b: self.b * m.a + self.d * m.b,
            c: self.a * m.c + self.c * m.d,
            d: self.b * m.c + self.d * m.d,
            e: self.a * m.e + self.c * m.f + self.e,
            f: self.b * m.e + self.d * m.f + self.f,
        }
    }
    /// Scale factor along x (stroke widths).
    pub fn x_scale(&self) -> f64 {
        math::hypot(self.a, self.b)
    }
}

/// A flattened subpath `[x0, y0, x1, y1, …]`.
#[derive(Clone, Debug)]
pub struct Polyline {
    pub pts: Vec<f64>,
    pub closed: bool,
}

/// Most tokens accepted (paths come from documents).
const MAX_TOKENS: usize = 200_000;

enum Token {
    Command(char),
    Number(f64),
}

/// The tokens `$SRC`'s regular expression finds: command letters and numbers; anything else is skipped.
fn tokens(d: &str) -> Vec<Token> {
    let b = d.as_bytes();
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() && out.len() <= MAX_TOKENS {
        let c = b[i] as char;
        if "MLHVCSQTAZmlhvcsqtaz".contains(c) {
            out.push(Token::Command(c));
            i += 1;
            continue;
        }
        // -?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?
        let start = i;
        let mut j = i + usize::from(c == '-');
        if digit(j) {
            while digit(j) {
                j += 1;
            }
            if b.get(j) == Some(&b'.') {
                j += 1;
                while digit(j) {
                    j += 1;
                }
            }
        } else if b.get(j) == Some(&b'.') && digit(j + 1) {
            j += 1;
            while digit(j) {
                j += 1;
            }
        } else {
            i += 1;
            continue;
        }
        if matches!(b.get(j), Some(b'e' | b'E')) {
            let k = j + 1 + usize::from(matches!(b.get(j + 1), Some(b'+' | b'-')));
            if digit(k) {
                j = k;
                while digit(j) {
                    j += 1;
                }
            }
        }
        out.push(Token::Number(d[start..j].parse().unwrap_or(0.0)));
        i = j;
    }
    out
}

/// Parses path data and flattens it under `t`. An unsupported command ends parsing.
pub fn flatten(d: &str, t: &Transform) -> Vec<Polyline> {
    let tokens = tokens(d);
    if tokens.len() > MAX_TOKENS {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut cur: Vec<f64> = Vec::new();
    let flush = |cur: &mut Vec<f64>, closed: bool, out: &mut Vec<Polyline>| {
        let pts = std::mem::take(cur);
        if pts.len() >= 4 {
            out.push(Polyline { pts, closed });
        }
    };
    let (mut i, mut cmd) = (0, ' ');
    let (mut x, mut y, mut sx, mut sy) = (0.0, 0.0, 0.0, 0.0);
    while i < tokens.len() {
        if let Token::Command(c) = tokens[i] {
            cmd = c;
            i += 1;
            if c == 'Z' || c == 'z' {
                flush(&mut cur, true, &mut out);
                (x, y) = (sx, sy);
                continue;
            }
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        // A missing or non-numeric argument reads as 0 and consumes its token, as `Number(tokens[i++])` does
        let mut num = || {
            let v = match tokens.get(i) {
                Some(Token::Number(v)) if v.is_finite() => *v,
                _ => 0.0,
            };
            i += 1;
            v
        };
        let emit = |cur: &mut Vec<f64>, px: f64, py: f64| {
            let (a, b) = t.apply(px, py);
            cur.extend([a, b]);
        };
        match cmd.to_ascii_uppercase() {
            'M' => {
                flush(&mut cur, false, &mut out);
                (x, y) = (ox + num(), oy + num());
                (sx, sy) = (x, y);
                emit(&mut cur, x, y);
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' => {
                (x, y) = (ox + num(), oy + num());
                emit(&mut cur, x, y);
            }
            'H' => {
                x = ox + num();
                emit(&mut cur, x, y);
            }
            'V' => {
                y = oy + num();
                emit(&mut cur, x, y);
            }
            'C' => {
                let p1 = (ox + num(), oy + num());
                let p2 = (ox + num(), oy + num());
                let p3 = (ox + num(), oy + num());
                cubic(&mut cur, t, (x, y), p1, p2, p3);
                (x, y) = p3;
            }
            'Q' => {
                let (x1, y1) = (ox + num(), oy + num());
                let (x2, y2) = (ox + num(), oy + num());
                // The quadratic raised to a cubic
                let p1 = (x + (2.0 / 3.0) * (x1 - x), y + (2.0 / 3.0) * (y1 - y));
                let p2 = (x2 + (2.0 / 3.0) * (x1 - x2), y2 + (2.0 / 3.0) * (y1 - y2));
                cubic(&mut cur, t, (x, y), p1, p2, (x2, y2));
                (x, y) = (x2, y2);
            }
            _ => return out,
        }
    }
    flush(&mut cur, false, &mut out);
    out
}

fn cubic(cur: &mut Vec<f64>, t: &Transform, p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64)) {
    let (a, b, c, d) = (t.apply(p0.0, p0.1), t.apply(p1.0, p1.1), t.apply(p2.0, p2.1), t.apply(p3.0, p3.1));
    // About one segment per 3 device pixels of the control polygon, 2 to 64
    let len = math::hypot(b.0 - a.0, b.1 - a.1) + math::hypot(c.0 - b.0, c.1 - b.1) + math::hypot(d.0 - c.0, d.1 - c.1);
    let n = (len / 3.0).ceil().clamp(2.0, 64.0) as u32;
    for k in 1..=n {
        let s = f64::from(k) / f64::from(n);
        let u = 1.0 - s;
        cur.push(u * u * u * a.0 + 3.0 * u * u * s * b.0 + 3.0 * u * s * s * c.0 + s * s * s * d.0);
        cur.push(u * u * u * a.1 + 3.0 * u * u * s * b.1 + 3.0 * u * s * s * c.1 + s * s * s * d.1);
    }
}
