//! A theme a test chooses.

use std::sync::Mutex;

use vd_contracts::AppTheme;

use super::lock;
use crate::{Result, SystemTheme};

#[derive(Default)]
pub struct FakeSystemTheme {
    theme: Mutex<Option<AppTheme>>,
    reads: Mutex<usize>,
}

impl FakeSystemTheme {
    pub fn set(&self, theme: AppTheme) {
        *lock(&self.theme) = Some(theme);
    }

    pub fn reads(&self) -> usize {
        *lock(&self.reads)
    }
}

impl SystemTheme for FakeSystemTheme {
    fn theme(&self) -> Result<AppTheme> {
        *lock(&self.reads) += 1;
        // Light until a test says otherwise
        Ok(lock(&self.theme).unwrap_or(AppTheme::Light))
    }
}
