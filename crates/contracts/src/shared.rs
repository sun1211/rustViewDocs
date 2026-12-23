//! What features know of each other: shared slices and events (ARCHITECTURE §5.2, §6). `ViewSettings` is a shared
//! slice too and stands with the other models.

use crate::RecentFile;
use serde::{Deserialize, Serialize};

/// The recent files, newest first. Here `source_id` is a token of this session, never a path (§6).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentFiles(pub Vec<RecentFile>);

/// The view preferences changed; the new ones are in the `ViewSettings` slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsChanged;

/// How the engine process is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EngineStatus {
    #[default]
    Starting,
    Ready,
    /// It ended and is started again: the first, second or third time within a minute.
    Restarting {
        attempt: u32,
    },
    /// It keeps ending and is not started again.
    Stopped,
}

/// The engine runs again after it ended; every document it held is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineRestarted;

/// Why memory is given back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoryLevel {
    /// The app is hidden or idle.
    Background,
    /// The system goes to sleep or the screen is locked.
    Suspend,
}

/// Everything that can be rebuilt should be dropped now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryRelease(pub MemoryLevel);
