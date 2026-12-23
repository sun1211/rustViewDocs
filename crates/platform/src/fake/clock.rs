//! A clock a test moves (`$SRC` `FakeClock`, which starts at 1000).

use std::sync::Mutex;
use std::time::Duration;

use vd_contracts::CivilDateTime;

use super::lock;
use crate::Clock;

/// The local time of every test; it does not move.
pub const FAKE_LOCAL: CivilDateTime = CivilDateTime { year: 2026, month: 1, day: 15, hour: 12, minute: 0, second: 0 };

pub struct FakeClock {
    /// Wall and monotonic time move together.
    state: Mutex<(u64, Duration)>,
}

impl Default for FakeClock {
    fn default() -> Self {
        Self { state: Mutex::new((1000, Duration::ZERO)) }
    }
}

impl FakeClock {
    pub fn advance(&self, by: Duration) {
        let mut state = lock(&self.state);
        state.0 += u64::try_from(by.as_millis()).unwrap_or(u64::MAX);
        state.1 += by;
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        lock(&self.state).0
    }

    fn monotonic(&self) -> Duration {
        lock(&self.state).1
    }

    fn local(&self) -> CivilDateTime {
        FAKE_LOCAL
    }

    fn local_at(&self, _at_ms: i64) -> CivilDateTime {
        FAKE_LOCAL
    }
}
