//! Memory of a process, for the measurements of ARCHITECTURE §16 (`cargo xtask resource`) and `app.metrics` (§17.4).

/// Bytes of physical memory that process `pid` uses; `None` when it has ended or this system is not covered yet.
#[must_use]
pub fn resident_bytes(pid: u32) -> Option<u64> {
    read(pid)
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn read(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let size = u32::try_from(size_of::<PROCESS_MEMORY_COUNTERS>()).ok()?;
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    // SAFETY: no pointer is given, and the handle is closed below
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    // SAFETY: `process` is open, and `counters` is writable and as large as `size` says
    let is_read = unsafe { K32GetProcessMemoryInfo(process, &raw mut counters, size) }.as_bool();
    // SAFETY: `process` came from `OpenProcess` and is used no more
    unsafe { CloseHandle(process) }.ok();
    is_read.then(|| u64::try_from(counters.WorkingSetSize).ok()).flatten()
}

#[cfg(target_os = "linux")]
fn read(pid: u32) -> Option<u64> {
    // `VmRSS:    1234 kB`
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix("VmRSS:"))?;
    line.split_whitespace().next()?.parse::<u64>().ok().map(|kib| kib * 1024)
}

/// macOS counts a "footprint", which P5-09 measures on a Mac.
#[cfg(not(any(windows, target_os = "linux")))]
fn read(_pid: u32) -> Option<u64> {
    None
}
