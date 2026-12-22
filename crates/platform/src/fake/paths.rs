//! Fixed folders that exist nowhere.

use std::path::PathBuf;

use crate::{Paths, Result};

pub struct FakePaths {
    pub data_dir: PathBuf,
    pub temp_dir: PathBuf,
    pub executable: PathBuf,
}

impl Default for FakePaths {
    fn default() -> Self {
        Self { data_dir: "/fake/data".into(), temp_dir: "/fake/temp".into(), executable: "/fake/viewdocs".into() }
    }
}

impl Paths for FakePaths {
    fn data_dir(&self) -> Result<PathBuf> {
        Ok(self.data_dir.clone())
    }

    fn temp_dir(&self) -> PathBuf {
        self.temp_dir.clone()
    }

    fn executable(&self) -> Result<PathBuf> {
        Ok(self.executable.clone())
    }
}
