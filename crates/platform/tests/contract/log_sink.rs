//! `LogSink`: lines arrive in order with their level.

use std::fmt::Debug;
use std::sync::{Arc, Mutex};

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};
use vd_platform::fake::FakeLogSink;
use vd_platform::native::{FileLogSink, TracingLogSink};
use vd_platform::{LogLevel, LogSink};

use crate::TempDir;

type Lines = Arc<Mutex<Vec<(Level, String, String)>>>;

/// Keeps every event as (level, target, message).
struct Capture(Lines);

struct Message(String);

impl Visit for Message {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}

impl Subscriber for Capture {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, event: &Event<'_>) {
        let mut message = Message(String::new());
        event.record(&mut message);
        // The message field, level and target of one event
        let meta = event.metadata();
        self.0.lock().unwrap().push((*meta.level(), meta.target().to_owned(), message.0));
    }
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

fn write_one_of_each(sink: &dyn LogSink) {
    // Least severe first; braces must arrive as text
    sink.write(LogLevel::Debug, "d");
    sink.write(LogLevel::Info, "i {\"braces\": 1}");
    sink.write(LogLevel::Warn, "w");
    sink.write(LogLevel::Error, "e");
}

fn captured(sink: &dyn LogSink) -> Vec<(Level, String, String)> {
    let lines = Lines::default();
    // The subscriber holds for this thread only
    tracing::subscriber::with_default(Capture(lines.clone()), || write_one_of_each(sink));
    let lines = lines.lock().unwrap();
    lines.clone()
}

fn line(level: Level, message: &str) -> (Level, String, String) {
    (level, "viewdocs".into(), message.into())
}

#[test]
fn the_fake_keeps_every_line_with_its_level() {
    let sink = FakeLogSink::default();
    write_one_of_each(&sink);
    // The fake filters nothing
    let want = [
        (LogLevel::Debug, "d".to_owned()),
        (LogLevel::Info, "i {\"braces\": 1}".to_owned()),
        (LogLevel::Warn, "w".to_owned()),
        (LogLevel::Error, "e".to_owned()),
    ];
    // Order of writing
    assert_eq!(sink.lines(), want);
}

#[test]
fn the_tracing_sink_writes_info_and_above_by_default() {
    let want = [line(Level::INFO, "i {\"braces\": 1}"), line(Level::WARN, "w"), line(Level::ERROR, "e")];
    assert_eq!(captured(&TracingLogSink::default()), want);
    // The file sink passes the same lines on
    let dir = TempDir::new();
    assert_eq!(captured(&FileLogSink::new(dir.path().to_owned())), want);
}

#[test]
fn the_tracing_sink_keeps_the_level_it_was_given() {
    assert_eq!(captured(&TracingLogSink::new(LogLevel::Debug)).first(), Some(&line(Level::DEBUG, "d")));
    assert_eq!(captured(&TracingLogSink::new(LogLevel::Error)), [line(Level::ERROR, "e")]);
}
