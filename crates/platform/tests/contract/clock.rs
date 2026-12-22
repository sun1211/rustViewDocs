//! `Clock`: both move forward; the fake only when told.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use vd_platform::Clock;
use vd_platform::fake::FakeClock;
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
