//! Lookup and reference.

use vd_engine_base::js;

use super::Fun;
use super::args::{Args, Match, Res, arg, check, flag, floor, given, grid, lookup, num_or, one, txt, whole};
use crate::sheet::formula::eval::{Ctx, cells, clamp_range, evaluate, parse_ref_text, text};
use crate::sheet::formula::value::{Grid2, NA, REF, RangeVal, Scalar, VALUE, Value};

/// The cell of a grid, blank outside it.
fn at(g: &Grid2, row: usize, col: usize) -> Scalar {
    g.get(row).and_then(|r| r.get(col)).cloned().unwrap_or_default()
}

/// The first value of each row.
fn first_column(g: &Grid2) -> Vec<Scalar> {
    g.iter().map(|r| r.first().cloned().unwrap_or_default()).collect()
}

/// The row of a grid with only one, else its first column.
fn vector(g: &Grid2) -> Vec<Scalar> {
    if g.len() == 1 { g.first().cloned().unwrap_or_default() } else { first_column(g) }
}

/// `VLOOKUP` finds a row by its first column; `HLOOKUP` (`across`) a column by its first row.
fn table(a: Args<'_>, c: &Ctx<'_>, across: bool) -> Res {
    let (key, table) = (check(one(a, 0, c)?)?, grid(a, 1, c)?);
    let (index, approximate) = (floor(a, 2, c)?, flag(a, 3, c, true)?);
    let first_row = table.first().cloned().unwrap_or_default();
    // The index counts from 1 and has to lie in the table
    let size = if across { table.len() } else { first_row.len() };
    if !(1.0..=size as f64).contains(&index) {
        return Ok(REF.into());
    }
    let index = (index as usize).saturating_sub(1);
    // The key is looked for in the first row or column
    let keys = if across { first_row } else { first_column(&table) };
    let found = lookup(&keys, &key, if approximate { Match::Below } else { Match::Exact })?;
    Ok(found.map_or(Scalar::Err(NA), |i| if across { at(&table, index, i) } else { at(&table, i, index) }).into())
}

fn position(a: Args<'_>, c: &Ctx<'_>) -> Res {
    // An error as the key is the result
    let (key, g) = (check(one(a, 0, c)?)?, grid(a, 1, c)?);
    // -1 looks for the smallest value above, 0 for the same one, anything else for the largest below
    let mode = match num_or(a, 2, c, 1.0)? {
        -1.0 => Match::Above,
        0.0 => Match::Exact,
        _ => Match::Below,
    };
    Ok(lookup(&vector(&g), &key, mode)?.map_or_else(|| NA.into(), |i| (i as f64 + 1.0).into()))
}

fn xlookup(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let key = check(one(a, 0, c)?)?;
    let keys: Vec<Scalar> = grid(a, 1, c)?.into_iter().flatten().collect();
    let results = grid(a, 2, c)?;
    let mode = match num_or(a, 4, c, 0.0)? {
        0.0 => Match::Exact,
        -1.0 => Match::Above,
        _ => Match::Below,
    };
    let Some(i) = lookup(&keys, &key, mode)? else {
        // The fourth argument is what to show when nothing is found
        return if given(a, 3).is_some() { one(a, 3, c).map(Value::One) } else { Ok(NA.into()) };
    };
    // The results are a column (one row per key) or a row
    Ok(if results.len() == keys.len() { at(&results, i, 0) } else { at(&results, 0, i) }.into())
}

/// The old form: approximate, with the results in a second vector or in the first one.
fn plain_lookup(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let (key, keys) = (check(one(a, 0, c)?)?, vector(&grid(a, 1, c)?));
    let Some(i) = lookup(&keys, &key, Match::Below)? else { return Ok(NA.into()) };
    // The results may be another list; without one they are the keys
    let results = if a.get(2).is_some() { grid(a, 2, c)?.into_iter().flatten().collect() } else { keys };
    Ok(results.get(i).cloned().unwrap_or_default().into())
}

/// A cell, row or column: of a reference as a reference, of an array as a value.
fn index(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let v = evaluate(arg(a, 0)?, c)?;
    let (row, col) = (floor(a, 1, c)?, floor(a, 2, c)?);
    // An array has no address, so its value is returned
    let Value::Range(range) = v else {
        let g = cells(c, v)?;
        // One index into a single row counts its columns
        let (row, col) = match (g.len() == 1 && col == 0.0, col == 0.0) {
            (true, _) => (1.0, row),
            (false, true) => (row, 1.0),
            (false, false) => (row, col),
        };
        let place = |n: f64| (n >= 1.0).then(|| (n as usize).saturating_sub(1));
        let found = place(row).zip(place(col)).map_or(Scalar::Blank, |(r, k)| at(&g, r, k));
        return Ok(if found == Scalar::Blank { REF.into() } else { found.into() });
    };
    // 0 selects the whole row or column
    let row = (row != 0.0).then(|| range.r0.saturating_add(whole(row)).saturating_sub(1));
    let col = match col != 0.0 {
        true => Some(range.c0.saturating_add(whole(col)).saturating_sub(1)),
        false => (range.c0 == range.c1).then_some(range.c0),
    };
    if row.is_some_and(|r| r > range.r1) || col.is_some_and(|k| k > range.c1) {
        return Ok(REF.into());
    }
    // A range stays a reference, for functions that take one
    match (row, col) {
        (Some(r), Some(k)) => c.cell(range.sheet, r, k).map(Value::One),
        (Some(r), None) => Ok(Value::Range(RangeVal { r0: r, r1: r, ..range })),
        (None, Some(k)) => Ok(Value::Range(RangeVal { c0: k, c1: k, ..clamp_range(c, range) })),
        (None, None) => Ok(Value::Range(range)),
    }
}

/// The first row (or column) of a reference, or the formula's own.
fn corner(a: Args<'_>, c: &Ctx<'_>, own: i64, of: impl Fn(RangeVal) -> i64) -> Res {
    // Without an argument it is about the formula's own cell
    let Some(node) = a.first() else { return Ok((own.saturating_add(1) as f64).into()) };
    match evaluate(node, c)? {
        Value::Range(r) => Ok((of(r).saturating_add(1) as f64).into()),
        _ => Ok(VALUE.into()),
    }
}

/// How many rows (or columns) a reference or array has.
fn extent(a: Args<'_>, c: &Ctx<'_>, of: impl Fn(RangeVal) -> i64, size: impl Fn(&Grid2) -> usize) -> Res {
    // A range knows its size without being read
    match evaluate(arg(a, 0)?, c)? {
        Value::Range(r) => Ok((of(r).saturating_add(1) as f64).into()),
        v => Ok((size(&cells(c, v)?) as f64).into()),
    }
}

/// A reference moved by rows and columns, and with another size where one is given.
fn offset(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let Value::Range(v) = evaluate(arg(a, 0)?, c)? else { return Ok(VALUE.into()) };
    let (down, right) = (whole(floor(a, 1, c)?), whole(floor(a, 2, c)?));
    let size = |i: usize, own: i64| if given(a, i).is_some() { floor(a, i, c).map(whole) } else { Ok(own) };
    let height = size(3, v.r1.saturating_sub(v.r0).saturating_add(1))?;
    let width = size(4, v.c1.saturating_sub(v.c0).saturating_add(1))?;
    // Off the grid to the top or left is an error
    let (r0, c0) = (v.r0.saturating_add(down), v.c0.saturating_add(right));
    if r0 < 0 || c0 < 0 || height < 1 || width < 1 {
        return Ok(REF.into());
    }
    // It may end past the used area: reading clamps it
    let end = |from: i64, count: i64| from.saturating_add(count).saturating_sub(1);
    Ok(Value::Range(RangeVal { sheet: v.sheet, r0, c0, r1: end(r0, height), c1: end(c0, width) }))
}

/// The cell a text names.
fn indirect(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let Some((sheet, row, col)) = parse_ref_text(&txt(a, 0, c)?) else { return Ok(REF.into()) };
    // An unknown sheet reads as blank
    match sheet.map_or(Some(c.sheet), |name| c.grid.sheet(&name)) {
        Some(sheet) => c.cell(sheet, row, col).map(Value::One),
        None => Ok(Scalar::Blank.into()),
    }
}

/// The text of a cell address.
fn address(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let (row, col, form) = (floor(a, 0, c)?, floor(a, 1, c)?, num_or(a, 2, c, 1.0)?);
    if row < 1.0 || col < 1.0 {
        return Ok(VALUE.into());
    }
    // Column letters count in base 26 without a zero, last letter first
    let (mut letters, mut n) = (Vec::new(), whole(col).unsigned_abs());
    while n > 0 {
        let digit = n.saturating_sub(1);
        letters.push(char::from(b'A'.saturating_add((digit % 26) as u8)));
        n = digit / 26;
    }
    let letters: String = letters.iter().rev().collect();
    // Form 1 fixes both, 2 the row, 3 the column
    let fixed = |on: bool| if on { "$" } else { "" };
    let (col_mark, row_mark) = (fixed(form == 1.0 || form == 3.0), fixed(form == 1.0 || form == 2.0));
    text(format!("{col_mark}{letters}{row_mark}{}", js::number_to_string(row)))
}

fn transpose(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let g = grid(a, 0, c)?;
    let width = g.first().map_or(0, Vec::len);
    Ok(Value::Matrix((0..width).map(|col| (0..g.len()).map(|row| at(&g, row, col)).collect()).collect()))
}

pub fn find(name: &str) -> Option<Fun> {
    Some(match name {
        // Finding a value
        "VLOOKUP" => |a, c| table(a, c, false),
        "HLOOKUP" => |a, c| table(a, c, true),
        "MATCH" => position,
        "XLOOKUP" => xlookup,
        "LOOKUP" => plain_lookup,
        "INDEX" => index,
        // Places and sizes of references
        "ROW" => |a, c| corner(a, c, c.row, |r| r.r0),
        "COLUMN" => |a, c| corner(a, c, c.col, |r| r.c0),
        "ROWS" => |a, c| extent(a, c, |r| r.r1.saturating_sub(r.r0), Vec::len),
        "COLUMNS" => |a, c| extent(a, c, |r| r.c1.saturating_sub(r.c0), |g| g.first().map_or(1, Vec::len)),
        // Making references
        "OFFSET" => offset,
        "INDIRECT" => indirect,
        "ADDRESS" => address,
        "TRANSPOSE" => transpose,
        _ => return None,
    })
}
