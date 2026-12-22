//! Suspend, screen lock and idle time (`$SRC` `main/main.ts` `watchPower`). The release policy (5 minutes idle,
//! checked every 60 s) is the caller's.

use crate::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerEvent {
    Suspend,
    LockScreen,
}

pub type PowerListener = Box<dyn Fn(PowerEvent) + Send + Sync>;

pub trait Power: Send + Sync {
    /// Sends every later suspend and lock to `listener`.
    fn subscribe(&self, listener: PowerListener) -> Result<()>;
    /// Seconds since the user last did anything.
    fn idle_seconds(&self) -> Result<u64>;
}
