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
        todo!()
    }

    pub fn reads(&self) -> usize {
        todo!()
    }
}

impl SystemTheme for FakeSystemTheme {
    fn theme(&self) -> Result<AppTheme> {
        todo!()
    }
}
