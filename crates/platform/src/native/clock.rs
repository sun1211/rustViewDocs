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

    fn local_at(&self, at_ms: i64) -> CivilDateTime {
        local_time_at(at_ms)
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
    civil(unsafe { windows::Win32::System::SystemInformation::GetLocalTime() })
}

/// The time zone and summer time are those of the moment, not of today.
#[cfg(windows)]
#[allow(unsafe_code)]
fn local_time_at(at_ms: i64) -> CivilDateTime {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    // Steps of 100 ns since 1601; a moment before that reads as its beginning
    let ticks = u64::try_from(at_ms.saturating_add(11_644_473_600_000).saturating_mul(10_000)).unwrap_or_default();
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: every pointer is to a live value of this function, and nothing keeps one
    let done = unsafe {
        FileTimeToSystemTime(&raw const file, &raw mut utc)
            .and_then(|()| SystemTimeToTzSpecificLocalTime(None, &raw const utc, &raw mut local))
    };
    // A moment that the system cannot place gives a date without a month
    if done.is_ok() { civil(local) } else { civil(SYSTEMTIME::default()) }
}

/// The date and time out of the form that Windows has for them.
#[cfg(windows)]
fn civil(now: windows::Win32::Foundation::SYSTEMTIME) -> CivilDateTime {
    // Months and days count from 1 here too
    CivilDateTime {
        // All zero stands for no date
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
    // SAFETY: a null pointer asks for the answer only as the return value
    civil(unsafe { nix::libc::time(std::ptr::null_mut()) })
}

#[cfg(unix)]
fn local_time_at(at_ms: i64) -> CivilDateTime {
    civil(at_ms.div_euclid(1000))
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn civil(seconds: nix::libc::time_t) -> CivilDateTime {
    use nix::libc;
    // SAFETY: `tm` is plain data for which all zero bytes are a valid value
    let mut now: libc::tm = unsafe { std::mem::zeroed() };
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
