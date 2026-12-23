//! What features know of each other: shared slices and events (ARCHITECTURE §5.2, §6). `ViewSettings` is a shared
//! slice too and stands with the other models.

use crate::RecentFile;

/// The recent files, newest first. Here `source_id` is a token of this session, never a path (§6).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentFiles(pub Vec<RecentFile>);

/// The view preferences changed; the new ones are in the `ViewSettings` slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsChanged;
