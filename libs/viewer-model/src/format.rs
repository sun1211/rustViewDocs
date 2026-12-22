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
    todo!()
}

/// Makes the byte limit of an error readable: "limit 52428800" reads "limit 50.0 MB".
#[must_use]
pub fn describe_error_params(params: &[(&'static str, ErrorParam)]) -> Vec<(&'static str, ErrorParam)> {
    todo!()
}

/// Adds one to a string of digits.
fn increment(digits: &mut Vec<u8>) {
    todo!()
}

/// A number as `toLocaleString("en", { maximumFractionDigits: 2 })` writes it: grouped, halves away from zero
/// on the shortest decimal form.
#[must_use]
pub fn format_number(value: f64) -> String {
    todo!()
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn day_number(date: CivilDateTime) -> i64 {
    todo!()
}

/// A recent file's age: "Today", "Yesterday", the weekday within a week, else "Sep 1". Both dates are local.
#[must_use]
pub fn format_recent_date(opened: CivilDateTime, now: CivilDateTime, t: Translate<'_>) -> String {
    todo!()
}

/// The label of a kind for the format icons.
#[must_use]
pub fn format_kind_label(kind: DocumentKind, t: Translate<'_>) -> String {
    todo!()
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
    todo!()
}
