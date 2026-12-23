//! Ids and origins every layer shares (ARCHITECTURE §4, §20 I3).

use serde::{Deserialize, Serialize};

/// One open document; never reused while the app runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DocId(pub u64);

/// Where a command request came from: every entry point of invariant I3 has a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    Ui,
    Shortcut,
    Menu,
    Drop,
    Launch,
    SecondInstance,
    Watcher,
    Power,
    Timer,
    Control,
    /// The completion of a job.
    Job,
    EngineExit,
    /// A follow-up another command asked for.
    Command,
    /// A follow-up an event handler asked for.
    Event,
}
