//! The memory of a process, for measurements.

use vd_platform::native::resident_bytes;

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn a_running_process_uses_memory_and_what_it_takes_is_counted() {
    let own = || resident_bytes(std::process::id()).unwrap();
    let before = own();
    // Written to, or the system would not give the pages
    let taken = vec![1_u8; 64 * 1024 * 1024];
    let grown = own() - before;
    assert!(taken.iter().all(|byte| *byte == 1));
    assert!((60..80).contains(&(grown / 1024 / 1024)), "{grown} bytes more");
}

#[test]
fn a_process_that_is_not_there_has_none() {
    assert_eq!(resident_bytes(u32::MAX), None);
}
