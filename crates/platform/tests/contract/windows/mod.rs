//! What only Windows does (P9-01): the engine child in its job, files that others hold, and each native service.
//! Nothing here touches the clipboard, the browser or the screen of the user.
#![allow(unsafe_code)]

mod files;
mod process;
mod services;
mod windowed;

use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(20);

/// Looks until `found` has an answer.
fn wait_for<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + WAIT;
    loop {
        // Looked at least once, however slow the computer is
        if let Some(answer) = found() {
            return answer;
        }
        // The delay only spares the processor
        assert!(Instant::now() < deadline, "no {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}
