//! Formula evaluator (`$SRC` `sheet/formula/eval.ts`): operators, references, names and element-wise arrays.

use std::cell::Cell;

use vd_contracts::CivilDateTime;
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS, parse_a1};
use vd_engine_base::js;

use super::ast::{Link, Node, chain, parse_formula};
use super::dates::ymd_to_serial;
use super::functions;
use super::value::{DIV0, FErr, Grid2, NAME, NUM, REF, RangeVal, Scalar, Stop, VALUE, Value, to_bool, to_num, to_text};
use crate::sheet::model::Raw;

/// Values one formula may read or build as arrays. `$SRC` has no bound: a reference to a whole sheet with one cell in
/// its far corner would exhaust memory. More gives `#NUM!`.
pub const MAX_ARRAY_CELLS: usize = 5_000_000;
/// Longest text a formula may build, in bytes; more gives `#VALUE!`. Excel stops at 32,767 characters.
pub const MAX_TEXT: usize = 1_000_000;
/// Names are looked into only this deep in an expression: a name may refer to itself.
const MAX_NAME_NESTING: u32 = 128;

/// Where cells and names come from.
pub trait Grid {
    /// The sheet of that name, whatever its case.
    fn sheet(&self, name: &str) -> Option<usize>;
    /// Last used row and column, -1 when the sheet is empty.
    fn used(&self, sheet: usize) -> (i64, i64);
    /// The value of a cell; `depth` counts the formulas waiting for it.
    fn cell(&self, sheet: usize, row: i64, col: i64, depth: u32) -> Result<Scalar, Stop>;
    /// The text of a defined name, one of this sheet first.
    fn name(&self, sheet: usize, name: &str) -> Option<String>;
    fn date1904(&self) -> bool;
    /// Called now and then: says when to stop.
    fn poll(&self) -> Result<(), Stop>;
}

/// Where a formula sits, and what it has used up.
pub struct Ctx<'a> {
    pub grid: &'a dyn Grid,
    pub sheet: usize,
    pub row: i64,
    pub col: i64,
    pub depth: u32,
    pub now: CivilDateTime,
    nest: Cell<u32>,
    spent: Cell<usize>,
    ticks: Cell<u32>,
}

impl<'a> Ctx<'a> {
    pub fn new(grid: &'a dyn Grid, sheet: usize, (row, col): (i64, i64), depth: u32, now: CivilDateTime) -> Self {
        // Every formula starts with the full budget
        Self { grid, sheet, row, col, depth, now, nest: Cell::new(0), spent: Cell::new(0), ticks: Cell::new(0) }
    }

    /// Reads a cell.
    pub fn cell(&self, sheet: usize, row: i64, col: i64) -> Result<Scalar, Stop> {
        self.grid.cell(sheet, row, col, self.depth)
    }

    /// Asks every thousand steps whether to stop, so that one long formula can be interrupted too.
    pub fn tick(&self) -> Result<(), Stop> {
        self.ticks.set(self.ticks.get().wrapping_add(1));
        if self.ticks.get().is_multiple_of(1000) { self.grid.poll() } else { Ok(()) }
    }

    /// Counts `rows` × `cols` array cells against [`MAX_ARRAY_CELLS`].
    pub fn spend(&self, rows: usize, cols: usize) -> Result<(), Stop> {
        let spent = self.spent.get().saturating_add(rows.saturating_mul(cols));
        self.spent.set(spent);
        if spent > MAX_ARRAY_CELLS { Err(NUM.into()) } else { Ok(()) }
    }

    /// Now as a serial: the fraction is the time of day.
    pub fn now_serial(&self) -> f64 {
        let at = self.now;
        let day = ymd_to_serial(at.year.into(), at.month.into(), at.day.into(), self.grid.date1904());
        let seconds = f64::from(at.hour) * 3600.0 + f64::from(at.minute) * 60.0 + f64::from(at.second);
        // The time of day is the fraction of the day
        day + seconds / 86_400.0
    }
}

/// Text as a value, within [`MAX_TEXT`].
pub fn text(s: String) -> Result<Value, Stop> {
    if s.len() > MAX_TEXT { Err(VALUE.into()) } else { Ok(Value::One(Scalar::Text(s.into()))) }
}

/// A stored value as a scalar.
#[must_use]
pub fn raw_to_scalar(raw: &Raw) -> Scalar {
    // One to one: a stored error stays an error
    match raw {
        Raw::Number(v) => Scalar::Num(*v),
        Raw::Text(v) => Scalar::Text(v.as_str().into()),
        Raw::Bool(v) => Scalar::Bool(*v),
        Raw::Error(v) => Scalar::Err(FErr(v.clone().into())),
        // A cell without a value
        Raw::Blank => Scalar::Blank,
    }
}

/// Clamps a range to the used area, so that a whole column stays bounded.
pub fn clamp_range(ctx: &Ctx<'_>, r: RangeVal) -> RangeVal {
    let (last_row, last_col) = ctx.grid.used(r.sheet);
    RangeVal { r1: r.r1.min(r.r0.max(last_row)), c1: r.c1.min(r.c0.max(last_col)), ..r }
}

/// How many rows or columns lie between two corners.
fn span(from: i64, to: i64) -> usize {
    usize::try_from(to.saturating_sub(from).saturating_add(1)).unwrap_or(0)
}

/// Every scalar of a value, row by row.
pub fn cells(ctx: &Ctx<'_>, v: Value) -> Result<Grid2, Stop> {
    let r = match v {
        Value::Range(r) => clamp_range(ctx, r),
        Value::Matrix(rows) => return Ok(rows),
        Value::One(v) => return Ok(vec![vec![v]]),
    };
    ctx.spend(span(r.r0, r.r1), span(r.c0, r.c1))?;
    // Formulas not calculated yet are all collected before giving up, so one retry reads the whole range
    let mut pending = false;
    let mut out = Vec::new();
    // Row by row, as the functions read it
    for row in r.r0..=r.r1 {
        let mut line = Vec::with_capacity(span(r.c0, r.c1));
        for col in r.c0..=r.c1 {
            ctx.tick()?;
            match ctx.cell(r.sheet, row, col) {
                // Any other stop ends the reading at once
                Ok(v) => line.push(v),
                Err(Stop::Pending) => pending = true,
                Err(stop) => return Err(stop),
            }
        }
        out.push(line);
    }
    if pending { Err(Stop::Pending) } else { Ok(out) }
}

/// A value reduced to one scalar.
pub fn scalar(ctx: &Ctx<'_>, v: Value) -> Result<Scalar, Stop> {
    match v {
        Value::One(v) => Ok(v),
        // Arrays use their top-left element
        Value::Matrix(rows) => Ok(rows.into_iter().next().and_then(|r| r.into_iter().next()).unwrap_or_default()),
        // A single row or column is read where it crosses the formula's own column or row
        Value::Range(r) if r.r0 == r.r1 => ctx.cell(r.sheet, r.r0, ctx.col.max(r.c0).min(r.c1)),
        Value::Range(r) if r.c0 == r.c1 => ctx.cell(r.sheet, ctx.row.max(r.r0).min(r.r1), r.c0),
        Value::Range(_) => Ok(Scalar::Err(VALUE)),
    }
}

/// An early error becomes the value; waiting and stopping pass through.
pub fn guard(result: Result<Scalar, Stop>) -> Result<Scalar, Stop> {
    // Only an error is a value
    match result {
        Err(Stop::Value(e)) => Ok(Scalar::Err(e)),
        other => other,
    }
}

/// Applies a scalar operation; element by element when either side is an array. A single row or column stretches.
fn broadcast(
    ctx: &Ctx<'_>,
    a: Value,
    b: Value,
    f: impl Fn(&Scalar, &Scalar) -> Result<Scalar, Stop>,
) -> Result<Value, Stop> {
    // Plain scalars skip the array path
    if let (Value::One(a), Value::One(b)) = (&a, &b) {
        return f(a, b).map(Value::One);
    }
    let (a, b) = (cells(ctx, a)?, cells(ctx, b)?);
    let width = |m: &Grid2| m.first().map_or(0, Vec::len);
    let (rows, cols) = (a.len().max(b.len()), width(&a).max(width(&b)));
    ctx.spend(rows, cols)?;
    // A cell of an operand, blank where the operand is smaller than the result
    let at = |m: &Grid2, r: usize, c: usize| {
        let row = if m.len() == 1 { m.first() } else { m.get(r) };
        row.and_then(|row| row.get(if width(m) == 1 { 0 } else { c })).cloned().unwrap_or_default()
    };
    // Each element keeps its own error
    let line = |r: usize| (0..cols).map(|c| guard(f(&at(&a, r, c), &at(&b, r, c)))).collect();
    Ok(Value::Matrix((0..rows).map(line).collect::<Result<_, _>>()?))
}

/// Compares two scalars: numbers, then text, then booleans; text without regard to case. NaN is equal to everything,
/// as neither `<` nor `>` holds for it.
#[must_use]
pub fn compare(x: &Scalar, y: &Scalar) -> std::cmp::Ordering {
    // A blank takes the type of the other side
    let like = |v: &Scalar, other: &Scalar| match (v, other) {
        (Scalar::Blank, Scalar::Text(_)) => Scalar::Text("".into()),
        (Scalar::Blank, Scalar::Bool(_)) => Scalar::Bool(false),
        (Scalar::Blank, _) => Scalar::Num(0.0),
        (v, _) => v.clone(),
    };
    let (x, y) = (like(x, y), like(y, x));
    let rank = |v: &Scalar| match v {
        Scalar::Num(_) | Scalar::Blank => 0,
        Scalar::Text(_) => 1,
        Scalar::Bool(_) | Scalar::Err(_) => 2,
    };
    // An error has no number; it ranks with the booleans
    let number = |v: &Scalar| match v {
        Scalar::Num(n) => *n,
        Scalar::Bool(b) => f64::from(u8::from(*b)),
        _ => f64::NAN,
    };
    match (&x, &y) {
        (Scalar::Text(a), Scalar::Text(b)) => {
            // JavaScript orders text by UTF-16 unit
            a.to_lowercase().encode_utf16().cmp(b.to_lowercase().encode_utf16())
        }
        _ if rank(&x) != rank(&y) => rank(&x).cmp(&rank(&y)),
        _ => number(&x).partial_cmp(&number(&y)).unwrap_or(std::cmp::Ordering::Equal),
    }
}

/// A binary operator on two scalars.
fn binop(op: &str, x: &Scalar, y: &Scalar) -> Result<Scalar, Stop> {
    // Errors on either side win, the left one first
    for side in [x, y] {
        if let Scalar::Err(e) = side {
            return Err(e.clone().into());
        }
    }
    let number = |n: f64| Ok(Scalar::Num(n));
    // Arithmetic coerces to numbers, the left side first
    match op {
        "+" => number(to_num(x)? + to_num(y)?),
        "-" => number(to_num(x)? - to_num(y)?),
        "*" => number(to_num(x)? * to_num(y)?),
        "/" => match to_num(y)? {
            0.0 => Err(DIV0.into()),
            d => number(to_num(x)? / d),
        },
        "^" => {
            let power = js::pow(to_num(x)?, to_num(y)?);
            if power.is_finite() { number(power) } else { Err(NUM.into()) }
        }
        "&" => {
            let (a, b) = (to_text(x)?, to_text(y)?);
            // Checked before joining: repeated doubling grows fast
            if a.len().saturating_add(b.len()) > MAX_TEXT {
                return Err(VALUE.into());
            }
            Ok(Scalar::Text(format!("{a}{b}").into()))
        }
        // Comparisons use Excel's ordering
        "=" => Ok(Scalar::Bool(compare(x, y).is_eq())),
        "<>" => Ok(Scalar::Bool(compare(x, y).is_ne())),
        "<" => Ok(Scalar::Bool(compare(x, y).is_lt())),
        ">" => Ok(Scalar::Bool(compare(x, y).is_gt())),
        "<=" => Ok(Scalar::Bool(compare(x, y).is_le())),
        ">=" => Ok(Scalar::Bool(compare(x, y).is_ge())),
        _ => Err(VALUE.into()),
    }
}

/// Evaluates a node; an error is a value like any other.
pub fn evaluate(node: &Node, ctx: &Ctx<'_>) -> Result<Value, Stop> {
    ctx.tick()?;
    // Counts the open calls, for the names
    ctx.nest.set(ctx.nest.get().saturating_add(1));
    let result = attempt(node, ctx);
    ctx.nest.set(ctx.nest.get().saturating_sub(1));
    caught(result)
}

/// An early error as a value.
fn caught(result: Result<Value, Stop>) -> Result<Value, Stop> {
    // Only an error is a value
    match result {
        Err(Stop::Value(e)) => Ok(e.into()),
        other => other,
    }
}

/// The sheet a reference names, or the formula's own.
fn sheet_of(ctx: &Ctx<'_>, name: Option<&String>) -> Result<usize, Stop> {
    name.map_or(Some(ctx.sheet), |name| ctx.grid.sheet(name)).ok_or(Stop::Value(REF))
}

/// Dispatch by node kind.
fn attempt(node: &Node, ctx: &Ctx<'_>) -> Result<Value, Stop> {
    match node {
        Node::Num(v) => Ok((*v).into()),
        Node::Str(v) => Ok(Value::One(Scalar::Text(v.as_str().into()))),
        Node::Bool(v) => Ok((*v).into()),
        Node::Err(v) => Ok(FErr(v.clone().into()).into()),
        Node::Missing => Ok(Scalar::Blank.into()),
        // A reference shifted off the grid is an error
        Node::Ref { sheet, at } => {
            if at.r < 0 || at.c < 0 || at.r >= i64::from(MAX_ROWS) || at.c >= i64::from(MAX_COLS) {
                return Err(REF.into());
            }
            ctx.cell(sheet_of(ctx, sheet.as_ref())?, at.r, at.c).map(Value::One)
        }
        // Ranges stay references, so that functions can read or intersect them
        Node::Range { sheet, from, to, .. } => {
            if from.r < 0 || from.c < 0 {
                return Err(REF.into());
            }
            let sheet = sheet_of(ctx, sheet.as_ref())?;
            Ok(Value::Range(RangeVal { sheet, r0: from.r, c0: from.c, r1: to.r, c1: to.c }))
        }
        Node::Name(name) => defined(name, ctx),
        // Operators apply element by element over arrays and ranges
        Node::Unary(op, a) => {
            let sign = if *op == '-' { -1.0 } else { 1.0 };
            broadcast(ctx, evaluate(a, ctx)?, 0.0.into(), |x, _| to_num(x).map(|n| Scalar::Num(sign * n)))
        }
        Node::Percent(_) | Node::Binary(..) => operators(node, ctx),
        Node::Array(rows) => {
            let one = |e: &Node| scalar(ctx, evaluate(e, ctx)?);
            Ok(Value::Matrix(rows.iter().map(|r| r.iter().map(one).collect()).collect::<Result<_, _>>()?))
        }
        // An unknown function is #NAME?, as in Excel
        Node::Call(name, args) => functions::find(name).map_or(Err(NAME.into()), |f| f(args, ctx)),
    }
}

/// A chain of operators, from the inside out: it is as deep as it is long, so it is not walked by recursion.
fn operators(node: &Node, ctx: &Ctx<'_>) -> Result<Value, Stop> {
    // The leftmost operand comes first
    let (first, links) = chain(node);
    let mut value = evaluate(first, ctx)?;
    for link in links {
        // Each step may fail on its own; the error is then the left operand of the next
        value = caught(match link {
            Link::Percent => broadcast(ctx, value, 0.0.into(), |x, _| to_num(x).map(|n| Scalar::Num(n / 100.0))),
            Link::Binary(op, b) => {
                let right = evaluate(b, ctx)?;
                broadcast(ctx, value, right, |x, y| binop(op, x, y))
            }
        })?;
    }
    Ok(value)
}

/// The value of a defined name; `#NAME?` when there is none or its text is no formula.
fn defined(name: &str, ctx: &Ctx<'_>) -> Result<Value, Stop> {
    if ctx.nest.get() > MAX_NAME_NESTING {
        return Err(NAME.into());
    }
    // The name is evaluated afresh each time, in the context of the formula that uses it
    let text = ctx.grid.name(ctx.sheet, name).ok_or(Stop::Value(NAME))?;
    let node = parse_formula(&text).map_err(|_| Stop::Value(NAME))?;
    evaluate(&node, ctx)
}

/// Evaluates a formula to one scalar, as conditional formats need.
pub fn evaluate_at(node: &Node, ctx: &Ctx<'_>) -> Result<Scalar, Stop> {
    scalar(ctx, evaluate(node, ctx)?)
}

/// Whether the result of a conditional format's expression counts as true.
#[must_use]
pub fn truthy(v: &Scalar) -> bool {
    to_bool(v).unwrap_or(false)
}

/// `Sheet1!$A$1` as (sheet name, row, column); without a sheet the name is `None`.
#[must_use]
pub fn parse_ref_text(text: &str) -> Option<(Option<String>, i64, i64)> {
    // The sheet ends at the last "!"
    let (sheet, cell) = text.rsplit_once('!').map_or((None, text), |(s, c)| (Some(s), c));
    let quoted = |s: &str| s.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')).map(str::to_owned);
    let (row, col) = parse_a1(&cell.replace('$', ""))?;
    Some((sheet.map(|s| quoted(s).unwrap_or_else(|| s.to_owned())), row.into(), col.into()))
}
