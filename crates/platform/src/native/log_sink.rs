//! Log lines handed to `tracing` (§19 SD6). The composition root installs the subscriber that writes them.

use crate::{LogLevel, LogSink};

pub struct TracingLogSink {
    min_level: LogLevel,
}

impl Default for TracingLogSink {
    fn default() -> Self {
        // `$SRC`: debug lines are left out unless asked for
        Self::new(LogLevel::Info)
    }
}

impl TracingLogSink {
    /// Keeps lines of `min_level` and above.
    #[must_use]
    pub fn new(min_level: LogLevel) -> Self {
        Self { min_level }
    }

    /// Whether a line of `level` is kept.
    pub(super) fn keeps(&self, level: LogLevel) -> bool {
        level >= self.min_level
    }
}

impl LogSink for TracingLogSink {
    fn write(&self, level: LogLevel, line: &str) {
        // Filtered before anything is formatted
        if !self.keeps(level) {
            return;
        }
        // One event per line, under one target so a subscriber can pick them out
        match level {
            LogLevel::Debug => tracing::debug!(target: "viewdocs", "{line}"),
            LogLevel::Info => tracing::info!(target: "viewdocs", "{line}"),
            LogLevel::Warn => tracing::warn!(target: "viewdocs", "{line}"),
            LogLevel::Error => tracing::error!(target: "viewdocs", "{line}"),
        }
    }
}
