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
