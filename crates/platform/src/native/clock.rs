//! The system clocks.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use vd_contracts::CivilDateTime;

use crate::Clock;

pub struct StdClock {
    start: Instant,
}

impl StdClock {
    #[must_use]
    pub fn new() -> Self {
        Self { start: Instant::now() }
    }
}

impl Default for StdClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for StdClock {
    fn now_ms(&self) -> u64 {
        // A clock set before 1970 reads as 0
        let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
    }

    fn monotonic(&self) -> Duration {
        self.start.elapsed()
    }

    fn local(&self) -> CivilDateTime {
        local_time()
    }
}

/// A part of a date; the system never gives one that does not fit.
fn part(value: impl TryInto<u8>) -> u8 {
    value.try_into().unwrap_or_default()
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn local_time() -> CivilDateTime {
    // SAFETY: the function has no parameters and only fills the value it returns
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    // Months and days count from 1 here too
    CivilDateTime {
        year: i32::from(now.wYear),
        month: part(now.wMonth),
        day: part(now.wDay),
        hour: part(now.wHour),
        minute: part(now.wMinute),
        second: part(now.wSecond),
    }
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn local_time() -> CivilDateTime {
    use nix::libc;
    // SAFETY: `tm` is plain data for which all zero bytes are a valid value
    let mut now: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: a null pointer asks for the answer only as the return value
    let seconds = unsafe { libc::time(std::ptr::null_mut()) };
    // SAFETY: both pointers are to live values of this function; the `_r` form shares nothing between threads
    unsafe { libc::localtime_r(&raw const seconds, &raw mut now) };
    // Years count from 1900 and months from 0; a leap second is shown as the one before it
    CivilDateTime {
        year: now.tm_year.saturating_add(1900),
        month: part(now.tm_mon.saturating_add(1)),
        day: part(now.tm_mday),
        hour: part(now.tm_hour),
        minute: part(now.tm_min),
        second: part(now.tm_sec.min(59)),
    }
}
