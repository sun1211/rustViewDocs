//! Keeps the lines.

use std::sync::Mutex;

use super::lock;
use crate::{LogLevel, LogSink};

#[derive(Default)]
pub struct FakeLogSink {
    lines: Mutex<Vec<(LogLevel, String)>>,
}

impl FakeLogSink {
    pub fn lines(&self) -> Vec<(LogLevel, String)> {
        todo!()
    }
}

impl LogSink for FakeLogSink {
    fn write(&self, level: LogLevel, line: &str) {
        todo!()
    }
}
