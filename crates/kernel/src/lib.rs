//! L2: dispatcher, store, jobs, events (ARCHITECTURE §6-§8, §10, §20). It knows no document and no engine logic:
//! features install slices, commands and event handlers, and every state change is one command run by the
//! dispatcher on a draft that replaces the store only when the command succeeds.

mod command;
mod ctx;
mod effects;
mod error;
pub mod i18n;
mod inbox;
mod install;
mod jobs;
mod kernel;
mod scheduler;
mod store;
mod sync;

pub use command::{Command, CommandInfo, CommandMeta, CommandRequest, MenuPlace, Origins};
pub use ctx::Ctx;
pub use effects::{Effect, MediaCopy};
pub use error::{CommandError, InstallError, Message};
pub use inbox::Inbox;
pub use install::{Enqueue, Event, Feature, Installer};
pub use jobs::{JobEnv, JobKey, JobSpec, Pool, Progress, ProgressCell};
pub use kernel::{Kernel, KernelParts, Outcome, PumpReport};
pub use store::{ReadView, Slice};
