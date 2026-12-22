//! A clock a test moves (`$SRC` `FakeClock`, which starts at 1000).

use std::sync::Mutex;
use std::time::Duration;

use super::lock;
use crate::Clock;

pub struct FakeClock {
    /// Wall and monotonic time move together.
    state: Mutex<(u64, Duration)>,
}

impl Default for FakeClock {
    fn default() -> Self {
        todo!()
    }
}

impl FakeClock {
    pub fn advance(&self, by: Duration) {
        todo!()
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        todo!()
    }

    fn monotonic(&self) -> Duration {
        todo!()
    }
}
