//! Where log lines go (`$SRC` `node/log-sink.ts`).

/// Least severe first, so a sink can keep "this level and above".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

pub trait LogSink: Send + Sync {
    /// Writes one line that was already redacted and allow-listed (`vd-redact`, which this layer may not use).
    fn write(&self, level: LogLevel, line: &str);
}
