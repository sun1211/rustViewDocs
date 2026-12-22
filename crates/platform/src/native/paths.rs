//! The data folder rule of §13 and the other well-known paths.

use std::path::{Path, PathBuf};

use vd_contracts::EngineError;

use crate::{Paths, Result};

/// The folder of the packaged v1.0 app.
const RELEASE_DIR: &str = "ViewDocs";
/// The folder of debug and e2e builds.
const DEVELOPMENT_DIR: &str = "ViewDocs-dev";

/// Which data folder a build may open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Build {
    Release,
    /// Debug and e2e builds.
    Development,
}

/// The data folder under the OS config folder. Only a release build resolves the real `ViewDocs` folder.
#[must_use]
pub fn resolve_data_dir(build: Build, config_dir: &Path, data_override: Option<&Path>) -> PathBuf {
    let real = config_dir.join(RELEASE_DIR);
    match build {
        // The override is a test hook: a release build ignores it
        Build::Release => real,
        // An empty override counts as none, and one naming the real folder is refused
        Build::Development => data_override
            .filter(|path| !path.as_os_str().is_empty() && *path != real)
            .map_or_else(|| config_dir.join(DEVELOPMENT_DIR), Path::to_path_buf),
    }
}

pub struct NativePaths {
    build: Build,
    data_override: Option<PathBuf>,
}

impl NativePaths {
    /// A release build is one without debug assertions that is not an e2e build.
    #[must_use]
    pub fn new(is_e2e: bool, data_override: Option<PathBuf>) -> Self {
        let is_release = !cfg!(debug_assertions) && !is_e2e;
        let build = if is_release { Build::Release } else { Build::Development };
        Self { build, data_override }
    }
}

impl Paths for NativePaths {
    fn data_dir(&self) -> Result<PathBuf> {
        // Electron's `userData` parent on every OS
        let config = dirs::config_dir().ok_or_else(|| EngineError::NotFound { what: "config folder".into() })?;
        Ok(resolve_data_dir(self.build, &config, self.data_override.as_deref()))
    }

    fn temp_dir(&self) -> PathBuf {
        std::env::temp_dir()
    }

    fn executable(&self) -> Result<PathBuf> {
        std::env::current_exe().map_err(|_| EngineError::NotFound { what: "executable".into() })
    }
}
