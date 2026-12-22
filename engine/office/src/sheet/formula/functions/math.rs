//! Mathematics, conditional sums and counts.

use std::f64::consts::PI;

use vd_engine_base::js;

use super::Fun;
use super::args::{
    Args, Criterion, Res, Rounding, flat, floor, grid, mask, masked, match_mask, max, mean, min, num, num_or, numbers,
    one, round, sign, sum,
};
use crate::sheet::formula::eval::Ctx;
use crate::sheet::formula::value::{DIV0, NUM, Scalar, Value};

/// A number, or the error where `ok` does not hold.
fn when(ok: bool, value: f64) -> Res {
    Ok(if ok { value.into() } else { NUM.into() })
}

/// The cells of the third argument (else the first) where the first meets the second.
fn if_cells(a: Args<'_>, c: &Ctx<'_>) -> Res<Vec<f64>> {
    let test = Criterion::new(&one(a, 1, c)?)?;
    let g = grid(a, 0, c)?;
    let found = mask(&g, &test);
    // Without a range of its own, the tested cells are added up
    if a.get(2).is_some() { Ok(masked(&grid(a, 2, c)?, &found)) } else { Ok(masked(&g, &found)) }
}

/// The cells of the first argument where every pair after it matches.
fn ifs_cells(a: Args<'_>, c: &Ctx<'_>) -> Res<Vec<f64>> {
    let g = grid(a, 0, c)?;
    Ok(masked(&g, &match_mask(a, c, 1)?))
}

/// The sum of the products of equally placed cells; what is no number counts as 0.
fn sum_product(a: Args<'_>, c: &Ctx<'_>) -> Res {
    // Every array is read before anything is added
    let grids = (0..a.len()).map(|i| grid(a, i, c)).collect::<Res<Vec<_>>>()?;
    let mut total = 0.0;
    // The first array gives the shape
    for (r, row) in grids.first().into_iter().flatten().enumerate() {
        for col in 0..row.len() {
            c.tick()?;
            let mut product = 1.0;
            for g in &grids {
                // True counts as 1, any other value that is no number as 0
                product *= match g.get(r).and_then(|line| line.get(col)) {
                    Some(Scalar::Num(n)) => *n,
                    Some(Scalar::Bool(true)) => 1.0,
                    Some(Scalar::Err(e)) => return Err(e.clone().into()),
                    _ => 0.0,
                };
            }
            total += product;
        }
    }
    Ok(total.into())
}

/// Greatest common divisor of two whole numbers.
fn gcd(mut x: f64, mut y: f64) -> f64 {
    // NaN, from an infinite argument, ends the loop too
    while y != 0.0 && !y.is_nan() {
        (x, y) = (y, x % y);
    }
    x
}

/// Whole absolute values of the arguments.
fn wholes(a: Args<'_>, c: &Ctx<'_>) -> Res<Vec<f64>> {
    Ok(numbers(a, c)?.into_iter().map(|x| x.abs().floor()).collect())
}

fn least_common(xs: &[f64]) -> f64 {
    xs.iter().fold(1.0, |x, &y| if x == 0.0 || y == 0.0 { 0.0 } else { x * y / gcd(x, y) })
}

/// Rounds away from zero to a multiple of `step`.
fn multiple(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let (x, m) = (num(a, 0, c)?, num(a, 1, c)?);
    if m == 0.0 {
        return Ok(0.0.into());
    }
    // The signs have to agree
    when(sign(x) == sign(m) || x == 0.0, round(x / m, 0.0, Rounding::Near) * m)
}

/// The step of the `.MATH` forms: without a sign, and 1 instead of 0.
fn math_step(a: Args<'_>, c: &Ctx<'_>) -> Res<f64> {
    let step = num_or(a, 1, c, 1.0)?.abs();
    Ok(if step == 0.0 || step.is_nan() { 1.0 } else { step })
}

/// `x / d` after `f`, or a division by zero.
fn divided(x: f64, d: f64, f: impl Fn(f64, f64) -> f64) -> Res {
    Ok(if d == 0.0 { DIV0.into() } else { f(x, d).into() })
}

/// A function of one number.
fn of(a: Args<'_>, c: &Ctx<'_>, f: impl Fn(f64) -> f64) -> Res {
    Ok(f(num(a, 0, c)?).into())
}

/// A function of one number that only `ok` arguments have.
fn within(a: Args<'_>, c: &Ctx<'_>, ok: impl Fn(f64) -> bool, f: impl Fn(f64) -> f64) -> Res {
    let x = num(a, 0, c)?;
    when(ok(x), f(x))
}

fn rounded(a: Args<'_>, c: &Ctx<'_>, mode: Rounding) -> Res {
    Ok(round(num(a, 0, c)?, num(a, 1, c)?, mode).into())
}

/// A pseudo-random number in [0, 1). The engine has no source of chance: the value follows from the time and the cell,
/// so a second pass at the same time gives the same numbers.
fn random(c: &Ctx<'_>) -> f64 {
    // One round of SplitMix64 over time and place
    let place = c.row.unsigned_abs().wrapping_mul(16_384).wrapping_add(c.col.unsigned_abs());
    let seed = c.now_serial().to_bits().wrapping_add(place.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    // The upper 53 bits fill a double exactly
    ((z ^ (z >> 31)) >> 11) as f64 / 9_007_199_254_740_992.0
}

pub fn find(name: &str) -> Option<Fun> {
    sums(name).or_else(|| rounding(name)).or_else(|| analysis(name))
}

fn sums(name: &str) -> Option<Fun> {
    Some(match name {
        // Sums and products
        "SUM" => |a, c| Ok(sum(&numbers(a, c)?).into()),
        "PRODUCT" => |a, c| Ok(numbers(a, c)?.iter().fold(1.0, |x, y| x * y).into()),
        "SUMSQ" => |a, c| Ok(numbers(a, c)?.iter().fold(0.0, |s, x| s + x * x).into()),
        "SUMPRODUCT" => sum_product,
        // Sums and counts of the cells that meet a criterion
        "SUMIF" => |a, c| Ok(sum(&if_cells(a, c)?).into()),
        "SUMIFS" => |a, c| Ok(sum(&ifs_cells(a, c)?).into()),
        "AVERAGEIF" => |a, c| Ok(mean(&if_cells(a, c)?)?.into()),
        "AVERAGEIFS" => |a, c| Ok(mean(&ifs_cells(a, c)?)?.into()),
        "MAXIFS" => |a, c| Ok(max(&ifs_cells(a, c)?).into()),
        "MINIFS" => |a, c| Ok(min(&ifs_cells(a, c)?).into()),
        "COUNTIF" => |a, c| {
            // Every value counts here, not only numbers
            let test = Criterion::new(&one(a, 1, c)?)?;
            Ok((grid(a, 0, c)?.iter().flatten().filter(|v| test.test(v)).count() as f64).into())
        },
        "COUNTIFS" => |a, c| Ok((match_mask(a, c, 0)?.iter().flatten().filter(|ok| **ok).count() as f64).into()),
        _ => return None,
    })
}

fn rounding(name: &str) -> Option<Fun> {
    Some(match name {
        "ABS" => |a, c| of(a, c, f64::abs),
        "SIGN" => |a, c| of(a, c, sign),
        "INT" => |a, c| of(a, c, f64::floor),
        // To a number of places
        "TRUNC" | "ROUNDDOWN" => |a, c| rounded(a, c, Rounding::Down),
        "ROUND" => |a, c| rounded(a, c, Rounding::Near),
        "ROUNDUP" => |a, c| rounded(a, c, Rounding::Up),
        // To a multiple; the small term absorbs the error of the division
        "MROUND" => multiple,
        "CEILING" => |a, c| {
            let (x, s) = (num(a, 0, c)?, num_or(a, 1, c, 1.0)?);
            Ok(if s == 0.0 { 0.0 } else { (x / s - 1e-12).ceil() * s }.into())
        },
        "CEILING.MATH" => |a, c| {
            let (x, s) = (num(a, 0, c)?, math_step(a, c)?);
            Ok(((x / s - 1e-12).ceil() * s).into())
        },
        "FLOOR" => |a, c| divided(num(a, 0, c)?, num_or(a, 1, c, 1.0)?, |x, s| (x / s + 1e-12).floor() * s),
        "FLOOR.MATH" => |a, c| {
            let (x, s) = (num(a, 0, c)?, math_step(a, c)?);
            Ok(((x / s + 1e-12).floor() * s).into())
        },
        // The remainder has the sign of the divisor
        "MOD" => |a, c| divided(num(a, 0, c)?, num(a, 1, c)?, |x, d| x - d * (x / d).floor()),
        "QUOTIENT" => |a, c| {
            // A zero divisor counts before an error in the dividend
            let d = num(a, 1, c)?;
            if d == 0.0 { Ok(DIV0.into()) } else { Ok((num(a, 0, c)? / d).trunc().into()) }
        },
        // Away from zero to the next even or odd number
        "EVEN" => |a, c| of(a, c, |x| ((x.abs() / 2.0).ceil() * 2.0).copysign(x)),
        "ODD" => |a, c| {
            of(a, c, |x| {
                let up = x.abs().ceil();
                (if up % 2.0 == 0.0 { up + 1.0 } else { up }).copysign(if x < 0.0 { -1.0 } else { 1.0 })
            })
        },
        _ => return None,
    })
}

fn analysis(name: &str) -> Option<Fun> {
    Some(match name {
        // Powers and logarithms
        "POWER" => |a, c| {
            let power = js::pow(num(a, 0, c)?, num(a, 1, c)?);
            when(power.is_finite(), power)
        },
        "SQRT" => |a, c| within(a, c, |x| x >= 0.0, f64::sqrt),
        "EXP" => |a, c| of(a, c, js::exp),
        "LN" => |a, c| within(a, c, |x| x > 0.0, js::ln),
        "LOG" => |a, c| {
            let (x, b) = (num(a, 0, c)?, num_or(a, 1, c, 10.0)?);
            when(x > 0.0 && b > 0.0 && b != 1.0, js::ln(x) / js::ln(b))
        },
        "LOG10" => |a, c| within(a, c, |x| x > 0.0, js::log10),
        // Trigonometry, in radians
        "PI" => |_, _| Ok(PI.into()),
        "SIN" => |a, c| of(a, c, js::sin),
        "COS" => |a, c| of(a, c, js::cos),
        "TAN" => |a, c| of(a, c, js::tan),
        "ASIN" => |a, c| within(a, c, |x| x.abs() <= 1.0, js::asin),
        "ACOS" => |a, c| within(a, c, |x| x.abs() <= 1.0, js::acos),
        "ATAN" => |a, c| of(a, c, js::atan),
        // Excel gives x before y
        "ATAN2" => |a, c| {
            let (x, y) = (num(a, 0, c)?, num(a, 1, c)?);
            Ok(if x == 0.0 && y == 0.0 { DIV0.into() } else { js::atan2(y, x).into() })
        },
        "DEGREES" => |a, c| of(a, c, |x| x * 180.0 / PI),
        "RADIANS" => |a, c| of(a, c, |x| x * PI / 180.0),
        // 170! is the largest a double holds
        "FACT" => |a, c| {
            let n = floor(a, 0, c)?;
            let factors = if (0.0..=170.0).contains(&n) { n as u32 } else { 0 };
            when((0.0..=170.0).contains(&n), (2..=factors).fold(1.0, |r, i| r * f64::from(i)))
        },
        "GCD" => |a, c| Ok(wholes(a, c)?.into_iter().fold(0.0, gcd).into()),
        "LCM" => |a, c| Ok(least_common(&wholes(a, c)?).into()),
        // Chance
        "RAND" => |_, c| Ok(random(c).into()),
        "RANDBETWEEN" => |a, c| {
            let (lo, hi) = (num(a, 0, c)?.ceil(), num(a, 1, c)?.floor());
            when(lo <= hi, lo + (random(c) * (hi - lo + 1.0)).floor())
        },
        _ => return None,
    })
}

/// Counts of the statistics group that look at every value.
pub fn count(a: Args<'_>, c: &Ctx<'_>, test: impl Fn(&Scalar) -> bool) -> Res {
    Ok(Value::from(flat(a, c)?.iter().filter(|v| test(v)).count() as f64))
}
