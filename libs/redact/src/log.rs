//! The log facade (`$SRC` `log/log.ts`): a message and a flat context with allow-listed keys. It has no global
//! state; services are handed a `Log`.

use crate::redact;

/// Context keys that may be logged; anything else (names, text, queries, URLs) is dropped.
pub const LOG_CONTEXT_KEYS: &[&str] = &[
    "docId",
    "kind",
    "step",
    "ms",
    "bytes",
    "pages",
    "slides",
    "sheets",
    "width",
    "height",
    "errorKind",
    "platform",
    "appVersion",
    "engineApiVersion",
    "format",
    "count",
    "scale",
];

#[derive(Clone, Debug, PartialEq)]
pub enum ContextValue {
    Text(String),
    Number(f64),
    Flag(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
    pub level: LogLevel,
    pub scope: String,
    pub message: String,
    pub context: Vec<(&'static str, ContextValue)>,
    /// Milliseconds from the clock the log was given.
    pub time: u64,
}

pub trait LogSink: Send + Sync {
    fn write(&self, entry: &LogEntry);
}

/// A log writing to its sinks; `default()` discards everything.
pub struct Log {
    sinks: Vec<Box<dyn LogSink>>,
    scope: String,
    now: fn() -> u64,
}

impl Default for Log {
    fn default() -> Self {
        Self::new(Vec::new(), "", || 0)
    }
}

impl Log {
    #[must_use]
    pub fn new(sinks: Vec<Box<dyn LogSink>>, scope: &str, now: fn() -> u64) -> Self {
        Self { sinks, scope: scope.to_owned(), now }
    }

    pub fn write(&self, level: LogLevel, message: &str, context: &[(&str, ContextValue)]) {
        // Only allow-listed keys pass, and their text is redacted like the message
        let context = context
            .iter()
            .filter_map(|(key, value)| {
                let key = LOG_CONTEXT_KEYS.iter().copied().find(|k| k == key)?;
                let value = match value {
                    ContextValue::Text(t) => ContextValue::Text(redact(t)),
                    other => other.clone(),
                };
                Some((key, value))
            })
            .collect();
        // The message is redacted before any sink sees it
        let entry =
            LogEntry { level, scope: self.scope.clone(), message: redact(message), context, time: (self.now)() };
        // Every sink gets the same clean entry
        for sink in &self.sinks {
            sink.write(&entry);
        }
    }

    pub fn debug(&self, message: &str, context: &[(&str, ContextValue)]) {
        self.write(LogLevel::Debug, message, context);
    }

    pub fn info(&self, message: &str, context: &[(&str, ContextValue)]) {
        self.write(LogLevel::Info, message, context);
    }

    pub fn warn(&self, message: &str, context: &[(&str, ContextValue)]) {
        self.write(LogLevel::Warn, message, context);
    }

    pub fn error(&self, message: &str, context: &[(&str, ContextValue)]) {
        self.write(LogLevel::Error, message, context);
    }
}
