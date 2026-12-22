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
        lock(&self.lines).clone()
    }
}

impl LogSink for FakeLogSink {
    fn write(&self, level: LogLevel, line: &str) {
        lock(&self.lines).push((level, line.to_owned()));
    }
}
