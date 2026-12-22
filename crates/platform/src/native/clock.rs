//! The system clocks.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::Clock;

pub struct StdClock {
    start: Instant,
}

impl StdClock {
    #[must_use]
    pub fn new() -> Self {
        todo!()
    }
}

impl Default for StdClock {
    fn default() -> Self {
        todo!()
    }
}

impl Clock for StdClock {
    fn now_ms(&self) -> u64 {
        todo!()
    }

    fn monotonic(&self) -> Duration {
        todo!()
    }
}
