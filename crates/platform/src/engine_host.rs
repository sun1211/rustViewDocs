//! The engine child process (`$SRC` `main/engine-process.ts`): spawn, byte channel, kill, exit status.
//! The restart policy and the frames on the channel belong to the `engine` feature.

use std::io::{Read, Write};

use crate::Result;

/// How a child ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineExit {
    /// It exited by itself with this code.
    Code(i32),
    /// It was ended from outside (a signal); there is no code.
    Killed,
}

/// Told once, from a platform thread, when the child has ended.
pub type ExitListener = Box<dyn FnOnce(EngineExit) + Send>;

/// Control of a running child. Dropping it kills the child, so no engine is left behind.
pub trait EngineProcess: Send + Sync {
    /// The OS process id.
    fn id(&self) -> u32;
    /// Ends the child at once; harmless when it has already ended.
    fn kill(&self) -> Result<()>;
}

/// A started engine: the pipe to it, the pipe from it, and its control. Closing `to_engine` asks it to exit.
pub struct EngineChild {
    pub to_engine: Box<dyn Write + Send>,
    pub from_engine: Box<dyn Read + Send>,
    pub process: Box<dyn EngineProcess>,
}

pub trait EngineHost: Send + Sync {
    /// Starts `viewdocs --engine-host`.
    fn spawn(&self, on_exit: ExitListener) -> Result<EngineChild>;
}
