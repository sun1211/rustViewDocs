//! L1: redact library.

mod log;
mod scrub;

pub use log::{ContextValue, LOG_CONTEXT_KEYS, Log, LogEntry, LogLevel, LogSink};
pub use scrub::{redact, redact_file_name};

use vd_contracts::{EngineError, ErrorDescription};

/// The message key shown for any error. Only a typed error has its own; the text of another one is never shown,
/// because it may hold a path.
#[must_use]
pub fn describe_error(error: &(dyn std::error::Error + 'static)) -> ErrorDescription {
    error
        .downcast_ref::<EngineError>()
        .map_or_else(|| ErrorDescription { key: "error.unknown".into(), params: Vec::new() }, EngineError::describe)
}
