//! Sizes, numbers, dates and names for display (`$SRC` `viewer-ui/format-bytes.ts`, `logic/format.ts`, and the
//! `toLocaleString("en")` of the sheet statistics). The caller passes local dates: no clock and no time zone here.

use crate::{Arg, Translate};
use vd_contracts::{CivilDateTime, DocumentKind, ErrorParam, RecentFile};

/// Byte units, base 1024.
const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/// From Thursday, the weekday of 1970-01-01.
const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];

/// "1.4 MB": one decimal above bytes, none for bytes.
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    // Climb the ladder until the number is below 1024 or the last unit is reached
    let mut unit = 0;
    let mut divisor: u128 = 1;
    while u128::from(bytes) >= divisor * 1024 && unit < UNITS.len() - 1 {
        divisor *= 1024;
        unit += 1;
    }
    let name = UNITS.get(unit).copied().unwrap_or_default();
    if unit == 0 {
        return format!("{bytes} {name}");
    }
    // Tenths in integers: halves go up, as `toFixed` does
    let tenths = (u128::from(bytes) * 10 + divisor / 2) / divisor;
    format!("{}.{} {name}", tenths / 10, tenths % 10)
}

/// Makes the byte limit of an error readable: "limit 52428800" reads "limit 50.0 MB".
#[must_use]
pub fn describe_error_params(params: &[(&'static str, ErrorParam)]) -> Vec<(&'static str, ErrorParam)> {
    let is_size = params.iter().any(|(n, v)| *n == "limit" && *v == ErrorParam::Text("maxFileBytes".into()));
    let readable = |(name, value): &(&'static str, ErrorParam)| match value {
        // Only byte limits are sizes; counts keep their number
        ErrorParam::Number(max) if *name == "max" && is_size => (*name, ErrorParam::Text(format_bytes(*max))),
        other => (*name, other.clone()),
    };
    params.iter().map(readable).collect()
}

/// Adds one to a string of digits.
fn increment(digits: &mut Vec<u8>) {
    // The last digit takes the one first
    // Nines turn to zeros until a digit can take the carry
    for d in digits.iter_mut().rev() {
        if *d < b'9' {
            *d += 1;
            return;
        }
        *d = b'0';
    }
    digits.insert(0, b'1');
}

/// A number as `toLocaleString("en", { maximumFractionDigits: 2 })` writes it: grouped, halves away from zero
/// on the shortest decimal form.
#[must_use]
pub fn format_number(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if value.is_infinite() {
        return format!("{sign}∞");
    }
    // The shortest digits that read back as the value; Rust never writes an exponent here
    let text = value.abs().to_string();
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut digits: Vec<u8> = whole.bytes().chain(fraction.bytes().chain(*b"00").take(2)).collect();
    // The third decimal decides the rounding
    if fraction.as_bytes().get(2).is_some_and(|d| *d >= b'5') {
        increment(&mut digits);
    }
    let (whole, cents) = digits.split_at(digits.len().saturating_sub(2));
    // A comma before every group of three
    let mut out = sign.to_owned();
    for (i, d) in whole.iter().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(char::from(*d));
    }
    // Trailing zeros of the fraction are not written
    let cents: String = cents.iter().map(|&d| char::from(d)).collect();
    let cents = cents.trim_end_matches('0');
    if !cents.is_empty() {
        out.push('.');
        out.push_str(cents);
    }
    out
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn day_number(date: CivilDateTime) -> i64 {
    // Count years from March, so the leap day is the last day of the year
    let month = i64::from(date.month);
    let year = i64::from(date.year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + i64::from(date.day) - 1;
    // 146097 days per 400 years; 719468 days from year 0 to 1970
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// A recent file's age: "Today", "Yesterday", the weekday within a week, else "Sep 1". Both dates are local.
#[must_use]
pub fn format_recent_date(opened: CivilDateTime, now: CivilDateTime, t: Translate<'_>) -> String {
    // The future counts as today
    // Within a week the weekday says enough
    // Calendar days, not spans of 24 hours, so "yesterday" means yesterday
    let opened_day = day_number(opened);
    let days = day_number(now) - opened_day;
    if days <= 0 {
        return t("ui.recent.today", &[]);
    }
    if days == 1 {
        return t("ui.recent.yesterday", &[]);
    }
    if days < 7 {
        let weekday = usize::try_from(opened_day.rem_euclid(7)).unwrap_or(0);
        return WEEKDAYS.get(weekday).copied().unwrap_or_default().to_owned();
    }
    let month = MONTHS.get(usize::from(opened.month.saturating_sub(1))).copied().unwrap_or_default();
    format!("{month} {}", opened.day)
}

/// The label of a kind for the format icons.
#[must_use]
pub fn format_kind_label(kind: DocumentKind, t: Translate<'_>) -> String {
    // Product names
    // Each kind has its own catalog key
    let key = match kind {
        DocumentKind::Pdf => "ui.format.pdf",
        DocumentKind::Vector => "ui.format.vector",
        DocumentKind::Design => "ui.format.design",
        DocumentKind::Sheet => "ui.format.excel",
        DocumentKind::Slides => "ui.format.powerpoint",
        DocumentKind::Word => "ui.format.word",
    };
    t(key, &[] as &[(&str, Arg<'_>)])
}

/// The first `limit` recent files with their date labels. `to_local` turns a stored time into a local date.
#[must_use]
pub fn describe_recents<'a>(
    recents: &'a [RecentFile],
    now: CivilDateTime,
    limit: usize,
    to_local: impl Fn(i64) -> CivilDateTime,
    t: Translate<'_>,
) -> Vec<(&'a RecentFile, String)> {
    // The list is kept newest first, so the head is what is shown
    recents.iter().take(limit).map(|r| (r, format_recent_date(to_local(r.opened_at), now, t))).collect()
}
