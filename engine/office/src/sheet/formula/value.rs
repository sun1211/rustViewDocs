//! Formula values and coercions (`$SRC` `sheet/formula/value.ts`).

use std::borrow::Cow;
use std::rc::Rc;

use vd_engine_base::js;

/// An error value such as `#DIV/0!`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FErr(pub Cow<'static, str>);

impl FErr {
    const fn new(code: &'static str) -> Self {
        Self(Cow::Borrowed(code))
    }
}

pub const DIV0: FErr = FErr::new("#DIV/0!");
pub const NA: FErr = FErr::new("#N/A");
pub const NAME: FErr = FErr::new("#NAME?");
pub const NUM: FErr = FErr::new("#NUM!");
pub const REF: FErr = FErr::new("#REF!");
pub const VALUE: FErr = FErr::new("#VALUE!");

/// One value of a cell or an argument.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Scalar {
    Num(f64),
    Text(Rc<str>),
    Bool(bool),
    Err(FErr),
    #[default]
    Blank,
}

/// A block of cells of one sheet, both corners included. A corner may lie outside the grid: it reads as blank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RangeVal {
    pub sheet: usize,
    pub r0: i64,
    pub c0: i64,
    pub r1: i64,
    pub c1: i64,
}

/// The rows of an array value.
pub type Grid2 = Vec<Vec<Scalar>>;

/// Any value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    One(Scalar),
    Range(RangeVal),
    Matrix(Grid2),
}

impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Self::One(Scalar::Num(v))
    }
}

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Self::One(Scalar::Bool(v))
    }
}

impl From<FErr> for Value {
    fn from(v: FErr) -> Self {
        Self::One(Scalar::Err(v))
    }
}

impl From<Scalar> for Value {
    fn from(v: Scalar) -> Self {
        Self::One(v)
    }
}

/// Why an evaluation ended early.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The result is this error value.
    Value(FErr),
    /// A formula cell it reads has to be calculated first; the grid knows which.
    Pending,
    /// The caller asked to stop.
    Halt,
}

impl From<FErr> for Stop {
    fn from(e: FErr) -> Self {
        Self::Value(e)
    }
}

/// `5%`, `-.5e1%`: the number before the sign.
fn percent_text(text: &str) -> Option<f64> {
    let body = text.strip_suffix('%')?;
    // No white space and no other notation than a decimal number
    let plain = !body.is_empty() && body.bytes().all(|b| b.is_ascii_digit() || b".eE+-".contains(&b));
    plain.then(|| js::to_number(body)).filter(|n| !n.is_nan())
}

/// Text that reads as a finite number, as `$SRC` tests it.
#[must_use]
pub fn numeric_text(text: &str) -> Option<f64> {
    let filled = text.chars().any(|c| !vd_doc_rules::find::is_js_space(c));
    filled.then(|| js::to_number(text)).filter(|n| n.is_finite())
}

/// To a number: blank is 0, booleans 1 and 0, numeric and percent text converts, other text is `#VALUE!`.
pub fn to_num(v: &Scalar) -> Result<f64, Stop> {
    // Errors pass through
    match v {
        Scalar::Num(n) => Ok(*n),
        Scalar::Blank => Ok(0.0),
        Scalar::Bool(b) => Ok(f64::from(u8::from(*b))),
        Scalar::Err(e) => Err(e.clone().into()),
        // Text counts when it reads as a number, also with a percent sign
        Scalar::Text(t) => {
            let t = t.trim_matches(vd_doc_rules::find::is_js_space);
            percent_text(t).map(|n| n / 100.0).or_else(|| numeric_text(t)).ok_or(Stop::Value(VALUE))
        }
    }
}

/// To text: numbers with up to 15 significant digits, booleans in capitals.
pub fn to_text(v: &Scalar) -> Result<Rc<str>, Stop> {
    Ok(match v {
        Scalar::Text(t) => t.clone(),
        Scalar::Blank => "".into(),
        Scalar::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        // Whole numbers keep every digit
        Scalar::Num(n) if n.fract() == 0.0 || !n.is_finite() => js::number_to_string(*n).into(),
        // 15 significant digits, as in Excel
        Scalar::Num(n) => js::number_to_string(js::to_number(&js::to_precision(*n, 15))).into(),
        Scalar::Err(e) => return Err(e.clone().into()),
    })
}

/// To a boolean: only the words TRUE and FALSE convert from text.
pub fn to_bool(v: &Scalar) -> Result<bool, Stop> {
    match v {
        Scalar::Bool(b) => Ok(*b),
        Scalar::Blank => Ok(false),
        // NaN is not zero, so it counts as true
        Scalar::Num(n) => Ok(*n != 0.0),
        Scalar::Err(e) => Err(e.clone().into()),
        // Only the two words, in any case
        Scalar::Text(t) => match t.to_uppercase().as_str() {
            "TRUE" => Ok(true),
            "FALSE" => Ok(false),
            _ => Err(VALUE.into()),
        },
    }
}
