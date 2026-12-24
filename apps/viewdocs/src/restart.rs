//! "Restart" on the screen of an engine that has stopped: this run ends, and a new one takes its place (`$SRC` `main/main.ts`
//! `relaunch`).

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use vd_platform::Paths;
use vd_platform::native::NativePaths;

use crate::app::Error;

/// Tells a new run that the old one is still ending.
pub(crate) const RESTARTED_ARG: &str = "--restarted";

/// Whether this run is to be followed by another one.
#[derive(Clone, Default)]
pub struct Restart(Arc<AtomicBool>);

impl Restart {
    /// The window closes as always; what is saved is saved first.
    pub fn ask(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    #[must_use]
    pub fn is_asked(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Starts the program again. The new run waits until this process has ended: the running app would take its launch over.
pub(crate) fn start_again() -> Result<(), Error> {
    let program = NativePaths::new(false, None).executable()?;
    let mut child = Command::new(program).arg(RESTARTED_ARG).stdin(Stdio::piped()).spawn()?;
    // Never closed by this program: the system does it when the process is gone
    std::mem::forget(child.stdin.take());
    Ok(())
}

/// Waits until `old`, which the run before holds open, is closed.
pub(crate) fn wait_for_end(mut old: impl Read) {
    // Nothing is ever written to it; an error is an end as well
    std::io::copy(&mut old, &mut std::io::sink()).ok();
}

#[cfg(test)]
mod tests {
    use std::io::pipe;
    use std::sync::mpsc::{RecvTimeoutError, channel};
    use std::time::Duration;

    use super::wait_for_end;

    #[test]
    fn a_new_run_waits_until_the_old_one_has_ended() {
        let (reader, writer) = pipe().unwrap();
        let (send, ended) = channel();
        // The new run
        let run = std::thread::spawn(move || {
            wait_for_end(reader);
            send.send(()).unwrap();
        });
        // As long as the old one lives nothing happens
        assert_eq!(ended.recv_timeout(Duration::from_millis(100)), Err(RecvTimeoutError::Timeout));
        drop(writer);
        assert_eq!(ended.recv_timeout(Duration::from_secs(10)), Ok(()));
        run.join().unwrap();
    }
}
