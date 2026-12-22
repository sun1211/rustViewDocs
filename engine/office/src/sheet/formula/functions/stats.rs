//! Statistics.

use super::Fun;
use super::args::{
    Args, Res, arg, floor, grid, max, mean, min, num, num_or, numbers, numbers_all, numbers_first, sorted, variance,
};
use super::math::count;
use crate::sheet::formula::ast::Node;
use crate::sheet::formula::eval::Ctx;
use crate::sheet::formula::value::{NA, NUM, Scalar};

fn is_empty(v: &Scalar) -> bool {
    *v == Scalar::Blank || matches!(v, Scalar::Text(t) if t.is_empty())
}

/// The value in the middle of the sorted numbers, or the mean of the two there.
fn median(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let xs = sorted(numbers(a, c)?);
    let half = xs.len() / 2;
    // No number at all gives #NUM!
    let at = |i: usize| xs.get(i).copied();
    // An even count has two middle values
    let middle = if xs.len() % 2 == 1 {
        at(half)
    } else {
        half.checked_sub(1).and_then(at).zip(at(half)).map(|(x, y)| (x + y) / 2.0)
    };
    Ok(middle.map_or_else(|| NUM.into(), Into::into))
}

/// The most frequent number, the first met of several; there is none when nothing repeats.
fn mode(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let mut counts: Vec<(f64, usize)> = Vec::new();
    let mut places = std::collections::HashMap::new();
    for x in numbers(a, c)? {
        // 0 and -0 are one number
        // Counted in the order the numbers are first seen
        let place = *places.entry((x + 0.0).to_bits()).or_insert(counts.len());
        match counts.get_mut(place) {
            Some((_, n)) => *n = n.saturating_add(1),
            None => counts.push((x, 1)),
        }
    }
    // The most frequent one; on a tie the one seen first, and only what occurs twice
    let mut best: (Option<f64>, usize) = (None, 1);
    for (x, n) in counts {
        if n > best.1 {
            best = (Some(x), n);
        }
    }
    Ok(best.0.map_or_else(|| NA.into(), Into::into))
}

/// The `k`-th number of a list in order.
fn kth(mut xs: Vec<f64>, k: f64, largest: bool) -> Res {
    xs.sort_by(f64::total_cmp);
    // Counted from the smallest or from the largest
    if largest {
        xs.reverse();
    }
    let found = (k >= 1.0).then(|| xs.get((k as usize).saturating_sub(1))).flatten();
    Ok(found.map_or_else(|| NUM.into(), |x| (*x).into()))
}

/// The place of a number among others, 1 for the largest (or the smallest).
fn rank(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let x = num(a, 0, c)?;
    let xs = numbers(std::slice::from_ref(arg(a, 1)?), c)?;
    // The largest is first unless an order is given
    let ascending = num_or(a, 2, c, 0.0)? != 0.0;
    if !xs.contains(&x) {
        return Ok(NA.into());
    }
    // Equal numbers share a rank
    let before = xs.iter().filter(|y| if ascending { **y < x } else { **y > x }).count();
    Ok((1.0 + before as f64).into())
}

/// The value a share `k` of the way through the sorted numbers, between two of them where needed.
fn percentile(first: &Node, k: f64, c: &Ctx<'_>) -> Res {
    let xs = sorted(numbers(std::slice::from_ref(first), c)?);
    // The share has to lie between 0 and 1
    if xs.is_empty() || !(0.0..=1.0).contains(&k) {
        return Ok(NUM.into());
    }
    // Between two neighbours of the sorted numbers
    let place = k * xs.len().saturating_sub(1) as f64;
    let low = place.floor();
    let at = |i: usize| xs.get(i.min(xs.len().saturating_sub(1))).copied().unwrap_or(0.0);
    let (a, b) = (at(low as usize), at((low as usize).saturating_add(1)));
    Ok((a + (b - a) * (place - low)).into())
}

fn quartile(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let q = floor(a, 1, c)?;
    if !(0.0..=4.0).contains(&q) { Ok(NUM.into()) } else { percentile(arg(a, 0)?, q / 4.0, c) }
}

fn spread(a: Args<'_>, c: &Ctx<'_>, sample: bool, root: bool) -> Res {
    let v = variance(&numbers(a, c)?, sample)?;
    Ok(if root { v.sqrt() } else { v }.into())
}

pub fn find(name: &str) -> Option<Fun> {
    Some(match name {
        // Averages and extremes; the A forms count text and booleans too
        "AVERAGE" => |a, c| Ok(mean(&numbers(a, c)?)?.into()),
        "AVERAGEA" => |a, c| Ok(mean(&numbers_all(a, c)?)?.into()),
        "MIN" => |a, c| Ok(min(&numbers(a, c)?).into()),
        "MAX" => |a, c| Ok(max(&numbers(a, c)?).into()),
        "MINA" => |a, c| Ok(min(&numbers_all(a, c)?).into()),
        "MAXA" => |a, c| Ok(max(&numbers_all(a, c)?).into()),
        // Counts
        "COUNT" => |a, c| count(a, c, |v| matches!(v, Scalar::Num(_))),
        "COUNTA" => |a, c| count(a, c, |v| !is_empty(v)),
        "COUNTBLANK" => |a, c| Ok((grid(a, 0, c)?.iter().flatten().filter(|v| is_empty(v)).count() as f64).into()),
        // Order
        "MEDIAN" => median,
        "MODE" | "MODE.SNGL" => mode,
        "LARGE" => |a, c| kth(numbers_first(a, c)?, floor(a, 1, c)?, true),
        "SMALL" => |a, c| kth(numbers_first(a, c)?, floor(a, 1, c)?, false),
        "RANK" | "RANK.EQ" => rank,
        "PERCENTILE" | "PERCENTILE.INC" => |a, c| percentile(arg(a, 0)?, num(a, 1, c)?, c),
        "QUARTILE" => quartile,
        // Spread, of a sample or of everything
        "STDEV" | "STDEV.S" => |a, c| spread(a, c, true, true),
        "STDEVP" | "STDEV.P" => |a, c| spread(a, c, false, true),
        "VAR" | "VAR.S" => |a, c| spread(a, c, true, false),
        "VARP" | "VAR.P" => |a, c| spread(a, c, false, false),
        _ => return None,
    })
}
