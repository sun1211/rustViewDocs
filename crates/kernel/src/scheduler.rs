//! Timers on the platform's clock: a due timer is a command like any other (I3).

use std::collections::HashMap;
use std::time::Duration;

use crate::command::CommandRequest;

pub(crate) enum TimerOp {
    Set { key: String, delay: Duration, request: CommandRequest },
    Cancel(String),
}

struct Timer {
    due: Duration,
    /// Order of setting, for timers that are due at the same moment.
    order: u64,
    request: CommandRequest,
}

#[derive(Default)]
pub(crate) struct Scheduler {
    timers: HashMap<String, Timer>,
    set_so_far: u64,
}

impl Scheduler {
    pub(crate) fn apply(&mut self, op: TimerOp, now: Duration) {
        match op {
            TimerOp::Set { key, delay, request } => {
                // The same key replaces the timer, also its place among equals
                self.set_so_far += 1;
                // A delay past the end of the clock means "never", not an overflow
                let due = now.saturating_add(delay);
                self.timers.insert(key, Timer { due, order: self.set_so_far, request });
            }
            TimerOp::Cancel(key) => {
                self.timers.remove(&key);
            }
        }
    }

    /// Takes every timer that is due, the earliest first.
    pub(crate) fn take_due(&mut self, now: Duration) -> Vec<CommandRequest> {
        // A timer is due at its moment, not only after it
        let mut due: Vec<Timer> = self.timers.extract_if(|_, timer| timer.due <= now).map(|(_, timer)| timer).collect();
        due.sort_by_key(|timer| (timer.due, timer.order));
        due.into_iter().map(|timer| timer.request).collect()
    }

    /// When the app must wake up next.
    pub(crate) fn next_due(&self) -> Option<Duration> {
        self.timers.values().map(|timer| timer.due).min()
    }
}
