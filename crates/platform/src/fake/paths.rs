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
        todo!()
    }
}

impl Paths for FakePaths {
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
