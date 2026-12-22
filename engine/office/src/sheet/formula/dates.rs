//! Excel serial dates (`$SRC` `sheet/formula/dates.ts`).

/// Days from 1970-01-01 to a date of the proleptic Gregorian calendar; month and day may run past their range.
#[must_use]
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    // Months out of range carry into the year
    let months = month.saturating_sub(1);
    let year = year.saturating_add(months.div_euclid(12));
    let month = months.rem_euclid(12).saturating_add(1);
    // Howard Hinnant's algorithm, with the year starting in March
    let y = if month <= 2 { year.saturating_sub(1) } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = month.saturating_add(9).rem_euclid(12);
    let doy = mp.saturating_mul(153).saturating_add(2).div_euclid(5);
    let doe = yoe.saturating_mul(365).saturating_add(yoe / 4).saturating_sub(yoe / 100).saturating_add(doy);
    // The day of the month may also run past the month
    era.saturating_mul(146_097).saturating_add(doe).saturating_sub(719_468).saturating_add(day.saturating_sub(1))
}

/// The serial of a date; years below 1900 are offsets from 1900, as in Excel's DATE.
#[must_use]
pub fn ymd_to_serial(year: i64, month: i64, day: i64, date1904: bool) -> f64 {
    let year = if year < 1900 { year.saturating_add(1900) } else { year };
    let days = days_from_civil(year, month, day);
    // The 1904 system counts from its own first day
    if date1904 {
        return days.saturating_sub(days_from_civil(1904, 1, 1)) as f64;
    }
    let serial = days.saturating_sub(days_from_civil(1899, 12, 30));
    // Dates before March 1900 are one less because of the fictitious leap day
    (if serial <= 60 { serial.saturating_sub(1) } else { serial }) as f64
}

/// Milliseconds since 1970 of an ISO date or date-time. A time without a zone is read as UTC.
#[must_use]
pub fn parse_iso(text: &str) -> Option<i64> {
    let number = |part: &str, digits: usize| {
        let right = part.len() == digits && part.bytes().all(|b| b.is_ascii_digit());
        right.then(|| part.parse::<i64>().ok()).flatten()
    };
    let (date, time) = text.split_once('T').map_or((text, None), |(d, t)| (d, Some(t)));
    // Year, month and day with fixed widths
    let mut fields = date.split('-');
    let (year, month, day) = (number(fields.next()?, 4)?, number(fields.next()?, 2)?, number(fields.next()?, 2)?);
    if fields.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let midnight = days.saturating_mul(86_400_000);
    // A date alone is midnight
    let Some(time) = time else { return Some(midnight) };
    // The zone: "Z" or ±hh:mm
    let (clock, offset) = match time.strip_suffix('Z') {
        Some(clock) => (clock, 0),
        None => match time.find(['+', '-']) {
            Some(at) => {
                let (clock, zone) = time.split_at_checked(at)?;
                let sign = if zone.starts_with('-') { -1 } else { 1 };
                let (h, m) = zone.get(1..)?.split_once(':')?;
                let minutes = number(h, 2)?.saturating_mul(60).saturating_add(number(m, 2)?);
                (clock, minutes.saturating_mul(sign).saturating_mul(60_000))
            }
            None => (time, 0),
        },
    };
    // Hours and minutes, then optional seconds
    let mut parts = clock.split(':');
    let (hour, minute) = (number(parts.next()?, 2)?, number(parts.next()?, 2)?);
    let (second, milli) = match parts.next() {
        Some(seconds) => {
            let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, ""));
            if !fraction.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            // Three digits of the fraction are kept
            let padded: String = fraction.chars().chain("000".chars()).take(3).collect();
            (number(whole, 2)?, number(&padded, 3)?)
        }
        None => (0, 0),
    };
    if parts.next().is_some() || hour > 24 || minute > 59 || second > 59 {
        return None;
    }
    // The zone offset is taken back to UTC
    let seconds = hour.saturating_mul(3600).saturating_add(minute.saturating_mul(60)).saturating_add(second);
    Some(midnight.saturating_add(seconds.saturating_mul(1000)).saturating_add(milli).saturating_sub(offset))
}

/// Year, month and day of a day count from 1970-01-01.
#[must_use]
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    // Howard Hinnant's algorithm; the inputs are at most a few million days
    // Counted from the first of March so that the leap day comes last
    let z = days.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe.saturating_sub(doe / 1460).saturating_add(doe / 36_524).saturating_sub(doe / 146_096)) / 365;
    let doy = doe.saturating_sub((365_i64.saturating_mul(yoe)).saturating_add(yoe / 4).saturating_sub(yoe / 100));
    let mp = (5_i64.saturating_mul(doy).saturating_add(2)) / 153;
    let d = doy.saturating_sub((153_i64.saturating_mul(mp).saturating_add(2)) / 5).saturating_add(1);
    let m = if mp < 10 { mp.saturating_add(3) } else { mp.saturating_sub(9) };
    let y = yoe.saturating_add(era.saturating_mul(400)).saturating_add(i64::from(m <= 2));
    (y, m, d)
}

/// Days a JavaScript date reaches on either side of 1970.
pub const MAX_DAYS: i64 = 100_000_000;

/// The date of a serial; `None` past what a JavaScript date holds. Serial 60 of the 1900 system is the fictitious
/// 1900-02-29.
#[must_use]
pub fn serial_to_ymd(serial: f64, date1904: bool) -> Option<(i64, i64, i64)> {
    let days = serial.floor();
    if days.is_nan() || days.abs() > MAX_DAYS as f64 {
        return None;
    }
    // In range, so the cast is exact
    let days = days as i64;
    if !date1904 && days == 60 {
        return Some((1900, 2, 29));
    }
    // Before day 60 the 1900 system has no off-by-one; from 61 on it counts the fake leap day
    let base = match (date1904, days < 60) {
        (true, _) => days_from_civil(1904, 1, 1),
        (false, true) => days_from_civil(1899, 12, 31),
        (false, false) => days_from_civil(1899, 12, 30),
    };
    Some(civil_from_days(base.saturating_add(days)))
}

/// Day of the week of a date, 0 = Sunday.
#[must_use]
pub fn weekday((year, month, day): (i64, i64, i64)) -> i64 {
    // 1970-01-01 was a Thursday
    days_from_civil(year, month, day).saturating_add(4).rem_euclid(7)
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// The calendar date a text names: ISO, or the forms with slashes or a month name that `Date.parse` of V8 reads.
#[must_use]
pub fn parse_date(text: &str) -> Option<(i64, i64, i64)> {
    if let Some(ms) = parse_iso(text) {
        return Some(civil_from_days(ms.div_euclid(86_400_000)));
    }
    // Words and numbers, in the order they stand
    let parts: Vec<&str> = text.split([' ', ',', '/', '-']).filter(|p| !p.is_empty()).collect();
    let [a, b, c] = parts.as_slice() else { return None };
    let number = |p: &str| p.parse::<i64>().ok().filter(|_| p.len() <= 4 && p.bytes().all(|b| b.is_ascii_digit()));
    // A month name is known by its first three letters
    let month = |p: &str| {
        let head = p.get(..3)?.to_ascii_lowercase();
        let place = MONTHS.iter().position(|m| *m == head && p.bytes().all(|b| b.is_ascii_alphabetic()))?;
        i64::try_from(place).ok().map(|m| m.saturating_add(1))
    };
    let (y, m, d) = match (month(a), month(b)) {
        // "Jan 31, 2024" and "31 Jan 2024"
        (Some(m), _) => (number(c)?, m, number(b)?),
        (_, Some(m)) => (number(c)?, m, number(a)?),
        // "2024/1/31", else month first
        _ if a.len() > 2 => (number(a)?, number(b)?, number(c)?),
        _ => (number(c)?, number(a)?, number(b)?),
    };
    // Two digits are a year from 1950 to 2049
    let y = match y {
        0..=49 => y.saturating_add(2000),
        50..=99 => y.saturating_add(1900),
        _ => y,
    };
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| civil_from_days(days_from_civil(y, m, d)))
}
