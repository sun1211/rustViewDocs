//! The engine child (`$SRC` `main/engine-process.ts`), over its stdin and stdout (spike P0-02).
//! If this process dies, the OS closes the child's stdin; a host that exits at end of input (§9.1) then ends.

use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use vd_contracts::EngineError;

use crate::{EngineChild, EngineExit, EngineHost, EngineProcess, ExitListener, Result};

/// The argument that starts the app as the engine host.
pub const ENGINE_HOST_ARG: &str = "--engine-host";

pub struct ProcessEngineHost {
    program: PathBuf,
    args: Vec<String>,
}

impl ProcessEngineHost {
    /// A host that starts `program` with `args`.
    #[must_use]
    pub fn new(program: PathBuf, args: Vec<String>) -> Self {
        Self { program, args }
    }
}

fn unavailable() -> EngineError {
    EngineError::EngineUnavailable { engine: "engine-host".into() }
}

fn lock(child: &Mutex<Child>) -> MutexGuard<'_, Child> {
    child.lock().unwrap_or_else(PoisonError::into_inner)
}

impl EngineHost for ProcessEngineHost {
    fn spawn(&self, on_exit: ExitListener) -> Result<EngineChild> {
        // Warnings of the engine reach our stderr, as `$SRC` inherits them
        let mut command = Command::new(&self.program);
        command.args(&self.args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit());
        #[cfg(windows)]
        super::windows::without_console(&mut command);
        // Linux ends it with the app; the other systems have their own way below
        #[cfg(target_os = "linux")]
        let started = super::linux::spawn_bound(command);
        #[cfg(not(target_os = "linux"))]
        let started = command.spawn();
        let mut child = started.map_err(|_| unavailable())?;
        // Without a job the engine still ends when its input does, so a refusal is no reason to stop here
        #[cfg(windows)]
        let job = super::windows::Job::around(&child).ok();
        let (Some(to_engine), Some(from_engine)) = (child.stdin.take(), child.stdout.take()) else {
            // Cannot happen with piped handles; a child without a channel is useless, so end it
            child.kill().ok();
            child.wait().ok();
            return Err(unavailable());
        };
        let id = child.id();
        let child = Arc::new(Mutex::new(child));
        // The exit watcher: one blocked thread per child, which also reaps it
        let watched = Arc::clone(&child);
        let killed = Arc::new(AtomicBool::new(false));
        let was_killed = Arc::clone(&killed);
        std::thread::spawn(move || {
            let exit = wait_for_exit(&watched, id);
            // Why: Windows has no signals, a killed process has the exit code its killer chose
            on_exit(if was_killed.load(Ordering::SeqCst) { EngineExit::Killed } else { exit });
        });
        Ok(EngineChild {
            to_engine: Box::new(to_engine),
            from_engine: Box::new(from_engine),
            process: Box::new(ChildProcess {
                child,
                id,
                killed,
                #[cfg(windows)]
                _job: job,
            }),
        })
    }
}

fn exit_of(status: ExitStatus) -> EngineExit {
    // No code means a signal ended it
    status.code().map_or(EngineExit::Killed, EngineExit::Code)
}

/// Blocks until the child has ended, without holding the lock that `kill` needs, and reaps it.
#[cfg(unix)]
fn wait_for_exit(child: &Mutex<Child>, id: u32) -> EngineExit {
    wait_without_reaping(id);
    // The child has ended, so this returns at once; until here its pid could not be reused
    lock(child).wait().map_or(EngineExit::Killed, exit_of)
}

#[cfg(unix)]
#[allow(unsafe_code)]
pub(super) fn wait_without_reaping(id: u32) {
    use nix::libc;
    loop {
        // SAFETY: `siginfo_t` is plain data for which all zero bytes are a valid value
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        // SAFETY: `info` is a valid, writable `siginfo_t`; `WNOWAIT` leaves the child for `Child::wait` to reap
        let result = unsafe { libc::waitid(libc::P_PID, id as libc::id_t, &mut info, libc::WEXITED | libc::WNOWAIT) };
        // A signal to this thread interrupts the wait; any other error means there is nothing to wait for
        if result == 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            return;
        }
    }
}

/// Without `waitid` the status is polled, so the lock stays free for `kill` between looks.
#[cfg(not(unix))]
fn wait_for_exit(child: &Mutex<Child>, _id: u32) -> EngineExit {
    // Look, release the lock, pause
    loop {
        match lock(child).try_wait() {
            Ok(Some(status)) => return exit_of(status),
            Ok(None) => {}
            Err(_) => return EngineExit::Killed,
        }
        // Short enough that an exit is seen promptly
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

struct ChildProcess {
    child: Arc<Mutex<Child>>,
    id: u32,
    /// We ended it on Windows, where its exit code does not say so.
    killed: Arc<AtomicBool>,
    /// Ends the child with the app, also when the app is killed.
    #[cfg(windows)]
    _job: Option<super::windows::Job>,
}

impl ChildProcess {
    fn end(&self) -> std::io::Result<()> {
        let mut child = lock(&self.child);
        // A child that ended by itself before keeps its own exit code
        if cfg!(windows) && matches!(child.try_wait(), Ok(None)) {
            self.killed.store(true, Ordering::SeqCst);
        }
        child.kill()
    }
}

impl EngineProcess for ChildProcess {
    fn id(&self) -> u32 {
        self.id
    }

    fn kill(&self) -> Result<()> {
        // `Child::kill` does nothing for a reaped child, so no other process can be hit
        self.end().map_err(|_| EngineError::Engine { message: "could not stop the engine".into() })
    }
}

impl Drop for ChildProcess {
    fn drop(&mut self) {
        // A dropped engine must never stay; the watcher thread reaps it
        self.end().ok();
    }
}
