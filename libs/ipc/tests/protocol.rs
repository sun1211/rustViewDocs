//! The protocol over real pipes: a served fake engine on one end, a `Connection` or raw frames on the other.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use std::io::{PipeReader, PipeWriter, Write, pipe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use vd_contracts::{
    AreaRenderRequest, CancelToken, CivilDateTime, DrawItem, Drawing, ENGINE_API_VERSION, EngineDocument, EngineError,
    FindHit, FindOptions, FontFile, FontStyle, MediaItem, MediaKind, PageRenderRequest, PointPt, Pos, RectCss, RectPt,
    Secret, SheetChart, SheetGeometry, SheetImage, SheetObjects, SheetPicture, ShowStartOptions, SlideRenderRequest,
};
use vd_formats::{LimitsProfile, limits_for};
use vd_ipc::{
    Answer, Blob, Call, CallTimes, Connection, EngineStats, Frame, FrameKind, MAX_FRAME_BYTES, MAX_IN_FLIGHT,
    MAX_INDEX, MAX_TEXT, OpenRequest, Opened, PROTOCOL_VERSION, Request, WireError, WireFont, WirePassword,
    decode_answer, encode, read_frame, serve, validate, write_frame,
};
use vd_test_support::documents::{FakePaged, FakeSheet};
use vd_test_support::kernel::FakeEngine;

/// Longer than anything here takes; reached only when something hangs.
const WAIT: Duration = Duration::from_secs(20);

/// The app's ends of the pipes to a served engine, and the word that its service has ended.
struct Served {
    from_engine: PipeReader,
    to_engine: PipeWriter,
    ended: Receiver<()>,
}

fn served(engine: Arc<FakeEngine>) -> Served {
    // The two pipes a child process has
    let (engine_in, to_engine) = pipe().unwrap();
    let (from_engine, engine_out) = pipe().unwrap();
    let (tell, ended) = channel();
    std::thread::spawn(move || {
        // Numbers that can only come from here
        let stats = || EngineStats { documents: 0, picture_bytes: 7, media_bytes: 9 };
        serve(&*engine, &stats, engine_in, engine_out, move || tell.send(()).unwrap_or_default());
    });
    Served { from_engine, to_engine, ended }
}

fn connected(engine: Arc<FakeEngine>) -> Connection {
    let Served { from_engine, to_engine, .. } = served(engine);
    Connection::new(Box::new(from_engine), Box::new(to_engine), CallTimes::default(), Box::new(|| {}))
}

/// An engine that opens `document` for every file.
fn opening(document: FakePaged) -> Arc<FakeEngine> {
    Arc::new(FakeEngine::default().with_open(move |_, _| Ok(document.open())))
}

fn open_request(name: &str, max_open_millis: u64) -> Request {
    let mut limits = limits_for(LimitsProfile::Desktop);
    limits.max_open_millis = max_open_millis;
    // Any date and bytes: the fakes do not read them
    let today = CivilDateTime { year: 2024, month: 1, day: 15, hour: 12, minute: 0, second: 0 };
    let bytes = Blob(b"bytes".as_slice().into());
    Request::Open(Box::new(OpenRequest { name: name.into(), bytes, password: None, limits, today }))
}

fn call(connection: &Connection, request: Request) -> Result<Answer, EngineError> {
    connection.call(request, None, &CancelToken::default())
}

fn open(connection: &Connection, name: &str) -> Opened {
    // Opening is no part of what these tests check
    match call(connection, open_request(name, 60_000)).unwrap() {
        Answer::Opened(opened) => *opened,
        other => panic!("{other:?}"),
    }
}

fn render(doc: u32, page: u32) -> Request {
    Request::Call { doc, call: Call::Render(PageRenderRequest { page, scale: 1.0 }) }
}

fn find(doc: u32, query: &str) -> Request {
    Request::Call { doc, call: Call::Find { query: query.into(), options: FindOptions::default() } }
}

/// Polls until `ready`; fails loudly instead of letting an assertion see a half-finished state.
fn until(ready: impl Fn() -> bool) {
    // Bounded, so a hang is a failure
    let end = Instant::now() + WAIT;
    while !ready() {
        assert!(Instant::now() < end, "timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Sends a request frame with any JSON as its body.
fn send_json(out: &mut PipeWriter, id: u32, body: &Value) {
    let json = serde_json::to_vec(body).unwrap();
    write_frame(out, FrameKind::Request, id, &[&(json.len() as u32).to_le_bytes(), &json]).unwrap();
}

fn send(out: &mut PipeWriter, id: u32, request: Request) {
    write_frame(out, FrameKind::Request, id, &encode(request).unwrap().parts()).unwrap();
}

/// The next answer frame.
fn receive(input: &mut PipeReader) -> (u32, Result<Answer, EngineError>) {
    let Frame { kind, id, body } = read_frame(input).unwrap();
    assert_eq!(kind, FrameKind::Response);
    (id, decode_answer(&body))
}

fn arguments() -> EngineError {
    EngineError::Validation { field: "arguments".into() }
}

/// A `find` or `render` script that waits for its cancel and says so.
fn until_cancelled(started: Sender<()>, stopped: Arc<AtomicBool>) -> impl Fn(&CancelToken) -> Result<(), EngineError> {
    // Says that it runs, waits, says that it stopped
    move |cancel| {
        started.send(()).unwrap_or_default();
        until(|| cancel.is_cancelled());
        stopped.store(true, Ordering::SeqCst);
        Err(EngineError::Cancelled)
    }
}

// Ported: $SRC packages/protocol/test/protocol.test.ts "[F-PROTO-01] calls the viewer across the transport and moves bitmaps as typed arrays"
#[test]
fn f_proto_01_calls_the_engine_and_moves_pixels_beside_the_json() {
    let connection = connected(opening(FakePaged::word(3)));
    let opened = open(&connection, "a.docx");
    assert_eq!(opened.info.source_format, "docx");
    let Answer::Bitmap { width, height, rgba } = call(&connection, render(opened.doc, 0)).unwrap() else {
        panic!("no bitmap")
    };
    assert_eq!((width, height), (612, 792));
    // Every pixel arrived, and arrived as it was
    assert_eq!(rgba.0.len(), 612 * 792 * 4);
    assert!(rgba.0.iter().all(|byte| *byte == 255));
    // A call without pixels
    let Answer::Pages(pages) = call(&connection, Request::Call { doc: opened.doc, call: Call::Pages }).unwrap() else {
        panic!("no pages")
    };
    assert_eq!(pages.len(), 3);
}

// Ported: $SRC packages/protocol/test/protocol.test.ts "[F-PROTO-02] refuses bad arguments, unknown methods and malformed frames before core runs"
#[test]
fn f_proto_02_refuses_bad_arguments_and_unknown_requests_before_the_engine_runs() {
    let document = FakePaged::word(3);
    let recorded = document.recorded.clone();
    let Served { mut from_engine, mut to_engine, .. } = served(opening(document));
    send(&mut to_engine, 1, open_request("a.docx", 60_000));
    assert!(receive(&mut from_engine).1.is_ok());
    let render =
        |page: Value, scale: Value| json!({"Call": {"doc": 1, "call": {"Render": {"page": page, "scale": scale}}}});
    // Wrong types, a negative index, unknown requests, no request at all
    let malformed = [
        render(json!("zero"), json!(1.0)),
        render(json!(-1), json!(1.0)),
        json!({"Nope": {}}),
        json!("constructor"),
        json!({"Call": {"doc": 1, "call": "__proto__"}}),
        json!(null),
    ];
    for (id, body) in (10..).zip(&malformed) {
        send_json(&mut to_engine, id, body);
        let refused = EngineError::Validation { field: "request".into() };
        assert_eq!(receive(&mut from_engine), (id, Err(refused)), "{body}");
    }
    // Right types, values out of range
    for (id, body) in (20..).zip([
        render(json!(2_000_001), json!(1.0)),
        render(json!(0), json!(0.0)),
        render(json!(0), json!(-1.0)),
        render(json!(0), json!(64.5)),
    ]) {
        send_json(&mut to_engine, id, &body);
        assert_eq!(receive(&mut from_engine), (id, Err(arguments())), "{body}");
    }
    // None of them reached the document
    assert_eq!(recorded.rendered(), Vec::<u32>::new());
    // The largest values that are allowed reach the document, which knows no such page
    send_json(&mut to_engine, 30, &render(json!(2_000_000), json!(64.0)));
    assert_eq!(receive(&mut from_engine), (30, Err(EngineError::NotFound { what: "page".into() })));
}

#[test]
fn a_body_that_does_not_add_up_is_refused() {
    let Served { mut from_engine, mut to_engine, .. } = served(opening(FakePaged::word(1)));
    let good = encode(open_request("a.docx", 60_000)).unwrap().parts().concat();
    let refused = EngineError::Validation { field: "request".into() };
    // Cut anywhere, or with a byte too many
    let longer = [good.clone(), vec![0]].concat();
    for body in [&good[..0], &good[..3], &good[..10], &good[..good.len() - 1], &longer] {
        write_frame(&mut to_engine, FrameKind::Request, 5, &[body]).unwrap();
        assert_eq!(receive(&mut from_engine), (5, Err(refused.clone())), "{} bytes", body.len());
    }
    // The service is still there
    write_frame(&mut to_engine, FrameKind::Request, 6, &[&good]).unwrap();
    assert!(receive(&mut from_engine).1.is_ok());
}

// Ported: $SRC packages/protocol/test/protocol.test.ts "[F-PROTO-03] cancels a running call when the caller aborts"
#[test]
fn f_proto_03_cancels_a_running_call_when_the_caller_gives_up() {
    let (started, running) = channel();
    let stopped = Arc::new(AtomicBool::new(false));
    let script = until_cancelled(started, stopped.clone());
    let connection = connected(opening(FakePaged::word(1).on_render(move |_, cancel| script(cancel))));
    let doc = open(&connection, "a.docx").doc;
    let cancel = CancelToken::default();
    std::thread::scope(|scope| {
        let call = scope.spawn(|| connection.call(render(doc, 0), None, &cancel));
        running.recv_timeout(WAIT).unwrap();
        cancel.cancel();
        // The caller learns at once; the engine is told to stop
        assert_eq!(call.join().unwrap(), Err(EngineError::Cancelled));
    });
    until(|| stopped.load(Ordering::SeqCst));
    // A token that is already cancelled never reaches the engine
    assert_eq!(connection.call(render(doc, 0), None, &cancel), Err(EngineError::Cancelled));
    // The engine answers the next request, and was not asked to render in between
    assert!(call(&connection, Request::Stats).is_ok());
    assert!(running.try_recv().is_err());
}

/// The app's side against a hand-written engine: `script` gets each request id and the engine's output.
fn scripted(
    times: CallTimes,
    script: impl Fn(u32, &mut PipeWriter) + Send + 'static,
) -> (Arc<Connection>, Arc<AtomicUsize>) {
    let (mut engine_in, to_engine) = pipe().unwrap();
    let (from_engine, mut engine_out) = pipe().unwrap();
    // Reads until the app closes its end; cancels are left out
    std::thread::spawn(move || {
        while let Ok(frame) = read_frame(&mut engine_in) {
            if frame.kind == FrameKind::Request {
                script(frame.id, &mut engine_out);
            }
        }
    });
    // Counted, because a second kill would be a fault as well
    let kills = Arc::new(AtomicUsize::new(0));
    let killed = kills.clone();
    let kill = Box::new(move || {
        killed.fetch_add(1, Ordering::SeqCst);
    });
    (Arc::new(Connection::new(Box::new(from_engine), Box::new(to_engine), times, kill)), kills)
}

fn answer(out: &mut PipeWriter, id: u32, answer: Answer) {
    let body = encode(Ok::<_, vd_ipc::WireError>(answer)).unwrap();
    write_frame(out, FrameKind::Response, id, &body.parts()).unwrap();
}

// Ported: $SRC packages/protocol/test/protocol.test.ts "[F-PROTO-04] pushes snapshots and ignores one older than a snapshot already seen"
// The engine pushes no snapshots; the same rule holds for its answers: one that is late or unknown changes nothing
#[test]
fn f_proto_04_ignores_an_answer_that_nobody_waits_for() {
    let (connection, kills) = scripted(CallTimes::default(), |id, out| {
        answer(out, id + 1, Answer::Text("not asked yet".into()));
        answer(out, id, Answer::Text(format!("answer {id}")));
        // The old answer again, with another text
        answer(out, id, Answer::Text("too late".into()));
    });
    // Each call gets its own answer, and the engine is not ended for the others
    for id in 1..=3 {
        assert_eq!(call(&connection, Request::Stats), Ok(Answer::Text(format!("answer {id}"))));
    }
    assert_eq!(kills.load(Ordering::SeqCst), 0);
}

// Ported: $SRC packages/protocol/test/protocol.test.ts "[F-PROTO-05] rebuilds typed errors without leaking messages"
#[test]
fn f_proto_05_errors_arrive_typed_and_a_panic_says_nothing_of_the_document() {
    let failing = FakePaged::word(3).on_render(|page, _| match page {
        0 => Err(EngineError::Limit { limit: "maxPartBytes".into(), value: Some(9), max: Some(8) }),
        1 => panic!("secret path /Users/someone/file.docx"),
        _ => Ok(()),
    });
    let recorded = failing.recorded.clone();
    let connection = connected(opening(failing));
    let (first, second) = (open(&connection, "a.docx").doc, open(&connection, "b.docx").doc);
    // A typed error keeps its fields
    let limit = EngineError::Limit { limit: "maxPartBytes".into(), value: Some(9), max: Some(8) };
    assert_eq!(call(&connection, render(first, 0)), Err(limit));
    // A bug in a reader is an engine error without its message
    let Err(EngineError::Engine { message }) = call(&connection, render(first, 1)) else {
        panic!("not an engine error")
    };
    assert!(!message.contains("secret"), "{message}");
    // It costs its own document only
    assert_eq!(call(&connection, render(first, 2)), Err(EngineError::NotFound { what: "document".into() }));
    assert_eq!(recorded.closed(), 1);
    assert!(call(&connection, render(second, 2)).is_ok());
}

// Ported: $SRC packages/protocol/test/protocol.test.ts "[F-PROTO-08] the client's method list and the host's method table name the same calls, and dismissChange reaches the viewer"
// Both sides share one enum here, so no list can drift; what is left is that a call of another kind is refused
#[test]
fn f_proto_08_every_request_reaches_the_engine_and_a_call_of_another_kind_is_refused() {
    let engine = Arc::new(FakeEngine::default().with_open(|request, _| match request.name.as_str() {
        "a.xlsx" => Ok(FakeSheet::default().open()),
        _ => Ok(FakePaged::pdf(2).open()),
    }));
    let connection = connected(engine.clone());
    // The versions must agree
    let hello = call(&connection, Request::Hello { version: PROTOCOL_VERSION }).unwrap();
    assert!(
        matches!(hello, Answer::Hello { version: PROTOCOL_VERSION, api_version, .. } if api_version == ENGINE_API_VERSION)
    );
    let version = EngineError::Validation { field: "version".into() };
    assert_eq!(call(&connection, Request::Hello { version: PROTOCOL_VERSION + 1 }), Err(version));
    // The engine's own numbers, and the documents the host counts
    let (pdf, sheet) = (open(&connection, "a.pdf").doc, open(&connection, "a.xlsx").doc);
    let stats = |documents| Ok(Answer::Stats(EngineStats { documents, picture_bytes: 7, media_bytes: 9 }));
    assert_eq!(call(&connection, Request::Stats), stats(2));
    assert_eq!(
        call(&connection, Request::Detect { head: Blob::default(), name: "x".into() }),
        Ok(Answer::Detection(None))
    );
    // A page of a workbook, a sheet or a show of a PDF
    let kind = EngineError::Validation { field: "kind".into() };
    assert_eq!(call(&connection, render(sheet, 0)), Err(kind.clone()));
    for call_of_a_sheet in [Call::Styles, Call::Recalc { sheet: None }, Call::ShowNext] {
        assert_eq!(call(&connection, Request::Call { doc: pdf, call: call_of_a_sheet }), Err(kind.clone()));
    }
    // Closing twice is harmless
    for _ in 0..2 {
        assert_eq!(call(&connection, Request::Close { doc: pdf }), Ok(Answer::Done));
    }
    assert_eq!(call(&connection, Request::Stats), stats(1));
    assert_eq!(engine.opened(), ["a.pdf", "a.xlsx"]);
}

// Ported: $SRC packages/protocol/test/protocol.test.ts "[F-PROTO-06] disposing rejects pending calls and aborts what the host still runs"
#[test]
fn f_proto_06_closing_fails_pending_calls_and_stops_what_the_engine_still_runs() {
    let (started, running) = channel();
    let stopped = Arc::new(AtomicBool::new(false));
    let script = until_cancelled(started, stopped.clone());
    let Served { from_engine, to_engine, ended } =
        served(opening(FakePaged::word(1).on_render(move |_, cancel| script(cancel))));
    let times = CallTimes::default();
    let connection = Connection::new(Box::new(from_engine), Box::new(to_engine), times, Box::new(|| {}));
    let doc = open(&connection, "a.docx").doc;
    std::thread::scope(|scope| {
        let pending = scope.spawn(|| call(&connection, render(doc, 0)));
        running.recv_timeout(WAIT).unwrap();
        // Closed while the render still runs
        assert!(!connection.is_closed());
        connection.close();
        assert!(matches!(pending.join().unwrap(), Err(EngineError::Engine { .. })));
    });
    // The end of its input ends the service, also while a call runs
    ended.recv_timeout(WAIT).unwrap();
    until(|| stopped.load(Ordering::SeqCst));
    // A later call is told the same, and not kept waiting
    assert!(connection.is_closed());
    assert!(matches!(call(&connection, Request::Stats), Err(EngineError::Engine { .. })));
}

/// Renders of a document whose first render waits until the test lets it go.
struct Held {
    served: Served,
    release: Arc<AtomicBool>,
    rendered: vd_test_support::documents::Recorded,
}

fn held() -> Held {
    let release = Arc::new(AtomicBool::new(false));
    let go = release.clone();
    let document = FakePaged::word(500).on_render(move |page, _| {
        // Like a real page render: it does not look at its token
        if page == 0 {
            until(|| go.load(Ordering::SeqCst));
        }
        Ok(())
    });
    let rendered = document.recorded.clone();
    let mut served = served(opening(document));
    // Open already, so every test starts at its renders
    send(&mut served.to_engine, 0, open_request("a.docx", 60_000));
    assert!(receive(&mut served.from_engine).1.is_ok());
    Held { served, release, rendered }
}

// Ported: $SRC packages/protocol/test/protocol.test.ts "[F-PROTO-07] bounds the number of requests in flight"
#[test]
fn f_proto_07_bounds_the_number_of_requests_in_flight() {
    let Held { mut served, release, rendered } = held();
    send(&mut served.to_engine, 1, render(1, 0));
    until(|| rendered.rendered() == [0]);
    // The running one counts: the limit is reached with one request less in the queue
    let last = MAX_IN_FLIGHT as u32;
    for id in 2..=last + 20 {
        send(&mut served.to_engine, id, Request::Stats);
    }
    // Exactly the 20 over the limit are refused, at once
    let busy = EngineError::Validation { field: "busy".into() };
    for id in last + 1..=last + 20 {
        assert_eq!(receive(&mut served.from_engine), (id, Err(busy.clone())));
    }
    release.store(true, Ordering::SeqCst);
    // The others are answered in order
    for id in 1..=last {
        let (answered, result) = receive(&mut served.from_engine);
        assert_eq!((answered, result.is_ok()), (id, true));
    }
}

// Ported: $SRC packages/protocol/test/protocol.test.ts "[F-SEARCH-15] carries hybrid search across the transport: prepare, search, suggest and the snapshot's index state"
// Indexing runs in the app now; what crosses is `find` and the text runs it reads
#[test]
fn f_search_15_a_search_crosses_with_its_options_and_comes_back_as_hits() {
    let pages = vec![vec!["The invoice is due monthly".into()], vec!["Late fee applies, late fee".into()]];
    let connection = connected(opening(FakePaged::scripted_word(pages)));
    let doc = open(&connection, "lease.docx").doc;
    let Ok(Answer::Hits(hits)) = call(&connection, find(doc, "late fee")) else { panic!("no hits") };
    let found: Vec<_> = hits
        .iter()
        .map(|hit| match hit {
            FindHit::Paged { index, text, .. } => (*index, text.as_str()),
            FindHit::Cell { .. } => panic!("a cell in a text"),
        })
        .collect();
    assert_eq!(found, [(1, "Late fee"), (1, "late fee")]);
    // The options arrive: one result only, and exact case
    let options = FindOptions { match_case: true, max_results: Some(1), ..FindOptions::default() };
    let exact = Request::Call { doc, call: Call::Find { query: "late fee".into(), options } };
    let Ok(Answer::Hits(hits)) = call(&connection, exact) else { panic!("no hits") };
    assert!(matches!(&hits[..], [FindHit::Paged { text, .. }] if text == "late fee"));
    // The indexer reads the text runs
    let Ok(Answer::Runs(runs)) = call(&connection, Request::Call { doc, call: Call::TextRuns { page: 0 } }) else {
        panic!("no runs")
    };
    assert_eq!(runs[0].text, "The invoice is due monthly");
    // A cancelled search is cancelled like any other call
    let cancel = CancelToken::default();
    cancel.cancel();
    assert_eq!(connection.call(find(doc, "invoice"), None, &cancel), Err(EngineError::Cancelled));
}

// Ported: $SRC packages/protocol/test/protocol.test.ts "[F-SEARCH-15] refuses malformed search arguments before core runs, and the version marks the new methods"
#[test]
fn f_search_15_refuses_malformed_searches_before_the_engine_runs() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let document = FakePaged::word(1).on_find(move |_, _| {
        counted.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    let connection = connected(opening(document));
    let doc = open(&connection, "a.docx").doc;
    // One search with its two arguments that have limits
    let search = |query: String, max_results| {
        let options = FindOptions { max_results, ..FindOptions::default() };
        call(&connection, Request::Call { doc, call: Call::Find { query, options } })
    };
    // An over-long query, silly sizes; an emoji counts as two, as in JavaScript
    assert_eq!(search("y".repeat(MAX_TEXT + 1), None), Err(arguments()));
    assert_eq!(search("😀".repeat(MAX_TEXT / 2 + 1), None), Err(arguments()));
    assert_eq!(search("x".into(), Some(0)), Err(arguments()));
    assert_eq!(search("x".into(), Some(100_001)), Err(arguments()));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    // Up to the limits it does reach the engine
    assert!(search("y".repeat(MAX_TEXT), Some(1)).is_ok());
    assert!(search("x".into(), Some(100_000)).is_ok());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

// Ported: $SRC packages/protocol/test/protocol.test.ts "[F-PROTO-09] releaseMemory crosses the transport with a level of two words, and anything else is refused before core runs"
// The engine has one kind of cache; the two levels are the app's (`engine.releaseMemory`)
#[test]
fn f_proto_09_release_memory_reaches_the_engine_and_anything_else_is_refused() {
    let engine = opening(FakePaged::word(1));
    let Served { mut from_engine, mut to_engine, .. } = served(engine.clone());
    // Both levels of the app are this request
    for id in 1..=2 {
        send(&mut to_engine, id, Request::ReleaseMemory);
        assert_eq!(receive(&mut from_engine), (id, Ok(Answer::Done)));
    }
    assert_eq!(engine.released(), 2);
    // An argument it does not have, a list, a number
    for (id, body) in (900..).zip([json!({"ReleaseMemory": "everything"}), json!(["ReleaseMemory"]), json!(7)]) {
        send_json(&mut to_engine, id, &body);
        assert!(matches!(receive(&mut from_engine), (got, Err(EngineError::Validation { .. })) if got == id), "{body}");
    }
    assert_eq!(engine.released(), 2);
}

// Ported: $SRC packages/protocol/test/protocol.test.ts "[F-PERF-18] requests cancelled before they start never reach the viewer, each still gets exactly one answer, and the rest keep their order"
#[test]
fn f_perf_18_requests_cancelled_before_they_start_never_reach_the_engine() {
    let Held { mut served, release, rendered } = held();
    for id in 1..=5 {
        send(&mut served.to_engine, id, render(1, id - 1));
    }
    for id in [2, 4] {
        write_frame(&mut served.to_engine, FrameKind::Cancel, id, &[]).unwrap();
        // Answered while the first render still runs
        assert_eq!(receive(&mut served.from_engine), (id, Err(EngineError::Cancelled)));
    }
    // The others run in the order they came
    release.store(true, Ordering::SeqCst);
    for id in [1, 3, 5] {
        let (answered, result) = receive(&mut served.from_engine);
        assert_eq!((answered, result.is_ok()), (id, true));
    }
    assert_eq!(rendered.rendered(), [0, 2, 4]);
    // Exactly one answer each: the next frame belongs to the next request
    send(&mut served.to_engine, 6, Request::Stats);
    assert_eq!(receive(&mut served.from_engine).0, 6);
}

// Ported: $SRC packages/protocol/test/protocol.test.ts "[F-PERF-18] a cancel of a request that is running still aborts it, and the in-flight limit counts waiting requests too"
// Its second half is `f_proto_07`, which counts the running and the waiting ones
#[test]
fn f_perf_18_a_cancel_of_a_running_request_stops_it_with_one_answer() {
    let (started, running) = channel();
    // The test looks at the token itself: the call notices a cancel only a moment later
    let document = FakePaged::word(1).on_render(move |_, cancel| {
        started.send(cancel.clone()).unwrap();
        until(|| cancel.is_cancelled());
        Err(EngineError::Cancelled)
    });
    let Served { mut from_engine, mut to_engine, .. } = served(opening(document));
    send(&mut to_engine, 1, open_request("a.docx", 60_000));
    assert!(receive(&mut from_engine).1.is_ok());
    send(&mut to_engine, 2, render(1, 0));
    let token = running.recv_timeout(WAIT).unwrap();
    // A cancel of another request leaves it alone
    write_frame(&mut to_engine, FrameKind::Cancel, 99, &[]).unwrap();
    // Frames are read in order: this answer proves that the cancel before it was read
    send(&mut to_engine, 50, Request::Stats);
    write_frame(&mut to_engine, FrameKind::Cancel, 50, &[]).unwrap();
    assert_eq!(receive(&mut from_engine), (50, Err(EngineError::Cancelled)));
    assert!(!token.is_cancelled());
    write_frame(&mut to_engine, FrameKind::Cancel, 2, &[]).unwrap();
    assert_eq!(receive(&mut from_engine), (2, Err(EngineError::Cancelled)));
    // Cancelling it again after its answer brings no second one
    write_frame(&mut to_engine, FrameKind::Cancel, 2, &[]).unwrap();
    send(&mut to_engine, 3, Request::Stats);
    assert_eq!(receive(&mut from_engine).0, 3);
}

// Ported: $SRC packages/protocol/test/protocol.test.ts "[F-PERF-17] the host is told how many foreground requests are pending: search and opening calls do not count, and it returns to zero after answers, errors, cancels and teardown"
// The app counts its own calls: those to an open document, not opening one
#[test]
fn f_perf_17_counts_the_calls_somebody_waits_for() {
    let go = Arc::new(AtomicUsize::new(0));
    let gate = go.clone();
    // Each request waits for one more permission of the test
    let turn = Arc::new(AtomicUsize::new(0));
    let arrived = turn.clone();
    let (connection, _) = scripted(CallTimes::default(), move |id, out| {
        let mine = turn.fetch_add(1, Ordering::SeqCst);
        until(|| gate.load(Ordering::SeqCst) > mine);
        answer(out, id, Answer::Done);
    });
    let cancel = CancelToken::default();
    std::thread::scope(|scope| {
        assert_eq!(connection.foreground(), 0);
        let opening = scope.spawn(|| call(&connection, open_request("a.docx", 60_000)));
        until(|| arrived.load(Ordering::SeqCst) == 1);
        assert_eq!(connection.foreground(), 0, "opening waits for a file, not for the reader");
        let first = scope.spawn(|| call(&connection, render(1, 0)));
        until(|| connection.foreground() == 1);
        let second = scope.spawn(|| connection.call(render(1, 1), None, &cancel));
        until(|| connection.foreground() == 2);
        // A cancelled call is not waited for
        cancel.cancel();
        assert_eq!(second.join().unwrap(), Err(EngineError::Cancelled));
        assert_eq!(connection.foreground(), 1);
        // Nor is an answered one
        go.store(2, Ordering::SeqCst);
        assert!(opening.join().unwrap().is_ok() && first.join().unwrap().is_ok());
        assert_eq!(connection.foreground(), 0);
        // Teardown with work still pending reports zero
        let third = scope.spawn(|| call(&connection, render(1, 2)));
        until(|| connection.foreground() == 1);
        connection.close();
        assert_eq!(connection.foreground(), 0);
        assert!(third.join().unwrap().is_err());
        go.store(9, Ordering::SeqCst);
    });
}

#[test]
fn a_call_past_its_deadline_is_a_timeout_and_the_document_stays() {
    // The first search never ends by itself, the second ends too late but without an error, the third is quick
    let turn = AtomicUsize::new(0);
    let document = FakePaged::word(1).on_find(move |_, cancel| match turn.fetch_add(1, Ordering::SeqCst) {
        0 => {
            until(|| cancel.is_cancelled());
            Err(EngineError::Cancelled)
        }
        1 => {
            until(|| cancel.is_cancelled());
            Ok(())
        }
        _ => Ok(()),
    });
    let connection = connected(opening(document));
    let Ok(Answer::Opened(opened)) = call(&connection, open_request("a.docx", 60)) else { panic!("not opened") };
    let timeout = Err(EngineError::Timeout { operation: "find".into() });
    let limit = Some(Duration::from_millis(60));
    let start = Instant::now();
    // Too late is too late, also with a result
    assert_eq!(connection.call(find(opened.doc, "page"), limit, &CancelToken::default()), timeout);
    assert!(start.elapsed() >= Duration::from_millis(60), "not before its time");
    assert_eq!(connection.call(find(opened.doc, "page"), limit, &CancelToken::default()), timeout);
    // The engine kept its deadline, so nothing was ended
    assert!(matches!(call(&connection, find(opened.doc, "page")), Ok(Answer::Hits(hits)) if hits.len() == 1));
}

#[test]
fn an_open_past_its_deadline_leaves_no_document() {
    let document = FakePaged::word(1);
    let recorded = document.recorded.clone();
    // It opens although its time is up
    let (started, running) = channel();
    let engine = FakeEngine::default().with_open(move |_, cancel| {
        started.send(()).unwrap_or_default();
        until(|| cancel.is_cancelled());
        Ok(document.open())
    });
    let connection = connected(Arc::new(engine));
    let timeout = Err(EngineError::Timeout { operation: "open".into() });
    assert_eq!(call(&connection, open_request("a.docx", 40)), timeout);
    // The document it opened all the same is closed again
    assert_eq!(recorded.closed(), 1);
    running.recv_timeout(WAIT).unwrap();
    // The app gives up on another one
    let cancel = CancelToken::default();
    std::thread::scope(|scope| {
        let call = scope.spawn(|| connection.call(open_request("b.docx", 60_000), None, &cancel));
        running.recv_timeout(WAIT).unwrap();
        cancel.cancel();
        assert_eq!(call.join().unwrap(), Err(EngineError::Cancelled));
    });
    until(|| recorded.closed() == 2);
}

#[test]
fn a_document_that_opened_just_as_its_caller_left_is_closed() {
    // The answer is sent although the app has given up already
    let (seen, requests) = channel();
    let (arrived, open_arrived) = channel();
    let go = Arc::new(AtomicBool::new(false));
    let gate = go.clone();
    let (mut engine_in, to_engine) = pipe().unwrap();
    let (from_engine, mut engine_out) = pipe().unwrap();
    std::thread::spawn(move || {
        // The open has arrived; its answer waits for the test
        let id = read_frame(&mut engine_in).unwrap().id;
        arrived.send(()).unwrap();
        until(|| gate.load(Ordering::SeqCst));
        let info = serde_json::from_value(json!({"kind": "word", "sourceFormat": "txt", "encrypted": false})).unwrap();
        let shape = vd_ipc::Shape::Paged { pages: Vec::new() };
        answer(&mut engine_out, id, Answer::Opened(Box::new(Opened { doc: 77, info, shape })));
        // What the app sends from now on
        while let Ok(frame) = read_frame(&mut engine_in) {
            if frame.kind == FrameKind::Request {
                seen.send(vd_ipc::decode_request(frame.body)).unwrap();
            }
        }
    });
    let times = CallTimes::default();
    let connection = Connection::new(Box::new(from_engine), Box::new(to_engine), times, Box::new(|| {}));
    let cancel = CancelToken::default();
    std::thread::scope(|scope| {
        let call = scope.spawn(|| connection.call(open_request("a.txt", 60_000), None, &cancel));
        open_arrived.recv_timeout(WAIT).unwrap();
        cancel.cancel();
        assert_eq!(call.join().unwrap(), Err(EngineError::Cancelled));
    });
    // Now the answer comes, and nobody is there
    go.store(true, Ordering::SeqCst);
    let request = requests.recv_timeout(WAIT).unwrap();
    assert!(matches!(request, Some(Request::Close { doc: 77 })));
}

fn short_times() -> CallTimes {
    CallTimes { grace: Duration::from_millis(100), other: Duration::from_millis(400) }
}

#[test]
fn an_engine_that_ignores_a_deadline_is_ended_after_the_grace_time() {
    let (connection, kills) = scripted(short_times(), |_, _| {});
    let start = Instant::now();
    let deadline = Some(Duration::from_millis(100));
    let result = connection.call(find(1, "x"), deadline, &CancelToken::default());
    assert_eq!(result, Err(EngineError::Timeout { operation: "find".into() }));
    // Deadline and grace time, not the longer time of other calls
    let took = start.elapsed();
    assert!((Duration::from_millis(200)..Duration::from_millis(400)).contains(&took), "{took:?}");
    assert_eq!(kills.load(Ordering::SeqCst), 1);
    // Nothing more is sent to it
    assert!(connection.is_closed());
    assert!(matches!(call(&connection, Request::Stats), Err(EngineError::Engine { .. })));
}

#[test]
fn a_call_without_a_deadline_ends_a_silent_engine_too() {
    let (connection, kills) = scripted(short_times(), |_, _| {});
    let start = Instant::now();
    std::thread::scope(|scope| {
        let hung = scope.spawn(|| call(&connection, render(1, 0)));
        until(|| connection.foreground() == 1);
        // One behind it did not hang the engine: it is told that the engine stopped
        let behind = scope.spawn(|| call(&connection, render(1, 1)));
        assert_eq!(hung.join().unwrap(), Err(EngineError::Timeout { operation: "engine".into() }));
        assert!(matches!(behind.join().unwrap(), Err(EngineError::Engine { .. })));
    });
    // After the time of calls without a deadline, once
    assert!(start.elapsed() >= Duration::from_millis(400));
    assert_eq!(kills.load(Ordering::SeqCst), 1);
}

#[test]
fn waiting_behind_slow_requests_is_not_a_hang() {
    // Three of them take longer together than one may
    let (connection, kills) = scripted(short_times(), |id, out| {
        // Slow is the behaviour under test: each stays within its own time
        std::thread::sleep(Duration::from_millis(250));
        answer(out, id, Answer::Done);
    });
    std::thread::scope(|scope| {
        let calls: Vec<_> = (0..3)
            .map(|page| {
                scope.spawn({
                    let connection = connection.clone();
                    move || call(&connection, render(1, page))
                })
            })
            .collect();
        // All three are answered, and the engine lives
        for call in calls {
            assert_eq!(call.join().unwrap(), Ok(Answer::Done));
        }
    });
    assert_eq!(kills.load(Ordering::SeqCst), 0);
}

#[test]
fn a_frame_over_the_limit_is_refused_before_a_byte_is_written() {
    // The same megabyte over and over: nothing large is allocated
    let megabyte = vec![0u8; 1024 * 1024];
    let mut parts = vec![megabyte.as_slice(); MAX_FRAME_BYTES / megabyte.len()];
    parts.push(&[1]);
    let mut out = Vec::new();
    let error = write_frame(&mut out, FrameKind::Request, 1, &parts).unwrap_err();
    assert_eq!((error.kind(), out.len()), (std::io::ErrorKind::InvalidInput, 0));
}

#[test]
fn a_request_over_the_limit_is_refused_and_the_engine_stays() {
    let engine = Arc::new(FakeEngine::default());
    let connection = connected(engine.clone());
    // One block of 32 MiB, shared by every font: together over the limit, and allocated once
    let block: Arc<[u8]> = vec![0u8; 32 * 1024 * 1024].into();
    let font = FontFile { id: "a".into(), family: "F".into(), style: FontStyle::Regular, bytes: block.clone() };
    let fonts = vec![font; MAX_FRAME_BYTES / block.len() + 1].iter().map(WireFont::from).collect();
    let limit = EngineError::Limit { limit: "maxFrameBytes".into(), value: None, max: None };
    assert_eq!(call(&connection, Request::RegisterFonts { fonts }), Err(limit));
    // Nothing was sent, so the next call finds the engine as it was
    assert!(!connection.is_closed());
    assert!(call(&connection, Request::Stats).is_ok());
    assert!(engine.fonts().is_empty());
}

#[test]
fn an_engine_that_no_longer_reads_is_reported_as_stopped() {
    // Its output stays open, so only the failed write tells that it is gone
    let (engine_in, to_engine) = pipe().unwrap();
    let (from_engine, _engine_out) = pipe().unwrap();
    drop(engine_in);
    let connection = Connection::new(Box::new(from_engine), Box::new(to_engine), short_times(), Box::new(|| {}));
    // Not the error of a request that is too large
    assert!(matches!(call(&connection, Request::Stats), Err(EngineError::Engine { .. })));
}

#[test]
fn the_largest_picture_fits_into_a_frame() {
    // 16384 × 16384 pixels, the largest that is ever rendered, and its description
    let pixels = 16_384 * 16_384 * 4;
    assert!(MAX_FRAME_BYTES >= pixels + 1024 * 1024);
}

#[test]
fn time_spent_on_sending_a_file_is_not_time_of_the_engine() {
    // The engine takes the file after more time than one request may last, and answers a little later
    let (mut engine_in, to_engine) = pipe().unwrap();
    let (from_engine, mut engine_out) = pipe().unwrap();
    let engine = std::thread::spawn(move || {
        // Slow is the behaviour under test
        std::thread::sleep(short_times().other + Duration::from_millis(100));
        let frame = read_frame(&mut engine_in).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        answer(&mut engine_out, frame.id, Answer::Done);
        // Kept open: an engine that is gone is ended as well, which is not what this is about
        engine_out
    });
    let killed = Arc::new(AtomicBool::new(false));
    let kill = killed.clone();
    let kill = Box::new(move || kill.store(true, Ordering::SeqCst));
    let connection = Connection::new(Box::new(from_engine), Box::new(to_engine), short_times(), kill);
    // More than a pipe holds, so writing waits for the reader
    let bytes = Blob(vec![0u8; 4 * 1024 * 1024].into());
    assert_eq!(call(&connection, Request::Detect { head: bytes, name: "x".into() }), Ok(Answer::Done));
    assert!(!killed.load(Ordering::SeqCst));
    drop(engine.join().unwrap());
}

#[test]
fn dropping_the_connection_ends_the_engine() {
    let Served { from_engine, to_engine, ended } = served(opening(FakePaged::word(1)));
    let connection = Connection::new(Box::new(from_engine), Box::new(to_engine), CallTimes::default(), Box::new(|| {}));
    open(&connection, "a.docx");
    // Nobody closes it by hand when the app goes away
    drop(connection);
    ended.recv_timeout(WAIT).unwrap();
}

/// The binary parts of a message, and its JSON.
fn split_parts(parts: &[&[u8]]) -> (String, Vec<Vec<u8>>) {
    // Length and JSON, then a length and the bytes for each binary part
    let json = String::from_utf8(parts[1].to_vec()).unwrap();
    (json, parts[2..].chunks(2).map(|part| part[1].to_vec()).collect())
}

#[test]
fn bytes_travel_beside_the_json_and_never_in_it() {
    // Recognisable in JSON, where bytes would be a list of numbers
    let bytes = |first: u8| -> Arc<[u8]> { [first, 201, 202, 203].as_slice().into() };
    let font = |first| {
        let bytes = bytes(first);
        WireFont::from(&FontFile { id: "a".into(), family: "F".into(), style: FontStyle::Regular, bytes })
    };
    // A file to open
    let mut open = open_request("a.docx", 60_000);
    if let Request::Open(request) = &mut open {
        request.bytes = Blob(bytes(1));
    }
    let rect = RectCss { x: 0.0, y: 0.0, w: 1.0, h: 1.0 };
    let picture = |first| SheetImage { rect, mime: "image/png".into(), bytes: bytes(first) };
    // A picture inside a chart, next to an item without bytes
    let (x, y, w, h) = (0.0, 0.0, 1.0, 1.0);
    let drawn = DrawItem::Image { x, y, w, h, mime: "image/png".into(), bytes: bytes(3), crop: None, xf: None };
    let line = DrawItem::Line { x1: x, y1: y, x2: w, y2: h, color: "#000".into(), width: 1.0, dash: false };
    let drawing = Drawing { width: 1.0, height: 1.0, items: vec![line, drawn] };
    let objects = SheetObjects {
        charts: vec![SheetChart { rect, title: None, drawing }],
        images: vec![picture(1), picture(2)],
        ..SheetObjects::default()
    };
    // A sound on a slide
    let media = MediaItem {
        rect: RectPt { x, y, w, h },
        id: "m".into(),
        kind: MediaKind::Audio,
        mime: "audio/mpeg".into(),
        bytes: bytes(1),
    };
    let ask = |request: Request| split_parts(&encode(request).unwrap().parts());
    let ok = |answer: Answer| split_parts(&encode(Ok::<_, WireError>(answer)).unwrap().parts());
    // Each message with the first byte of its parts, in order
    let bitmap = Answer::Bitmap { width: 1, height: 1, rgba: Blob(bytes(1)) };
    let messages = [
        ("fonts", ask(Request::RegisterFonts { fonts: vec![font(1), font(2)] }), vec![1, 2]),
        ("detect", ask(Request::Detect { head: Blob(bytes(1)), name: "x".into() }), vec![1]),
        ("open", ask(open), vec![1]),
        ("bitmap", ok(bitmap), vec![1]),
        ("media", ok(Answer::Media(vec![media])), vec![1]),
        ("objects", ok(Answer::Objects(Box::new(objects))), vec![1, 2, 3]),
    ];
    for (name, (json, parts), firsts) in messages {
        let expected: Vec<Vec<u8>> = firsts.into_iter().map(|first| bytes(first).to_vec()).collect();
        assert_eq!(parts, expected, "{name}");
        assert!(!json.contains("201"), "{name}: {json}");
    }
    // The sizes of a sheet are numbers, four bytes each
    let geometry = SheetGeometry { col_widths_css: vec![1.0], row_heights_css: vec![1.0, 2.0], ..geometry() };
    let (_, parts) = ok(Answer::geometry(geometry));
    assert_eq!(parts.iter().map(Vec::len).collect::<Vec<_>>(), [4, 8]);
}

/// The geometry of the fake workbook.
fn geometry() -> SheetGeometry {
    let EngineDocument::Sheet(sheet) = FakeSheet::default().open() else { panic!("not a workbook") };
    sheet.geometry(0).unwrap()
}

#[test]
fn searches_and_recalculations_have_a_deadline_of_their_own() {
    let operation = |request: Request| match request {
        Request::Call { call, .. } => call.timed_operation(),
        _ => None,
    };
    // The two that `$SRC` gives a deadline
    assert_eq!(operation(find(1, "x")), Some("find"));
    assert_eq!(Call::Recalc { sheet: None }.timed_operation(), Some("recalc"));
    // A page is drawn for as long as it takes
    assert_eq!(operation(render(1, 0)), None);
}

#[test]
fn each_argument_out_of_range_is_refused_alone() {
    let (far, nan) = (MAX_INDEX + 1, f64::NAN);
    let area = |page, scale, x| {
        Call::RenderArea(AreaRenderRequest { page, scale, area: RectPt { x, y: 0.0, w: 1.0, h: 1.0 } })
    };
    // What a page, a slide or a point is asked with
    let slide = |slide, scale, step| Call::RenderSlide(SlideRenderRequest { slide, scale, step });
    let point = |page, x, y| Call::HitTest { page, point: PointPt { x, y } };
    // Positions in the text of a page
    let at = |page| Pos { page, run: 0, offset: 0 };
    let rects = |from, to| Call::SelectionRects { from: at(from), to: at(to) };
    let text = |from, to| Call::Text { range: Some((at(from), at(to))) };
    // A drawing on a sheet
    let chart = |sheet, at, scale| Call::SheetPicture { sheet, picture: SheetPicture::Chart(at), scale };
    let is_valid = |call: Call| validate(&Request::Call { doc: 1, call }).is_ok();
    // Everything in range, at its largest
    let good = [
        area(MAX_INDEX, 64.0, -5.0),
        slide(MAX_INDEX, 64.0, Some(MAX_INDEX)),
        Call::ShowFrame { time_ms: 0.0, scale: 64.0 },
        point(MAX_INDEX, -1.0, 1.0),
        rects(MAX_INDEX, MAX_INDEX),
        text(MAX_INDEX, MAX_INDEX),
        chart(MAX_INDEX, MAX_INDEX, 64.0),
    ];
    assert!(good.into_iter().all(is_valid));
    // One argument out of range, the others in it
    let bad = [
        area(far, 1.0, 0.0),
        area(0, 65.0, 0.0),
        area(0, 1.0, nan),
        slide(far, 1.0, None),
        slide(0, 65.0, None),
        slide(0, 1.0, Some(far)),
        Call::ShowFrame { time_ms: nan, scale: 1.0 },
        Call::ShowFrame { time_ms: 0.0, scale: 65.0 },
        point(far, 0.0, 0.0),
        point(0, nan, 0.0),
        point(0, 0.0, f64::INFINITY),
        rects(far, 0),
        rects(0, far),
        text(far, 0),
        text(0, far),
        chart(far, 0, 1.0),
        chart(0, far, 1.0),
        chart(0, 0, 65.0),
    ];
    for (index, call) in bad.into_iter().enumerate() {
        assert!(!is_valid(call), "case {index}");
    }
    // The run and the offset of a position count as well
    for pos in [Pos { page: 0, run: far, offset: 0 }, Pos { page: 0, run: 0, offset: far }] {
        assert!(!is_valid(Call::SelectionRects { from: pos, to: at(0) }));
    }
    // A custom show with a name that is too long
    let show = |from_slide, name: usize| {
        let custom_show = Some("x".repeat(name));
        Call::ShowStart(ShowStartOptions { from_slide, custom_show, ..ShowStartOptions::default() })
    };
    assert!(is_valid(show(Some(0), MAX_TEXT)));
    assert!(!is_valid(show(Some(far), 1)) && !is_valid(show(Some(0), MAX_TEXT + 1)));
}

#[test]
fn a_cancelled_call_is_cancelled_also_when_it_ends_well() {
    let (started, running) = channel();
    let script = until_cancelled(started, Arc::default());
    // The reader was as good as done when the cancel came
    let document = FakePaged::word(1).on_render(move |_, cancel| script(cancel).or(Ok(())));
    let Served { mut from_engine, mut to_engine, .. } = served(opening(document));
    send(&mut to_engine, 1, open_request("a.docx", 60_000));
    assert!(receive(&mut from_engine).1.is_ok());
    send(&mut to_engine, 2, render(1, 0));
    // It runs, so the cancel meets a call that can still end either way
    running.recv_timeout(WAIT).unwrap();
    write_frame(&mut to_engine, FrameKind::Cancel, 2, &[]).unwrap();
    assert_eq!(receive(&mut from_engine), (2, Err(EngineError::Cancelled)));
}

fn head(length: u32, kind: u8) -> Vec<u8> {
    [length.to_le_bytes().as_slice(), &[kind], &1u32.to_le_bytes()].concat()
}

#[test]
fn a_length_over_the_limit_or_an_unknown_kind_is_no_frame() {
    let max = MAX_FRAME_BYTES as u32;
    let kind_of = |bytes: Vec<u8>| read_frame(&mut bytes.as_slice()).unwrap_err().kind();
    assert_eq!(kind_of(head(max + 1, 1)), std::io::ErrorKind::InvalidData);
    // The largest length is fine; its bytes are only missing
    assert_eq!(kind_of(head(max, 1)), std::io::ErrorKind::UnexpectedEof);
    assert_eq!(kind_of(head(0, 0)), std::io::ErrorKind::InvalidData);
    assert_eq!(kind_of(head(0, 4)), std::io::ErrorKind::InvalidData);
    assert_eq!(kind_of(head(0, 1)[..5].to_vec()), std::io::ErrorKind::UnexpectedEof);
    // Every kind survives the way there and back
    for kind in [FrameKind::Request, FrameKind::Cancel, FrameKind::Response] {
        let mut bytes = Vec::new();
        write_frame(&mut bytes, kind, 0x0102_0304, &[b"ab", b"", b"c"]).unwrap();
        assert_eq!(read_frame(&mut bytes.as_slice()).unwrap(), Frame { kind, id: 0x0102_0304, body: b"abc".to_vec() });
    }
}

#[test]
fn an_oversized_frame_ends_the_service() {
    let Served { mut from_engine, mut to_engine, ended } = served(opening(FakePaged::word(1)));
    // Only the length: no such body is ever sent
    to_engine.write_all(&head(MAX_FRAME_BYTES as u32 + 1, 1)).unwrap();
    ended.recv_timeout(WAIT).unwrap();
    assert_eq!(read_frame(&mut from_engine).unwrap_err().kind(), std::io::ErrorKind::UnexpectedEof);
}

#[test]
fn an_engine_that_sends_an_oversized_frame_is_ended() {
    let (connection, kills) = scripted(CallTimes::default(), |_, out| {
        out.write_all(&head(MAX_FRAME_BYTES as u32 + 1, 3)).unwrap();
    });
    // Nothing after it can be trusted
    assert!(matches!(call(&connection, Request::Stats), Err(EngineError::Engine { .. })));
    until(|| kills.load(Ordering::SeqCst) == 1);
}

#[test]
fn an_answer_that_cannot_be_read_is_an_engine_error() {
    let (connection, _) = scripted(CallTimes::default(), |id, out| {
        write_frame(out, FrameKind::Response, id, &[b"garbage"]).unwrap();
    });
    assert!(matches!(call(&connection, Request::Stats), Err(EngineError::Engine { .. })));
    // The channel itself is still good
    assert!(!connection.is_closed());
}

#[test]
fn an_open_request_arrives_whole_and_its_password_only_as_a_secret() {
    let seen = Arc::new(Mutex::new(None));
    let keep = seen.clone();
    let engine = Arc::new(FakeEngine::default().with_open(move |request, _| {
        let password = request.password.as_ref().map(|secret| secret.expose().to_owned());
        let facts = (request.name.clone(), request.bytes.to_vec(), password, request.limits, request.today);
        *keep.lock().unwrap() = Some(facts);
        Err(EngineError::WrongPassword)
    }));
    let connection = connected(engine.clone());
    let mut limits = limits_for(LimitsProfile::Desktop);
    // A number that needs every bit of its mantissa
    limits.max_render_scale = 0.1 + 0.2;
    // A leap day at the last second but one
    let today = CivilDateTime { year: 2024, month: 2, day: 29, hour: 23, minute: 59, second: 58 };
    let request = OpenRequest {
        name: "ü.docx".into(),
        bytes: Blob([0, 255, 1].as_slice().into()),
        password: Some(WirePassword::from(&Secret::new("pä\"ss"))),
        limits,
        today,
    };
    assert_eq!(call(&connection, Request::Open(Box::new(request))), Err(EngineError::WrongPassword));
    // What the engine was given, field by field
    let facts = seen.lock().unwrap().take().unwrap();
    assert_eq!(facts, ("ü.docx".into(), vec![0, 255, 1], Some("pä\"ss".into()), limits, today));
    // Fonts travel the same way
    let font = |id: &str| FontFile {
        id: id.into(),
        family: "F".into(),
        style: FontStyle::Regular,
        bytes: b"f".as_slice().into(),
    };
    let fonts = [font("a"), font("b")].iter().map(WireFont::from).collect();
    assert_eq!(call(&connection, Request::RegisterFonts { fonts }), Ok(Answer::Done));
    assert_eq!(engine.fonts(), ["a", "b"]);
}

#[test]
fn a_request_without_a_caller_is_carried_out() {
    let document = FakePaged::word(1);
    let recorded = document.recorded.clone();
    let connection = connected(opening(document));
    let doc = open(&connection, "a.docx").doc;
    // Nobody waits for this one
    connection.post(Request::Close { doc });
    until(|| recorded.closed() == 1);
    // Its answer is not taken for that of the next call
    assert_eq!(call(&connection, Request::ReleaseMemory), Ok(Answer::Done));
    assert!(matches!(call(&connection, Request::Stats), Ok(Answer::Stats(stats)) if stats.documents == 0));
}
