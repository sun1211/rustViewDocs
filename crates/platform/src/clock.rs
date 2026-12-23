//! Time (`$SRC` `Clock`).

use std::time::Duration;

use vd_contracts::CivilDateTime;

pub trait Clock: Send + Sync {
    /// Wall-clock milliseconds since 1970.
    fn now_ms(&self) -> u64;
    /// Time that never goes backwards, from an arbitrary start.
    fn monotonic(&self) -> Duration;
    /// The date and time where the user is, as `TODAY()` and the list of recent files need it.
    fn local(&self) -> CivilDateTime;
    /// What `local` was at a moment, in milliseconds since 1970.
    fn local_at(&self, at_ms: i64) -> CivilDateTime;
}
