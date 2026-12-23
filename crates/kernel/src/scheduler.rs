//! Timers on the platform's clock: a due timer is a command like any other (I3).

use std::collections::HashMap;
use std::time::Duration;

use crate::command::CommandRequest;

pub(crate) enum TimerOp {
    Set { key: String, delay: Duration, request: CommandRequest },
    Cancel(String),
    Pause(String),
    Resume(String),
}

enum When {
    Due(Duration),
    /// Paused with this much left.
    Left(Duration),
}

struct Timer {
    when: When,
    /// Order of setting, for timers that are due at the same moment.
    order: u64,
    request: CommandRequest,
}

impl Timer {
    /// `None` while paused: it never comes due and never wakes the app.
    fn due(&self) -> Option<Duration> {
        match self.when {
            // Only a running timer has a moment
            When::Due(due) => Some(due),
            When::Left(_) => None,
        }
    }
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
                self.timers.insert(key, Timer { when: When::Due(due), order: self.set_so_far, request });
            }
            TimerOp::Cancel(key) => {
                self.timers.remove(&key);
            }
            // Both do nothing to a timer that is gone, or already so
            TimerOp::Pause(key) => {
                if let Some(timer) = self.timers.get_mut(&key)
                    && let When::Due(due) = timer.when
                {
                    timer.when = When::Left(due.saturating_sub(now));
                }
            }
            TimerOp::Resume(key) => {
                if let Some(timer) = self.timers.get_mut(&key)
                    && let When::Left(left) = timer.when
                {
                    timer.when = When::Due(now.saturating_add(left));
                }
            }
        }
    }

    /// Takes every timer that is due, the earliest first.
    pub(crate) fn take_due(&mut self, now: Duration) -> Vec<CommandRequest> {
        // A timer is due at its moment, not only after it
        let is_due = |timer: &Timer| timer.due().is_some_and(|due| due <= now);
        let mut due: Vec<Timer> = self.timers.extract_if(|_, timer| is_due(timer)).map(|(_, timer)| timer).collect();
        due.sort_by_key(|timer| (timer.due(), timer.order));
        due.into_iter().map(|timer| timer.request).collect()
    }

    /// When the app must wake up next.
    pub(crate) fn next_due(&self) -> Option<Duration> {
        self.timers.values().filter_map(Timer::due).min()
    }
}
