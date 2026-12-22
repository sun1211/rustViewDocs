//! Time (`$SRC` `Clock`).

use std::time::Duration;

pub trait Clock: Send + Sync {
    /// Wall-clock milliseconds since 1970.
    fn now_ms(&self) -> u64;
    /// Time that never goes backwards, from an arbitrary start.
    fn monotonic(&self) -> Duration;
}
