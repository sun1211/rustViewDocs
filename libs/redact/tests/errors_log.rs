//! Ported from `$SRC` packages/core/test/errors/errors-log.test.ts.

// Helpers outside #[test] functions unwrap too: a failing unwrap is a failing test
#![allow(clippy::unwrap_used)]

use std::sync::{Arc, Mutex};
use vd_contracts::{EngineError, ErrorParam};
use vd_redact::{ContextValue, Log, LogEntry, LogSink, describe_error, redact, redact_file_name};

#[test]
fn errors_are_message_keys_with_parameters_never_raw_text() {
    // [F-CORE-13]
    let limit = describe_error(&EngineError::Limit { limit: "maxFileBytes".into(), value: Some(10), max: Some(5) });
    assert_eq!(limit.key, "error.limit");
    assert_eq!(limit.params, [("limit", ErrorParam::Text("maxFileBytes".into())), ("max", ErrorParam::Number(5))]);
    assert_eq!(
        describe_error(&EngineError::UnsupportedFormat { format: "ppt".into(), legacy: true }).key,
        "error.legacy-format"
    );
    assert_eq!(describe_error(&EngineError::NeedsPassword).key, "error.needs-password");
    // An error that is not typed: its text holds a path and must not surface
    let other = describe_error(&std::io::Error::other("/Users/x/secret.docx failed"));
    assert_eq!((other.key.as_str(), other.params.len()), ("error.unknown", 0));
    assert_eq!(EngineError::Cancelled.kind(), "cancelled");
}

#[derive(Clone, Default)]
struct Collect(Arc<Mutex<Vec<LogEntry>>>);

impl LogSink for Collect {
    fn write(&self, entry: &LogEntry) {
        self.0.lock().unwrap().push(entry.clone());
    }
}

#[test]
fn logs_keep_allow_listed_context_and_redact_paths_urls_and_addresses() {
    // [F-CORE-14]
    let sink = Collect::default();
    let log = Log::new(vec![Box::new(sink.clone())], "test", || 0);
    // "title" is not on the allow-list
    let context = [
        ("docId", ContextValue::Text("d1".into())),
        ("bytes", ContextValue::Number(10.0)),
        ("title", ContextValue::Text("Secret plan".into())),
    ];
    log.info("opened /Users/ann/q3.docx from https://x.y/z by ann@x.y", &context);
    let entry = sink.0.lock().unwrap()[0].clone();
    assert_eq!(entry.message, "opened <path> from <url> by <email>");
    assert_eq!(entry.context, [("docId", ContextValue::Text("d1".into())), ("bytes", ContextValue::Number(10.0))]);
    assert_eq!(redact("C:\\Users\\a\\b.xlsx"), "<path>");
    assert_eq!(redact_file_name("Budget 2026.XLSX"), "<file>.xlsx");
}
