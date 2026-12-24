//! A theme a test chooses.

use std::sync::Mutex;

use vd_contracts::AppTheme;

use super::lock;
use crate::{Result, SystemTheme};

#[derive(Default)]
pub struct FakeSystemTheme {
    theme: Mutex<Option<AppTheme>>,
    reads: Mutex<usize>,
    is_motion_reduced: Mutex<bool>,
}

impl FakeSystemTheme {
    pub fn set(&self, theme: AppTheme) {
        *lock(&self.theme) = Some(theme);
    }

    pub fn reduce_motion(&self, is_reduced: bool) {
        *lock(&self.is_motion_reduced) = is_reduced;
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

    fn is_motion_reduced(&self) -> Result<bool> {
        Ok(*lock(&self.is_motion_reduced))
    }
}
