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
    todo!()
}

pub struct NativePaths {
    build: Build,
    data_override: Option<PathBuf>,
}

impl NativePaths {
    /// A release build is one without debug assertions that is not an e2e build.
    #[must_use]
    pub fn new(is_e2e: bool, data_override: Option<PathBuf>) -> Self {
        todo!()
    }
}

impl Paths for NativePaths {
    fn data_dir(&self) -> Result<PathBuf> {
        todo!()
    }

    fn temp_dir(&self) -> PathBuf {
        todo!()
    }

    fn executable(&self) -> Result<PathBuf> {
        todo!()
    }
}
