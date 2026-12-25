//! One contract suite per platform trait, run against the fake and the native implementation (ARCHITECTURE §17.1).
// Helpers outside #[test] functions unwrap and panic too: a failure there is a failing test
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod clipboard;
mod clock;
mod dialogs;
mod engine_host;
mod file_log_sink;
mod file_source;
mod font_provider;
mod key_value_store;
mod link_launcher;
#[cfg(target_os = "linux")]
mod linux;
mod log_sink;
mod media_player;
mod memory;
mod native_menu;
mod paths;
mod platform;
mod power;
mod single_instance;
mod system_theme;
#[cfg(windows)]
mod windows;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use vd_contracts::EngineError;

/// A fresh folder inside the build's own temp folder, removed when dropped.
pub struct TempDir(PathBuf);

// A new folder is not a default value
#[allow(clippy::new_without_default)]
impl TempDir {
    pub fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("p406-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst));
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        // A folder left by an earlier run must not leak into this one
        std::fs::remove_dir_all(&path).ok();
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

pub fn unsupported<T>(feature: &str) -> Result<T, EngineError> {
    Err(EngineError::UnsupportedOnPlatform { feature: feature.into() })
}
