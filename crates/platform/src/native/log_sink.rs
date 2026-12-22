//! Log lines handed to `tracing` (§19 SD6). The composition root installs the subscriber that writes them.

use crate::{LogLevel, LogSink};

pub struct TracingLogSink {
    min_level: LogLevel,
}

impl Default for TracingLogSink {
    fn default() -> Self {
        todo!()
    }
}

impl TracingLogSink {
    /// Keeps lines of `min_level` and above.
    #[must_use]
    pub fn new(min_level: LogLevel) -> Self {
        todo!()
    }
}

impl LogSink for TracingLogSink {
    fn write(&self, level: LogLevel, line: &str) {
        todo!()
    }
}
