//! Date and time, and the financial functions.

use vd_engine_base::js;

use super::Fun;
use super::args::{Args, Res, floor, num, num_or, numbers, txt, whole};
use crate::sheet::formula::dates::{MAX_DAYS, parse_date, serial_to_ymd, weekday, ymd_to_serial};
use crate::sheet::formula::eval::Ctx;
use crate::sheet::formula::value::{NUM, Stop, VALUE};

/// The date of a serial; `#NUM!` past what a date holds.
fn date_of(serial: f64, c: &Ctx<'_>) -> Res<(i64, i64, i64)> {
    serial_to_ymd(serial, c.grid.date1904()).ok_or(Stop::Value(NUM))
}

fn date(a: Args<'_>, c: &Ctx<'_>) -> Res<(i64, i64, i64)> {
    date_of(num(a, 0, c)?, c)
}

/// The serial of a date whose month and day may run past their range.
fn serial(year: i64, month: i64, day: i64, c: &Ctx<'_>) -> f64 {
    // A JavaScript date reads the years 0 to 99 as 1900 to 1999
    let year = if (-1900..=-1801).contains(&year) { year.saturating_add(1900) } else { year };
    let days = ymd_to_serial(year, month, day, c.grid.date1904());
    if days.abs() > MAX_DAYS as f64 { f64::NAN } else { days }
}

/// Moves a date by months; a day the month does not have becomes its last one.
fn month_shift(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let (y, m, d) = date(a, c)?;
    let month = m.saturating_add(whole(num(a, 1, c)?));
    // The day stays within the shorter month
    let (_, _, last) = date_of(serial(y, month.saturating_add(1), 0, c), c)?;
    Ok(serial(y, month, d.min(last), c).into())
}

fn month_end(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let (y, m, _) = date(a, c)?;
    Ok(serial(y, m.saturating_add(whole(num(a, 1, c)?)).saturating_add(1), 0, c).into())
}

/// Whole days, months or years between two dates.
fn difference(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let (start, end, unit) = (floor(a, 0, c)?, floor(a, 1, c)?, txt(a, 2, c)?.to_uppercase());
    if end < start {
        return Ok(NUM.into());
    }
    // Both ends as calendar dates
    let ((y0, m0, d0), (y1, m1, d1)) = (date_of(start, c)?, date_of(end, c)?);
    // A month is only complete when its day is reached
    let years = y1.saturating_sub(y0).saturating_mul(12);
    let months = years.saturating_add(m1).saturating_sub(m0).saturating_sub(i64::from(d1 < d0));
    let days = |n: i64| Ok((n as f64).into());
    match unit.as_str() {
        "D" => Ok((end - start).into()),
        "M" => days(months),
        "Y" => days(months.div_euclid(12)),
        "YM" => days(months % 12),
        // Days past the last complete month, or past the last complete year
        "MD" if d1 >= d0 => days(d1.saturating_sub(d0)),
        "MD" => Ok((end - serial(y1, m1.saturating_sub(1), d0, c)).into()),
        "YD" => Ok((end - serial(y1.saturating_sub(i64::from((m1, d1) < (m0, d0))), m0, d0, c)).into()),
        _ => Ok(NUM.into()),
    }
}

/// The week of the year, counted from the Sunday before 1 January.
fn week(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let day = floor(a, 0, c)?;
    let (y, _, _) = date_of(day, c)?;
    let first = serial(y, 1, 1, c);
    // Weeks start on Sunday, and the first one may be short
    Ok((((day - first + weekday(date_of(first, c)?) as f64) / 7.0).floor() + 1.0).into())
}

fn day_of_week(a: Args<'_>, c: &Ctx<'_>) -> Res {
    // Counted from Sunday, and from Monday
    let sunday = weekday(date(a, c)?) as f64;
    let monday = (sunday + 6.0) % 7.0;
    // 1: Sunday is 1; 2: Monday is 1; 3: Monday is 0
    Ok(match num_or(a, 1, c, 1.0)? {
        2.0 => monday + 1.0,
        3.0 => monday,
        _ => sunday + 1.0,
    }
    .into())
}

/// The time of day of the first argument, as a fraction.
fn day_part(a: Args<'_>, c: &Ctx<'_>) -> Res<f64> {
    Ok(num(a, 0, c)? % 1.0)
}

/// Rate, periods and two amounts; the last says whether payments fall at the start of a period.
type Terms = (f64, f64, f64, f64, f64);

fn terms(a: Args<'_>, c: &Ctx<'_>) -> Res<Terms> {
    Ok((num(a, 0, c)?, num(a, 1, c)?, num(a, 2, c)?, num(a, 3, c)?, num(a, 4, c)?))
}

fn payment((r, n, pv, fv, t): Terms) -> f64 {
    let growth = js::pow(1.0 + r, n);
    if r == 0.0 { -(pv + fv) / n } else { -r * (pv * growth + fv) / ((1.0 + r * t) * (growth - 1.0)) }
}

fn future_value((r, n, pmt, pv, t): Terms) -> f64 {
    let growth = js::pow(1.0 + r, n);
    if r == 0.0 { -(pv + pmt * n) } else { -(pv * growth + pmt * (1.0 + r * t) * (growth - 1.0) / r) }
}

fn present_value((r, n, pmt, fv, t): Terms) -> f64 {
    let growth = js::pow(1.0 + r, n);
    if r == 0.0 { -(fv + pmt * n) } else { -(fv + pmt * (1.0 + r * t) * (growth - 1.0) / r) / growth }
}

/// Each later amount is worth less by the rate.
fn net_present_value(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let r = num(a, 0, c)?;
    let amounts = numbers(a.get(1..).unwrap_or_default(), c)?;
    // The first amount is already one period away
    let worth = |(i, x): (usize, f64)| x / js::pow(1.0 + r, i as f64 + 1.0);
    Ok(amounts.into_iter().enumerate().map(worth).fold(0.0, |sum, x| sum + x).into())
}

fn periods(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let (r, pmt, pv, fv, _) = terms(a, c)?;
    // Without interest the amounts are simply divided
    if r == 0.0 {
        return Ok(if pmt == 0.0 { NUM.into() } else { (-(pv + fv) / pmt).into() });
    }
    let n = js::ln((pmt - fv * r) / (pmt + pv * r)) / js::ln(1.0 + r);
    Ok(if n.is_finite() { n.into() } else { NUM.into() })
}

pub fn find(name: &str) -> Option<Fun> {
    dates(name).or_else(|| finance(name))
}

fn dates(name: &str) -> Option<Fun> {
    Some(match name {
        // Making dates
        "DATE" => |a, c| Ok(serial(whole(floor(a, 0, c)?), whole(floor(a, 1, c)?), whole(floor(a, 2, c)?), c).into()),
        "TIME" => |a, c| {
            let seconds = num(a, 0, c)? * 3600.0 + num(a, 1, c)? * 60.0 + num(a, 2, c)?;
            Ok((seconds / 86_400.0 % 1.0).into())
        },
        // These two read the day given to the engine
        "TODAY" => |_, c| Ok(c.now_serial().floor().into()),
        "NOW" => |_, c| Ok(c.now_serial().into()),
        "DATEVALUE" => |a, c| {
            let date = parse_date(&txt(a, 0, c)?);
            Ok(date.map_or_else(|| VALUE.into(), |(y, m, d)| serial(y, m, d, c).into()))
        },
        // Their parts; the small term absorbs the error of the fraction
        "YEAR" => |a, c| Ok((date(a, c)?.0 as f64).into()),
        "MONTH" => |a, c| Ok((date(a, c)?.1 as f64).into()),
        "DAY" => |a, c| Ok((date(a, c)?.2 as f64).into()),
        "HOUR" => |a, c| Ok((day_part(a, c)? * 24.0 + 1e-9).floor().into()),
        "MINUTE" => |a, c| Ok(((day_part(a, c)? * 1440.0 + 1e-9) % 60.0).floor().into()),
        "SECOND" => |a, c| Ok((js::round(day_part(a, c)? * 86_400.0 % 60.0) % 60.0).into()),
        "WEEKDAY" => day_of_week,
        "WEEKNUM" => week,
        // Counting between and from dates
        "EDATE" => month_shift,
        "EOMONTH" => month_end,
        "DAYS" => |a, c| Ok((floor(a, 0, c)? - floor(a, 1, c)?).into()),
        "DATEDIF" => difference,
        _ => return None,
    })
}

fn finance(name: &str) -> Option<Fun> {
    Some(match name {
        "PMT" => |a, c| {
            let terms = terms(a, c)?;
            // No periods, no payment
            Ok(if terms.1 == 0.0 { NUM.into() } else { payment(terms).into() })
        },
        // The other values of an annuity
        "FV" => |a, c| Ok(future_value(terms(a, c)?).into()),
        "PV" => |a, c| Ok(present_value(terms(a, c)?).into()),
        "NPV" => net_present_value,
        "NPER" => periods,
        _ => return None,
    })
}
