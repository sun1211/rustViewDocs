//! VML paths and formulas (`v:shape` path, `v:shapetype` formulas and adjust values) → SVG path data in a shape's box
//! (`$SRC` `word/vml-path.ts`; ECMA-376 Part 4 §19.1.2). The `h*` hint commands are ignored.

use std::f64::consts::{PI, TAU};

use vd_engine_base::js;
use vd_engine_base::package::xml::{XNode, attr, kid, kids};
use vd_engine_base::scene::BoxPt;

/// Most formulas evaluated and path tokens read (paths come from documents).
const MAX_FORMULAS: usize = 128;
const MAX_TOKENS: usize = 20_000;
/// Degrees are written in 65536ths ("fd" units).
const FD: f64 = 65_536.0;

/// One drawn part of a path: its SVG data and whether it is filled and stroked (`nf` / `ns` switch them off).
pub(super) struct Segment {
    pub d: String,
    pub fill: bool,
    pub stroke: bool,
}

/// A path token: a command or a value.
enum Token {
    Command(String),
    Value(f64),
}

/// The leading number of `text`, as JavaScript's `parseFloat`.
pub(super) fn parse_float(text: &str) -> Option<f64> {
    // The longest prefix that is a number
    let text = text.trim_start();
    // Sign, digits, one dot, then an exponent only when digits follow it
    let bytes = text.as_bytes();
    let mut end = 0;
    let mut dot = false;
    while let Some(&b) = bytes.get(end) {
        let sign = (b == b'+' || b == b'-') && (end == 0 || matches!(bytes.get(end - 1), Some(b'e' | b'E')));
        let exponent =
            matches!(b, b'e' | b'E') && end > 0 && matches!(bytes.get(end + 1), Some(b'0'..=b'9' | b'+' | b'-'));
        if !(sign || exponent || b.is_ascii_digit() || (b == b'.' && !dot)) {
            break;
        }
        dot |= b == b'.' || exponent;
        end += 1;
    }
    text.get(..end).and_then(|t| t.parse().ok()).filter(|v: &f64| v.is_finite())
}

/// A pair "a,b" of numbers, or the default.
fn pair(value: Option<&str>, or: (f64, f64)) -> (f64, f64) {
    let mut parts = value.unwrap_or("").split(',').map(parse_float);
    let a = parts.next().flatten().unwrap_or(or.0);
    (a, parts.next().flatten().unwrap_or(or.1))
}

/// `#n` and `@n` index into a list; anything out of range is 0.
fn at(list: &[f64], index: &str) -> f64 {
    index.parse::<usize>().ok().and_then(|i| list.get(i)).copied().unwrap_or(0.0)
}

/// The formulas (`v:f eqn="op a b c"`) in order; each may use the ones before it. Non-finite results become 0.
fn formulas(list: &[&str], adj: &[f64], named: &dyn Fn(&str) -> Option<f64>) -> Vec<f64> {
    // Formulas run in order, a bounded number
    let mut out: Vec<f64> = Vec::new();
    // Trigonometric operands are angles in fd
    let rad = |fd: f64| (fd / FD) * (PI / 180.0);
    for equation in list.iter().take(MAX_FORMULAS) {
        let mut words = equation.split_whitespace();
        let op = words.next().unwrap_or("").to_lowercase();
        // Operand kinds: adjust value, formula result, named quantity, number
        let mut operand = || {
            let Some(t) = words.next() else { return 0.0 };
            if let Some(n) = t.strip_prefix('#') {
                at(adj, n)
            } else if let Some(n) = t.strip_prefix('@') {
                at(&out, n)
            } else {
                named(&t.to_lowercase()).or_else(|| parse_float(t)).unwrap_or(0.0)
            }
        };
        // Operation name then up to three operands
        let (a, b, c) = (operand(), operand(), operand());
        // The operations of ECMA-376 Part 4 §19.1.2.6
        let v = match op.as_str() {
            "val" => a,
            "sum" => a + b - c,
            "product" | "prod" => {
                if c == 0.0 {
                    0.0
                } else {
                    (a * b) / c
                }
            }
            "mid" => (a + b) / 2.0,
            "abs" => a.abs(),
            "min" => a.min(b),
            // Arithmetic
            "max" => a.max(b),
            "if" => {
                if a > 0.0 {
                    b
                } else {
                    c
                }
            }
            "mod" => (a * a + b * b + c * c).sqrt(),
            "atan2" => (js::atan2(b, a) * 180.0 / PI) * FD,
            "sin" => a * js::sin(rad(b)),
            "cos" => a * js::cos(rad(b)),
            // Trigonometry takes fd angles
            "cosatan2" => a * js::cos(js::atan2(c, b)),
            "sinatan2" => a * js::sin(js::atan2(c, b)),
            "sqrt" => a.max(0.0).sqrt(),
            // Angle sums take whole degrees for b and c
            "sumangle" => a + b * FD - c * FD,
            "ellipse" => {
                if b == 0.0 {
                    0.0
                } else {
                    c * (1.0 - (a / b) * (a / b)).max(0.0).sqrt()
                }
            }
            "tan" => a * js::tan(rad(b)),
            _ => 0.0,
        };
        out.push(if v.is_finite() { v } else { 0.0 });
    }
    out
}

/// Path tokens: commands (letters) and values; ",," stands for an empty value, which is 0.
fn tokens(path: &str, value: &dyn Fn(&str) -> f64) -> Vec<Token> {
    // Case does not matter
    let chars: Vec<char> = path.chars().collect();
    let mut out = Vec::new();
    let (mut i, mut last_value) = (0usize, false);
    let get = |i: usize| chars.get(i).copied().unwrap_or('\0').to_ascii_lowercase();
    while i < chars.len() && out.len() <= MAX_TOKENS {
        // A command letter
        let (c, next) = (get(i), get(i + 1));
        // Two-letter commands first, then single letters, references and numbers, and commas
        let two = matches!(
            (c, next),
            ('a', 'e' | 'l' | 't' | 'r')
                | ('w', 'a' | 'r')
                | ('q', 'x' | 'y' | 'b')
                | ('n', 'f' | 's')
                | ('h', 'a'..='i')
        );
        if two {
            out.push(Token::Command([c, next].iter().collect()));
            (i, last_value) = (i + 2, false);
        } else if "mlcxetrv".contains(c) {
            out.push(Token::Command(c.to_string()));
            // A comma with no value before it is a zero
            (i, last_value) = (i + 1, false);
        } else if c == ',' {
            if !last_value {
                out.push(Token::Value(0.0));
            }
            (i, last_value) = (i + 1, false);
        } else {
            // "@n", "#n" or a signed number with an optional fraction
            let start = i;
            let mut end = i + usize::from(matches!(c, '@' | '#' | '-'));
            let digits = end;
            while get(end).is_ascii_digit() {
                end += 1;
            }
            // Anything unreadable is skipped
            if end == digits {
                i += 1;
                continue;
            }
            if !matches!(c, '@' | '#') && get(end) == '.' && get(end + 1).is_ascii_digit() {
                end += 1;
                while get(end).is_ascii_digit() {
                    end += 1;
                }
            }
            let text: String = chars.get(start..end).unwrap_or_default().iter().collect();
            out.push(Token::Value(value(&text)));
            (i, last_value) = (end, true);
        }
    }
    out
}

/// Where path coordinates land and the segments drawn so far.
struct Pen {
    origin: (f64, f64),
    scale: (f64, f64),
    frame: BoxPt,
    flip: (bool, bool),
    out: Vec<Segment>,
    d: String,
    fill: bool,
    stroke: bool,
    at: (f64, f64),
    start: (f64, f64),
}

impl Pen {
    /// Path space → box space, mirrored when flipped, to three decimals.
    fn map(&self, (x, y): (f64, f64)) -> String {
        // Mirroring reflects within the box
        let place = |v: f64, origin: f64, scale: f64, from: f64, size: f64, flip: bool| {
            // Three decimals are enough for points
            let t = (v - origin) * scale;
            js::round(if flip { from + size - t } else { from + t } * 1000.0) / 1000.0
        };
        let x = place(x, self.origin.0, self.scale.0, self.frame.x, self.frame.w, self.flip.0);
        let y = place(y, self.origin.1, self.scale.1, self.frame.y, self.frame.h, self.flip.1);
        format!("{} {}", js::number_to_string(x), js::number_to_string(y))
    }

    /// Ends the current segment.
    fn flush(&mut self) {
        // Fill and stroke are per segment
        let d = self.d.trim();
        if !d.is_empty() {
            self.out.push(Segment { d: d.to_owned(), fill: self.fill, stroke: self.stroke });
        }
        self.d.clear();
        (self.fill, self.stroke) = (true, true);
    }

    fn move_to(&mut self, p: (f64, f64)) {
        self.d += &format!("M{} ", self.map(p));
        (self.at, self.start) = (p, p);
    }

    fn line_to(&mut self, p: (f64, f64)) {
        self.d += &format!("L{} ", self.map(p));
        self.at = p;
    }

    fn curve_to(&mut self, a: (f64, f64), b: (f64, f64), p: (f64, f64)) {
        self.d += &format!("C{} {} {} ", self.map(a), self.map(b), self.map(p));
        self.at = p;
    }

    /// An elliptical arc from angle `from` through `sweep` radians (positive: clockwise); it starts with a line from
    /// the pen or a new subpath.
    fn arc(&mut self, centre: (f64, f64), radii: (f64, f64), from: f64, sweep: f64, connect: bool) {
        // Radii scale with the box
        let point = |a: f64| (centre.0 + radii.0 * js::cos(a), centre.1 + radii.1 * js::sin(a));
        // Each half turn is one arc command
        if connect && !self.d.is_empty() {
            self.line_to(point(from));
        } else {
            self.move_to(point(from));
        }
        // Split at half turns so every SVG arc is unambiguous (a full ellipse is two halves)
        let steps = (sweep.abs() / PI).ceil().clamp(1.0, 64.0) as u32;
        let mirrored = self.flip.0 != self.flip.1;
        let clockwise = u8::from((sweep > 0.0) != mirrored);
        let rx = js::number_to_string((radii.0 * self.scale.0).abs());
        let ry = js::number_to_string((radii.1 * self.scale.1).abs());
        for k in 1..=steps {
            let p = point(from + (sweep * f64::from(k)) / f64::from(steps));
            self.d += &format!("A{rx} {ry} 0 0 {clockwise} {} ", self.map(p));
            self.at = p;
        }
    }

    /// A quadratic spline: the last pair is the end, with implied on-curve points between the controls.
    fn spline(&mut self, mut points: Vec<(f64, f64)>) {
        // One point is a straight line
        let Some(end) = points.pop() else { return };
        if points.is_empty() {
            self.line_to(end);
            return;
        }
        // Midpoints join consecutive controls
        for (k, &control) in points.iter().enumerate() {
            let next = points.get(k + 1).map_or(end, |n| ((control.0 + n.0) / 2.0, (control.1 + n.1) / 2.0));
            self.d += &format!("Q{} {} ", self.map(control), self.map(next));
            self.at = next;
        }
    }

    /// One application of a command with its values.
    fn apply(&mut self, command: &str, v: &[f64], quadrant_x: &mut bool) {
        // Moves and lines, absolute and relative
        let get = |i: usize| v.get(i).copied().unwrap_or(0.0);
        // Quarter ellipses, centre arcs and box arcs
        let pair = |i: usize| (get(i), get(i + 1));
        let relative = |pen: &Self, i: usize| (pen.at.0 + get(i), pen.at.1 + get(i + 1));
        match command {
            "m" => self.move_to(pair(0)),
            "t" => self.move_to(relative(self, 0)),
            "l" => self.line_to(pair(0)),
            "r" => self.line_to(relative(self, 0)),
            "c" => self.curve_to(pair(0), pair(2), pair(4)),
            "v" => {
                let (a, b, p) = (relative(self, 0), relative(self, 2), relative(self, 4));
                self.curve_to(a, b, p);
            }
            "qx" | "qy" => {
                // A quarter ellipse leaving horizontally (qx) or vertically (qy); the next one turns the other way
                let ((x, y), (px, py), k) = (pair(0), self.at, 0.5523);
                // Curves
                if *quadrant_x {
                    self.curve_to((px + (x - px) * k, py), (x, y - (y - py) * k), (x, y));
                } else {
                    self.curve_to((px, py + (y - py) * k), (x - (x - px) * k, y), (x, y));
                }
                *quadrant_x = !*quadrant_x;
            }
            // Centre, radii, start angle and sweep (fd); ae connects with a line, al starts a new subpath
            "ae" | "al" => {
                let rad = |fd: f64| (fd / FD) * (PI / 180.0);
                self.arc(pair(0), pair(2), rad(get(4)), rad(get(5)), command == "ae");
            }
            // at/ar (counter-clockwise) and wa/wr (clockwise): the ellipse in a box, from one ray to another
            _ => {
                let (l, t, r, b) = (get(0), get(1), get(2), get(3));
                let centre = ((l + r) / 2.0, (t + b) / 2.0);
                let or_one = |v: f64| if v == 0.0 { 1.0 } else { v };
                let (rx, ry) = (or_one((r - l) / 2.0), or_one((b - t) / 2.0));
                let angle = |i: usize| js::atan2((get(i + 1) - centre.1) / ry, (get(i) - centre.0) / rx);
                let (from, to) = (angle(4), angle(6));
                let clockwise = command == "wa" || command == "wr";
                let mut sweep = to - from;
                if clockwise && sweep <= 0.0 {
                    sweep += TAU;
                } else if !clockwise && sweep >= 0.0 {
                    sweep -= TAU;
                }
                self.arc(centre, (rx.abs(), ry.abs()), from, sweep, command == "at" || command == "wa");
            }
        }
    }
}

/// How many values each command takes; more values repeat it.
fn arity(command: &str) -> usize {
    // Unknown commands take none
    match command {
        "m" | "l" | "t" | "r" | "qx" | "qy" => 2,
        "c" | "v" | "ae" | "al" => 6,
        "at" | "ar" | "wa" | "wr" => 8,
        _ => 0,
    }
}

/// Draws the tokens of a path.
fn draw(pen: &mut Pen, tokens: &[Token]) {
    // The run of values that starts at `from`
    let values_from = |from: usize| -> Vec<f64> {
        // Commands in order; stray values are passed over
        let rest = tokens.get(from..).unwrap_or_default();
        rest.iter().map_while(|t| if let Token::Value(v) = t { Some(*v) } else { None }).collect()
    };
    let mut i = 0;
    while let Some(token) = tokens.get(i) {
        i += 1;
        let Token::Command(command) = token else { continue };
        match command.as_str() {
            // Commands without values: close, end, no fill, no stroke
            "x" => {
                pen.d += "Z ";
                pen.at = pen.start;
            }
            "e" => pen.flush(),
            "nf" => pen.fill = false,
            "ns" => pen.stroke = false,
            "qb" => {
                let values = values_from(i);
                let points: Vec<(f64, f64)> = values.as_chunks::<2>().0.iter().map(|&[x, y]| (x, y)).collect();
                i += points.len() * 2;
                pen.spline(points);
            }
            other => {
                let values = values_from(i);
                let n = arity(other);
                if n == 0 {
                    i += values.len();
                    continue;
                }
                // qx and qy alternate
                let mut quadrant_x = other == "qx";
                for group in values.chunks_exact(n) {
                    // A path cannot make unlimited geometry out of one command
                    if pen.d.len() > 1_000_000 {
                        break;
                    }
                    pen.apply(other, group, &mut quadrant_x);
                    i += n;
                }
            }
        }
    }
    pen.flush();
}

/// The segments of a VML shape's path in its box, mirrored by the flips. Path, coordinate space, adjust values and
/// formulas come from the shape or, where it leaves them out, its shapetype. `None` without a path.
pub(super) fn vml_path(shape: &XNode, kind: Option<&XNode>, frame: BoxPt, flip: (bool, bool)) -> Option<Vec<Segment>> {
    // A shape without a path has no custom geometry
    let get = |name: &str| attr(Some(shape), name).or_else(|| attr(kind, name));
    let element = kid(Some(shape), "path").or_else(|| kid(kind, "path"));
    let path = get("path").or_else(|| attr(element, "v")).filter(|p| !p.is_empty())?;
    // The coordinate space: coordsize (default 21600 square) from coordorigin
    let (cw, ch) = pair(get("coordsize"), (21_600.0, 21_600.0));
    let (ox, oy) = pair(get("coordorigin"), (0.0, 0.0));
    let type_adj: Vec<&str> = attr(kind, "adj").unwrap_or("").split(',').take(MAX_FORMULAS).collect();
    let own_adj: Vec<&str> = attr(Some(shape), "adj").unwrap_or("").split(',').take(MAX_FORMULAS).collect();
    let adj: Vec<f64> = (0..type_adj.len().max(own_adj.len()))
        .map(|i| {
            let of = |list: &[&str]| list.get(i).and_then(|t| parse_float(t));
            // Adjust values: the shape's, else the shapetype's
            of(&own_adj).or_else(|| of(&type_adj)).unwrap_or(0.0)
        })
        .collect();
    // Named quantities: the coordinate space, and the box for formulas that scale by it
    let named = |name: &str| {
        Some(match name {
            "width" | "xrange" => cw,
            "height" | "yrange" => ch,
            "xcenter" => ox + cw / 2.0,
            "ycenter" => oy + ch / 2.0,
            "xlimo" | "ylimo" => 0.0,
            "hasstroke" | "hasfill" | "linedrawn" | "pixellinewidth" => 1.0,
            "pixelwidth" => (frame.w * 4.0) / 3.0,
            // Formulas feed the path's @ references
            "pixelheight" => (frame.h * 4.0) / 3.0,
            "emuwidth" => frame.w * 12_700.0,
            "emuheight" => frame.h * 12_700.0,
            "emuwidth2" => frame.w * 6350.0,
            "emuheight2" => frame.h * 6350.0,
            _ => return None,
        })
    };
    let list = kid(Some(shape), "formulas").or_else(|| kid(kind, "formulas"));
    let equations: Vec<&str> = kids(list, Some("f")).iter().map(|f| attr(Some(f), "eqn").unwrap_or("")).collect();
    let results = formulas(&equations, &adj, &named);
    // A zero-sized coordinate space maps one to one
    let value = |t: &str| {
        if let Some(n) = t.strip_prefix('@') {
            at(&results, n)
        } else if let Some(n) = t.strip_prefix('#') {
            at(&adj, n)
        } else {
            parse_float(t).unwrap_or(0.0)
        }
    };
    let mut pen = Pen {
        origin: (ox, oy),
        scale: (if cw == 0.0 { 1.0 } else { frame.w / cw }, if ch == 0.0 { 1.0 } else { frame.h / ch }),
        frame,
        // Draw, and keep only paths that draw
        flip,
        out: Vec::new(),
        d: String::new(),
        fill: true,
        stroke: true,
        at: (0.0, 0.0),
        start: (0.0, 0.0),
    };
    draw(&mut pen, &tokens(path, &value));
    Some(pen.out).filter(|s| !s.is_empty())
}
