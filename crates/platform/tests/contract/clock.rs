//! `Clock`: both move forward; the fake only when told.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use vd_contracts::CivilDateTime;
use vd_platform::Clock;
use vd_platform::fake::{FAKE_LOCAL, FakeClock};
use vd_platform::native::StdClock;

fn never_goes_back(clock: &dyn Clock) {
    let first = clock.monotonic();
    assert!(clock.monotonic() >= first);
}

#[test]
fn the_fake_moves_only_when_told() {
    let clock = FakeClock::default();
    never_goes_back(&clock);
    // `$SRC` `FakeClock` starts at 1000
    assert_eq!((clock.now_ms(), clock.monotonic()), (1000, Duration::ZERO));
    clock.advance(Duration::from_millis(250));
    assert_eq!((clock.now_ms(), clock.monotonic()), (1250, Duration::from_millis(250)));
}

#[test]
fn the_native_clock_is_the_system_time() {
    let clock = StdClock::new();
    never_goes_back(&clock);
    // Bracketed by two readings of the same source
    let system = || SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    let (before, now, after) = (system(), clock.now_ms(), system());
    assert!(before <= now && now <= after, "{before} {now} {after}");
}

#[test]
fn the_fake_has_one_local_time() {
    let clock = FakeClock::default();
    clock.advance(Duration::from_secs(1));
    assert_eq!(clock.local(), FAKE_LOCAL);
}

/// Minutes since the start of 2000, by the calendar.
fn minutes(at: CivilDateTime) -> i64 {
    let leap = |y: i64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let year = i64::from(at.year);
    let lengths = [31, if leap(year) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    // Whole years, whole months, days
    let years: i64 = (2000..year).map(|y| if leap(y) { 366 } else { 365 }).sum();
    let months: i64 = lengths[..usize::from(at.month) - 1].iter().sum();
    ((years + months + i64::from(at.day) - 1) * 24 + i64::from(at.hour)) * 60 + i64::from(at.minute)
}

#[test]
fn the_native_local_time_is_the_system_time_in_some_zone() {
    let clock = StdClock::new();
    // 2000-01-01 in Unix time
    let since_2000 = |ms: u64| i64::try_from(ms / 60_000).unwrap() - 946_684_800 / 60;
    let (before, local, after) = (since_2000(clock.now_ms()), clock.local(), since_2000(clock.now_ms()));
    assert!((1..=12).contains(&local.month) && (1..=31).contains(&local.day));
    assert!(local.hour < 24 && local.minute < 60 && local.second < 60);
    // Every zone of the world is a whole number of quarters from UTC, at most 14 hours
    let is_zone = |utc: i64| (minutes(local) - utc) % 15 == 0 && (minutes(local) - utc).abs() <= 14 * 60;
    assert!(is_zone(before) || is_zone(after), "{local:?}");
}
