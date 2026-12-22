//! The engine child (`$SRC` `main/engine-process.ts`), over its stdin and stdout (spike P0-02).
//! If this process dies, the OS closes the child's stdin; a host that exits at end of input (§9.1) then ends.

use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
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
        todo!()
    }
}

fn unavailable() -> EngineError {
    todo!()
}

fn lock(child: &Mutex<Child>) -> MutexGuard<'_, Child> {
    todo!()
}

impl EngineHost for ProcessEngineHost {
    fn spawn(&self, on_exit: ExitListener) -> Result<EngineChild> {
        todo!()
    }
}

fn exit_of(status: ExitStatus) -> EngineExit {
    todo!()
}

/// Blocks until the child has ended, without holding the lock that `kill` needs, and reaps it.
#[cfg(unix)]
fn wait_for_exit(child: &Mutex<Child>, id: u32) -> EngineExit {
    todo!()
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn wait_without_reaping(id: u32) {
    todo!()
}

/// Without `waitid` the status is polled, so the lock stays free for `kill` between looks.
#[cfg(not(unix))]
fn wait_for_exit(child: &Mutex<Child>, _id: u32) -> EngineExit {
    todo!()
}

struct ChildProcess {
    child: Arc<Mutex<Child>>,
    id: u32,
}

impl EngineProcess for ChildProcess {
    fn id(&self) -> u32 {
        todo!()
    }

    fn kill(&self) -> Result<()> {
        todo!()
    }
}

impl Drop for ChildProcess {
    fn drop(&mut self) {
        todo!()
    }
}
