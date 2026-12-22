//! Logic and information.

use super::Fun;
use super::args::{Args, Res, arg, check, flag, flat, floor, num, one};
use crate::sheet::formula::eval::{Ctx, compare, evaluate, guard, scalar};
use crate::sheet::formula::value::{NA, Scalar, VALUE, Value, to_bool};

/// Argument `i` evaluated, `default` where the formula has none.
fn branch(a: Args<'_>, i: usize, c: &Ctx<'_>, default: bool) -> Res {
    a.get(i).map_or(Ok(default.into()), |n| evaluate(n, c))
}

/// The first value whose condition holds.
fn ifs(a: Args<'_>, c: &Ctx<'_>) -> Res {
    // Conditions and results come in pairs
    for i in (0..a.len().saturating_sub(1)).step_by(2) {
        if flag(a, i, c, false)? {
            return evaluate(arg(a, i.saturating_add(1))?, c);
        }
    }
    Ok(NA.into())
}

/// The first argument, or the second where the first is an error that `caught` names.
fn if_error(a: Args<'_>, c: &Ctx<'_>, caught: impl Fn(&Scalar) -> bool) -> Res {
    let v = evaluate(arg(a, 0)?, c)?;
    let error = guard(scalar(c, v.clone()))?;
    if caught(&error) { one(a, 1, c).map(Value::One) } else { Ok(v) }
}

/// The booleans among the arguments; text and blanks do not take part, an error passes through.
fn conditions(a: Args<'_>, c: &Ctx<'_>) -> Res<Vec<Scalar>> {
    let mut values = flat(a, c)?;
    values.retain(|v| !matches!(v, Scalar::Blank | Scalar::Text(_)));
    Ok(values)
}

/// Whether a condition equal to `wanted` comes before any error.
fn any(a: Args<'_>, c: &Ctx<'_>, wanted: bool) -> Res<bool> {
    // An error met before the answer is the result
    for v in conditions(a, c)? {
        if to_bool(&check(v)?)? == wanted {
            return Ok(true);
        }
    }
    Ok(false)
}

fn xor(a: Args<'_>, c: &Ctx<'_>) -> Res {
    // True for an odd number of true conditions
    let mut odd = false;
    for v in conditions(a, c)? {
        odd ^= to_bool(&check(v)?)?;
    }
    Ok(odd.into())
}

/// The value after the first one equal to the first argument, else a last argument of its own.
fn switch(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let v = one(a, 0, c)?;
    // Values and results come in pairs after the first argument
    for i in (1..a.len().saturating_sub(1)).step_by(2) {
        if compare(&v, &one(a, i, c)?).is_eq() {
            return evaluate(arg(a, i.saturating_add(1))?, c);
        }
    }
    // An even count leaves a default at the end
    match a.last() {
        Some(last) if a.len().is_multiple_of(2) => evaluate(last, c),
        _ => Ok(NA.into()),
    }
}

fn choose(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let i = floor(a, 0, c)?;
    if i >= 1.0 && i < a.len() as f64 { evaluate(arg(a, i as usize)?, c) } else { Ok(VALUE.into()) }
}

/// A question about the first argument, which may be an error.
fn is(a: Args<'_>, c: &Ctx<'_>, test: impl Fn(&Scalar) -> bool) -> Res {
    Ok(test(&guard(one(a, 0, c))?).into())
}

fn is_error(v: &Scalar) -> bool {
    matches!(v, Scalar::Err(_))
}

fn is_na(v: &Scalar) -> bool {
    *v == Scalar::Err(NA)
}

/// Whether the whole part of the first argument is odd.
fn odd(a: Args<'_>, c: &Ctx<'_>) -> Res<f64> {
    Ok(num(a, 0, c)?.abs().floor() % 2.0)
}

pub fn find(name: &str) -> Option<Fun> {
    Some(match name {
        // Choices evaluate only the branch they take
        "IF" => |a, c| if flag(a, 0, c, false)? { branch(a, 1, c, true) } else { branch(a, 2, c, false) },
        "IFS" => ifs,
        "IFERROR" => |a, c| if_error(a, c, is_error),
        "IFNA" => |a, c| if_error(a, c, is_na),
        "SWITCH" => switch,
        "CHOOSE" => choose,
        // Conditions
        "AND" => |a, c| Ok((!any(a, c, false)?).into()),
        "OR" => |a, c| Ok(any(a, c, true)?.into()),
        "XOR" => xor,
        "NOT" => |a, c| Ok((!flag(a, 0, c, false)?).into()),
        // Both can be written as functions too
        "TRUE" => |_, _| Ok(true.into()),
        "FALSE" => |_, _| Ok(false.into()),
        // Questions about a value
        "ISBLANK" => |a, c| Ok((one(a, 0, c)? == Scalar::Blank).into()),
        "ISNUMBER" => |a, c| is(a, c, |v| matches!(v, Scalar::Num(_))),
        "ISTEXT" => |a, c| is(a, c, |v| matches!(v, Scalar::Text(_))),
        "ISNONTEXT" => |a, c| is(a, c, |v| !matches!(v, Scalar::Text(_))),
        "ISLOGICAL" => |a, c| is(a, c, |v| matches!(v, Scalar::Bool(_))),
        "ISERROR" => |a, c| is(a, c, is_error),
        "ISERR" => |a, c| is(a, c, |v| is_error(v) && !is_na(v)),
        "ISNA" => |a, c| is(a, c, is_na),
        "ISEVEN" => |a, c| Ok((odd(a, c)? == 0.0).into()),
        "ISODD" => |a, c| Ok((odd(a, c)? == 1.0).into()),
        "NA" => |_, _| Ok(NA.into()),
        _ => return None,
    })
}
