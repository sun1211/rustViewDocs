//! One running app (`$SRC` `main/main.ts` `requestSingleInstanceLock`).

use crate::Result;

/// Which launch this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstanceRole {
    /// The first: it keeps running and receives later arguments.
    Primary,
    /// A later one: its arguments were handed over and it should exit.
    Secondary,
}

/// Receives the arguments of a later launch.
pub type ArgsListener = Box<dyn Fn(Vec<String>) + Send + Sync>;

pub trait SingleInstance: Send + Sync {
    /// Takes the lock, or hands `args` to the launch that holds it.
    fn acquire(&self, args: &[String], on_args: ArgsListener) -> Result<InstanceRole>;
}
