//! What the functions share: reading arguments, criteria, lookups, aggregation and rounding.

use std::cmp::Ordering;

use vd_engine_base::js;

use crate::sheet::formula::ast::Node;
use crate::sheet::formula::eval::{Ctx, cells, compare, evaluate, scalar};
use crate::sheet::formula::value::{DIV0, Grid2, Scalar, Stop, VALUE, Value, numeric_text, to_bool, to_num, to_text};

pub type Res<T = Value> = Result<T, Stop>;
pub type Args<'a> = &'a [Node];

/// An error value becomes an early error.
pub fn check(v: Scalar) -> Res<Scalar> {
    // Only an error stops here
    match v {
        Scalar::Err(e) => Err(e.into()),
        v => Ok(v),
    }
}

/// Argument `i` as it is; `#VALUE!` where the formula leaves out one the function needs.
pub fn arg<'a>(a: Args<'a>, i: usize) -> Res<&'a Node> {
    a.get(i).ok_or(Stop::Value(VALUE))
}

/// Argument `i` when it is there and not empty.
pub fn given(a: Args<'_>, i: usize) -> Option<&Node> {
    a.get(i).filter(|n| **n != Node::Missing)
}

/// Argument `i` as one scalar, errors included.
pub fn one(a: Args<'_>, i: usize, c: &Ctx<'_>) -> Res<Scalar> {
    a.get(i).map_or(Ok(Scalar::Blank), |n| scalar(c, evaluate(n, c)?))
}

/// Argument `i` as a number.
pub fn num_or(a: Args<'_>, i: usize, c: &Ctx<'_>, default: f64) -> Res<f64> {
    if given(a, i).is_none() { Ok(default) } else { to_num(&check(one(a, i, c)?)?) }
}

pub fn num(a: Args<'_>, i: usize, c: &Ctx<'_>) -> Res<f64> {
    num_or(a, i, c, 0.0)
}

/// Argument `i` rounded down.
pub fn floor(a: Args<'_>, i: usize, c: &Ctx<'_>) -> Res<f64> {
    num(a, i, c).map(f64::floor)
}

/// Argument `i` as text.
pub fn txt(a: Args<'_>, i: usize, c: &Ctx<'_>) -> Res<std::rc::Rc<str>> {
    if given(a, i).is_none() { Ok("".into()) } else { to_text(&check(one(a, i, c)?)?) }
}

/// Argument `i` as a boolean.
pub fn flag(a: Args<'_>, i: usize, c: &Ctx<'_>, default: bool) -> Res<bool> {
    if given(a, i).is_none() { Ok(default) } else { to_bool(&check(one(a, i, c)?)?) }
}

/// Argument `i` as rows of scalars.
pub fn grid(a: Args<'_>, i: usize, c: &Ctx<'_>) -> Res<Grid2> {
    a.get(i).map_or(Ok(vec![vec![Scalar::Blank]]), |n| cells(c, evaluate(n, c)?))
}

/// A whole number out of a float; what no `i64` holds stops at its ends.
pub fn whole(x: f64) -> i64 {
    x as i64
}

/// Numbers for the aggregates: cells give only their numbers, direct arguments are converted. With `all`, text in
/// cells counts as 0 and booleans as 0 and 1.
fn collect(a: Args<'_>, c: &Ctx<'_>, all: bool) -> Res<Vec<f64>> {
    let mut out = Vec::new();
    // An empty argument is skipped
    for node in a.iter().filter(|n| **n != Node::Missing) {
        // A single value is coerced, and must be a number
        match evaluate(node, c)? {
            Value::One(v) => out.push(to_num(&check(v)?)?),
            many => {
                // Within arrays only numbers count, and with `all` booleans and texts too
                for v in cells(c, many)?.into_iter().flatten() {
                    match check(v)? {
                        Scalar::Num(n) => out.push(n),
                        Scalar::Bool(b) if all => out.push(f64::from(u8::from(b))),
                        Scalar::Text(_) if all => out.push(0.0),
                        _ => {}
                    }
                }
            }
        }
    }
    Ok(out)
}

pub fn numbers(a: Args<'_>, c: &Ctx<'_>) -> Res<Vec<f64>> {
    collect(a, c, false)
}

pub fn numbers_all(a: Args<'_>, c: &Ctx<'_>) -> Res<Vec<f64>> {
    collect(a, c, true)
}

/// The numbers of the first argument alone.
pub fn numbers_first(a: Args<'_>, c: &Ctx<'_>) -> Res<Vec<f64>> {
    numbers(std::slice::from_ref(arg(a, 0)?), c)
}

/// Every value of every argument in a row.
pub fn flat(a: Args<'_>, c: &Ctx<'_>) -> Res<Vec<Scalar>> {
    let mut out = Vec::new();
    // An empty argument is skipped
    for node in a.iter().filter(|n| **n != Node::Missing) {
        out.extend(cells(c, evaluate(node, c)?)?.into_iter().flatten());
    }
    Ok(out)
}

/// One UTF-16 unit without its case, as a JavaScript expression with the `i` flag compares it.
fn fold(unit: u16) -> u16 {
    let Some(c) = char::from_u32(unit.into()) else { return unit };
    // Only a letter with a single capital in the same range folds
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(u), None) if c.is_ascii() || !u.is_ascii() => u16::try_from(u32::from(u)).unwrap_or(unit),
        _ => unit,
    }
}

fn folded(text: &str) -> Vec<u16> {
    text.encode_utf16().map(fold).collect()
}

/// A piece of a wildcard pattern.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Glob {
    Unit(u16),
    Any,
    Run,
}

/// `*` is any run and `?` one unit; `~` before either makes it plain where `escapes` says so.
fn glob(pattern: &str, escapes: bool) -> Vec<Glob> {
    let units: Vec<u16> = pattern.encode_utf16().collect();
    let (star, mark, tilde) = (u16::from(b'*'), u16::from(b'?'), u16::from(b'~'));
    let mut out = Vec::new();
    // `*` stands for any run and `?` for one unit
    let mut rest = units.as_slice();
    while let Some((&unit, tail)) = rest.split_first() {
        rest = tail;
        // An escaped wildcard is consumed with its "~"
        if escapes && unit == tilde && tail.first().is_some_and(|u| *u == star || *u == mark) {
            out.extend(tail.first().map(|u| Glob::Unit(*u)));
            rest = tail.get(1..).unwrap_or_default();
            continue;
        }
        // Everything else stands for itself, whatever its case
        out.push(match unit {
            u if u == star => Glob::Run,
            u if u == mark => Glob::Any,
            u => Glob::Unit(fold(u)),
        });
    }
    out
}

/// Whether the pattern matches from the start of `text`: all of it, or with `prefix` only its beginning. `any` says
/// which units a wildcard may stand for. Backtracks only to the last run, so the cost is pattern × text.
fn glob_match(pattern: &[Glob], text: &[u16], prefix: bool, any: impl Fn(u16) -> bool) -> bool {
    let (mut p, mut t) = (0_usize, 0_usize);
    let mut run: Option<(usize, usize)> = None;
    // Without recursion: only the last run is ever retried
    loop {
        match (pattern.get(p), text.get(t)) {
            // The pattern is used up: done, unless text is left that has to match too
            (None, None) => return true,
            (None, Some(_)) if prefix => return true,
            (Some(Glob::Run), _) => {
                run = Some((p, t));
                p = p.saturating_add(1);
                continue;
            }
            // One unit for one unit
            (Some(Glob::Unit(u)), Some(v)) if u == v => {
                (p, t) = (p.saturating_add(1), t.saturating_add(1));
                continue;
            }
            (Some(Glob::Any), Some(v)) if any(*v) => {
                (p, t) = (p.saturating_add(1), t.saturating_add(1));
                continue;
            }
            _ => {}
        }
        // No match here: the last run takes one more unit, if it may
        let Some((at, from)) = run else { return false };
        if !text.get(from).is_some_and(|v| any(*v)) {
            return false;
        }
        run = Some((at, from.saturating_add(1)));
        (p, t) = (at.saturating_add(1), from.saturating_add(1));
    }
}

/// Where `SEARCH` finds its pattern in `text`, in UTF-16 units. A wildcard does not cross a line.
pub fn search(pattern: &str, text: &str, c: &Ctx<'_>) -> Res<Option<usize>> {
    // There is no escape here, and a wildcard stays within its line
    let (pattern, text) = (glob(pattern, false), folded(text));
    let same_line = |u: u16| !matches!(u, 0x0a | 0x0d | 0x2028 | 0x2029);
    // The first position where the pattern matches
    for start in 0..=text.len() {
        c.tick()?;
        if glob_match(&pattern, text.get(start..).unwrap_or_default(), true, same_line) {
            return Ok(Some(start));
        }
    }
    Ok(None)
}

/// A criterion of the `…IF` functions: `<5`, `>=x`, `<>a`, `a*`, `?b` or a plain value.
pub struct Criterion {
    op: &'static str,
    /// What it compares with: a number where the text is one.
    target: Scalar,
    empty: bool,
    wild: Option<Vec<Glob>>,
}

impl Criterion {
    pub fn new(c: &Scalar) -> Res<Self> {
        let plain = |target| Self { op: "=", target, empty: false, wild: None };
        // A number or boolean matches itself
        if let Scalar::Num(_) | Scalar::Bool(_) = c {
            return Ok(plain(c.clone()));
        }
        let text = to_text(c)?;
        let ops = ["<=", ">=", "<>", "<", ">", "="];
        let op = ops.into_iter().find(|op| text.starts_with(op));
        let rhs = op.and_then(|op| text.strip_prefix(op)).unwrap_or(&text);
        let op = op.unwrap_or("=");
        // Wildcards only make sense for equality
        let wild = (rhs.contains(['*', '?']) && matches!(op, "=" | "<>")).then(|| glob(rhs, true));
        let target = numeric_text(rhs).map_or_else(|| Scalar::Text(rhs.into()), Scalar::Num);
        Ok(Self { op, target, empty: rhs.is_empty(), wild })
    }

    pub fn test(&self, v: &Scalar) -> bool {
        let blank = *v == Scalar::Blank || matches!(v, Scalar::Text(t) if t.is_empty());
        // Wildcards match text only
        if let Some(wild) = &self.wild {
            let found = matches!(v, Scalar::Text(t) if glob_match(wild, &folded(t), false, |_| true));
            return found == (self.op == "=");
        }
        // Nothing after the operator is about blank cells
        match (self.empty, self.op) {
            (true, "=") => return blank,
            (true, "<>") => return !blank,
            _ => {}
        }
        // A number is compared with numbers only; anything else is just different
        if matches!((&self.target, v), (Scalar::Num(_), t) if !matches!(t, Scalar::Num(_))) {
            return self.op == "<>";
        }
        let order = compare(v, &self.target);
        match self.op {
            "<" => order.is_lt(),
            ">" => order.is_gt(),
            "<=" => order.is_le(),
            ">=" => order.is_ge(),
            "<>" => order.is_ne(),
            _ => order.is_eq() && *v != Scalar::Blank,
        }
    }
}

pub type Mask = Vec<Vec<bool>>;

/// Which cells of a grid pass a criterion.
pub fn mask(g: &Grid2, test: &Criterion) -> Mask {
    g.iter().map(|row| row.iter().map(|v| test.test(v)).collect()).collect()
}

/// The cells where every (range, criterion) pair from argument `start` on matches.
pub fn match_mask(a: Args<'_>, c: &Ctx<'_>, start: usize) -> Res<Mask> {
    let mut all: Option<Mask> = None;
    // Ranges and criteria come in pairs
    let mut i = start;
    while i.saturating_add(1) < a.len() {
        let g = grid(a, i, c)?;
        let next = mask(&g, &Criterion::new(&one(a, i.saturating_add(1), c)?)?);
        // The first pair sets the shape; a later range that is smaller matches nothing beyond its end
        all = Some(match all {
            None => next,
            // A cell has to meet every criterion
            Some(mut all) => {
                for (r, row) in all.iter_mut().enumerate() {
                    for (col, ok) in row.iter_mut().enumerate() {
                        *ok = *ok && next.get(r).and_then(|m| m.get(col)).copied().unwrap_or(false);
                    }
                }
                all
            }
        });
        i = i.saturating_add(2);
    }
    Ok(all.unwrap_or_default())
}

/// The numbers of a grid at the cells a mask selects.
pub fn masked(g: &Grid2, mask: &Mask) -> Vec<f64> {
    // The mask gives the order, row by row
    let mut out = Vec::new();
    for (r, row) in mask.iter().enumerate() {
        for (c, _) in row.iter().enumerate().filter(|(_, ok)| **ok) {
            // Cells that are no numbers do not count
            if let Some(Scalar::Num(n)) = g.get(r).and_then(|line| line.get(c)) {
                out.push(*n);
            }
        }
    }
    out
}

pub fn sum(xs: &[f64]) -> f64 {
    xs.iter().fold(0.0, |a, b| a + b)
}

pub fn mean(xs: &[f64]) -> Res<f64> {
    if xs.is_empty() { Err(DIV0.into()) } else { Ok(sum(xs) / xs.len() as f64) }
}

/// Variance of a sample (divided by n - 1) or of everything (by n).
pub fn variance(xs: &[f64], sample: bool) -> Res<f64> {
    let least = if sample { 2 } else { 1 };
    // Too few values have no variance
    if xs.len() < least {
        return Err(DIV0.into());
    }
    // The mean of the squared distances; a sample divides by one less
    let n = xs.len() as f64;
    let m = sum(xs) / n;
    let squares: Vec<f64> = xs.iter().map(|x| (x - m) * (x - m)).collect();
    Ok(sum(&squares) / (n - if sample { 1.0 } else { 0.0 }))
}

/// Largest and smallest; 0 of nothing.
pub fn max(xs: &[f64]) -> f64 {
    xs.iter().copied().reduce(f64::max).unwrap_or(0.0)
}

pub fn min(xs: &[f64]) -> f64 {
    xs.iter().copied().reduce(f64::min).unwrap_or(0.0)
}

pub fn sorted(mut xs: Vec<f64>) -> Vec<f64> {
    xs.sort_by(f64::total_cmp);
    xs
}

/// `Math.sign`.
pub fn sign(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { x } else { x.signum() }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Rounding {
    Near,
    Up,
    Down,
}

/// Rounds to `d` places as Excel does. The digits are moved in the text of the number, so that 1.005 × 100 is not
/// 100.49999.
pub fn round(x: f64, d: f64, mode: Rounding) -> f64 {
    let moved =
        |n: f64, places: f64| js::to_number(&format!("{}e{}", js::number_to_string(n), js::number_to_string(places)));
    // Moves the decimal point through the text, as `$SRC` does, so that 1.005 rounds as it reads
    let places = d.trunc();
    let shifted = moved(x.abs(), places);
    // A number written with an exponent cannot take a second one
    let s = if shifted.is_finite() { shifted } else { x.abs() * js::pow(10.0, places) };
    let r = match mode {
        Rounding::Near => js::round(s + 1e-9),
        Rounding::Up => (s - 1e-9).ceil(),
        Rounding::Down => (s + 1e-9).floor(),
    };
    sign(x) * moved(r, -places)
}

/// How a lookup compares.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Match {
    Exact,
    /// The largest value that is not above the key, in ascending data.
    Below,
    /// The last value that is not below the key.
    Above,
}

/// Where a key is found in a row or column.
pub fn lookup(vec: &[Scalar], key: &Scalar, mode: Match) -> Res<Option<usize>> {
    if mode == Match::Exact {
        // Text with wildcards is a pattern
        if matches!(key, Scalar::Text(t) if t.contains(['*', '?'])) {
            let test = Criterion::new(key)?;
            return Ok(vec.iter().position(|v| test.test(v)));
        }
        return Ok(vec.iter().position(|v| *v != Scalar::Blank && compare(v, key).is_eq()));
    }
    // Blanks are skipped, but still counted
    let mut best = None;
    for (i, v) in vec.iter().enumerate().filter(|(_, v)| **v != Scalar::Blank) {
        // Ascending data ends the search at the first larger value
        match (mode, compare(v, key)) {
            (Match::Below, Ordering::Less | Ordering::Equal) | (Match::Above, Ordering::Greater | Ordering::Equal) => {
                best = Some(i);
            }
            (Match::Below, Ordering::Greater) => break,
            _ => {}
        }
    }
    Ok(best)
}
