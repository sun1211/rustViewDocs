//! The documents feature in the test kernel, with recents, settings and dialogs beside it.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use std::io::pipe;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use vd_contracts::{
    DocId, DocumentClosed, DocumentKind, DocumentOpened, DocumentRevised, EngineCapabilities, EngineDocument,
    EngineError, EngineOpenRequest, EngineRestarted, ErrorParam, KindCapabilities, OpenDocument, OpenDocuments,
    OpenLimits, Origin, PaperTheme, PdfView, RecentFiles, Warning, WarningCode, WordMode, WordView,
};
use vd_engine::RustEngine;
use vd_feature_documents::{
    Activate, CancelOpen, Close, CloseAll, DismissChange, DismissFailure, DocumentsFeature, MAX_PASSWORD_ATTEMPTS,
    Open, OpenParams, OpenState, Refresh, RefreshParams, Reload, Retry, openable_paths,
};
use vd_feature_engine::{EngineFeature, RemoteEngine, Start};
use vd_feature_interaction::{Answer, AnswerParams, CancelAll, Dialog, DialogAnswer, Dialogs, InteractionFeature};
use vd_feature_notifications::{Notifications, NotificationsFeature};
use vd_feature_recents::RecentsFeature;
use vd_feature_settings::SettingsFeature;
use vd_formats::{LimitsProfile, limits_for};
use vd_ipc::{EngineStats, serve};
use vd_kernel::{Command, CommandError, CommandRequest, Ctx, Feature, InstallError, Installer, Outcome};
use vd_platform::fake::{FAKE_LOCAL, FakePlatform, FileCall};
use vd_platform::{EngineChild, EngineExit, EngineHost, EngineProcess, ExitListener};
use vd_test_support::documents::{FakePaged, FakeSheet, FakeSlides, LiveWarnings};
use vd_test_support::fixtures;
use vd_test_support::kernel::{FakeEngine, Recorded, TestKernel, TestKernelBuilder};
use vd_viewer_model::notifications::NotificationLevel;

const WORD: &str = "/home/someone/secret plans/a.docx";
const SHEET: &str = "/home/someone/b.xlsx";
const SLIDES: &str = "/home/someone/c.pptx";

/// The answer of a scripted engine.
type Answered = Result<EngineDocument, EngineError>;

fn corpus(name: &str) -> Vec<u8> {
    std::fs::read(fixtures().join("corpus").join(name)).unwrap()
}

fn limits() -> OpenLimits {
    limits_for(LimitsProfile::Desktop)
}

/// What the real engine reads, as far as these tests need it.
fn capabilities() -> EngineCapabilities {
    // Slides and drawings take no password
    let kind = |formats: &[&str], password| KindCapabilities {
        formats: formats.iter().map(|f| (*f).to_owned()).collect(),
        password,
        ..KindCapabilities::default()
    };
    // Slides without `ppt`: known, not readable
    EngineCapabilities {
        word: kind(&["docx", "doc", "txt"], true),
        sheet: kind(&["xlsx"], true),
        slides: kind(&["pptx"], false),
        pdf: kind(&["pdf"], true),
        vector: kind(&["vectorcraft"], false),
        design: kind(&["figcraft"], false),
    }
}

/// A document of the kind its name says.
fn by_name(request: &EngineOpenRequest) -> Answered {
    // Two sheets, one of them hidden; three pages; three slides
    let ending = request.name.rsplit('.').next().unwrap_or_default();
    // The scripted engine trusts the name, the app does not
    Ok(match ending {
        "xlsx" => FakeSheet::default().open(),
        "pptx" => FakeSlides::new(3, &[], &[]).open(),
        "pdf" => FakePaged::pdf(2).open(),
        "vectorcraft" => FakePaged::vector(2).open(),
        "figcraft" => FakePaged::design(2).open(),
        _ => FakePaged::word(3).open(),
    })
}

/// Opens only with the password "pw".
fn protected(request: &EngineOpenRequest) -> Answered {
    // Exactly the errors of the real engine
    match &request.password {
        None => Err(EngineError::NeedsPassword),
        Some(password) if password.expose() == "pw" => by_name(request),
        Some(_) => Err(EngineError::WrongPassword),
    }
}

struct Setup {
    k: TestKernel,
    engine: Arc<FakeEngine>,
    opened: Recorded<DocumentOpened>,
    closed: Recorded<DocumentClosed>,
    revised: Recorded<DocumentRevised>,
}

/// Stands for the features that send events and refreshes to this one.
struct Other;

struct Crash;

impl Command for Crash {
    const ID: &'static str = "test.crash";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        ctx.emit(EngineRestarted);
        Ok(())
    }
}

struct AskRefresh;

impl Command for AskRefresh {
    const ID: &'static str = "test.refresh";
    type Params = RefreshParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, params: RefreshParams) -> Result<(), CommandError> {
        ctx.enqueue(CommandRequest::of::<Refresh>(params));
        Ok(())
    }
}

impl Feature for Other {
    fn id(&self) -> &'static str {
        "other"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        installer.command::<Crash>()?;
        installer.command::<AskRefresh>()
    }
}

impl Setup {
    /// An app whose engine opens with `open`; the files a, b and c exist.
    fn with(limits: OpenLimits, open: impl Fn(&EngineOpenRequest) -> Answered + Send + Sync + 'static) -> Self {
        Self::engine(limits, FakeEngine::default().with_open(move |request, _| open(request)))
    }

    fn engine(limits: OpenLimits, engine: FakeEngine) -> Self {
        let platform = FakePlatform::default();
        platform.files.add(WORD, "a.docx", &corpus("word/a-ab5c44b9.docx"));
        platform.files.add(SHEET, "b.xlsx", &corpus("sheet/a-2efae2b8.xlsx"));
        platform.files.add(SLIDES, "c.pptx", &corpus("slides/a-af2757ae.pptx"));
        // The other features an open talks to are the real ones
        let engine = Arc::new(engine.with_capabilities(capabilities()));
        let documents = DocumentsFeature::new(limits);
        let changes = documents.changes();
        let mut builder = TestKernelBuilder::default().platform(platform).engine(engine.clone());
        let (opened, closed, revised) = (builder.record(), builder.record(), builder.record());
        let builder = builder.feature(documents).feature(InteractionFeature).feature(SettingsFeature);
        let k = builder.feature(RecentsFeature).feature(NotificationsFeature).feature(Other).build().unwrap();
        // As the composition root does
        changes.report_to(k.kernel.inbox());
        Self { k, engine, opened, closed, revised }
    }

    fn new() -> Self {
        Self::with(limits(), by_name)
    }

    /// Runs a command and returns how it ended itself.
    fn run(&mut self, request: CommandRequest) -> Result<Value, CommandError> {
        let outcomes: Vec<Outcome> = self.k.run(request).unwrap();
        // Nothing that it caused may go wrong unseen
        for outcome in &outcomes[1..] {
            assert!(outcome.result.is_ok(), "{}: {:?}", outcome.id, outcome.result);
        }
        outcomes[0].result.clone()
    }

    fn open(&mut self, paths: &[&str]) {
        let paths = paths.iter().map(|p| (*p).to_owned()).collect();
        self.run(CommandRequest::of::<Open>(OpenParams { paths })).unwrap();
    }

    fn documents(&self) -> OpenDocuments {
        self.k.kernel.read().slice::<OpenDocuments>().unwrap().clone()
    }

    fn only(&self) -> Arc<OpenDocument> {
        let documents = self.documents();
        assert_eq!(documents.list.len(), 1);
        documents.list[0].clone()
    }

    /// The names of the tabs, the active one marked.
    fn tabs(&self) -> Vec<String> {
        let documents = self.documents();
        // As the tab strip would show them
        let mark =
            |d: &Arc<OpenDocument>| format!("{}{}", d.name, if documents.active == Some(d.id) { "*" } else { "" });
        documents.list.iter().map(mark).collect()
    }

    fn id(&self, tab: usize) -> DocId {
        self.documents().list[tab].id
    }

    fn state(&self) -> OpenState {
        self.k.kernel.read().slice::<OpenState>().unwrap().clone()
    }

    /// Key of the message about the failed open.
    fn failure(&self) -> Option<String> {
        self.state().failure.map(|f| f.error.key)
    }

    fn dialog(&self) -> Option<Dialog> {
        self.k.kernel.read().slice::<Dialogs>().unwrap().current().map(|(_, dialog)| dialog.clone())
    }

    /// Title and message of each card.
    fn cards(&self) -> Vec<(String, String)> {
        let read = self.k.kernel.read();
        let cards = read.slice::<Notifications>().unwrap().items.iter();
        cards.map(|card| (card.title.clone().unwrap_or_default(), card.message.clone())).collect()
    }

    fn answer(&mut self, answer: Option<DialogAnswer>) {
        let read = self.k.kernel.read();
        let id = read.slice::<Dialogs>().unwrap().current().expect_dialog();
        self.run(CommandRequest::of::<Answer>(AnswerParams { id, answer })).unwrap();
    }

    fn password(&mut self, password: &str) {
        self.answer(Some(DialogAnswer::Text(password.to_owned())));
    }

    /// Paths of the files that were read into memory.
    fn reads(&self) -> Vec<String> {
        let calls = self.k.platform.files.calls().into_iter();
        calls.filter_map(|call| if let FileCall::Read(id) = call { Some(id) } else { None }).collect()
    }

    fn recents(&self) -> Vec<(String, Option<DocumentKind>)> {
        let read = self.k.kernel.read();
        read.slice::<RecentFiles>().unwrap().0.iter().map(|f| (f.name.clone(), f.kind)).collect()
    }
}

trait ExpectDialog {
    fn expect_dialog(self) -> String;
}

impl ExpectDialog for Option<(&str, &Dialog)> {
    fn expect_dialog(self) -> String {
        self.map_or_else(|| panic!("no dialog is open"), |(id, _)| id.to_owned())
    }
}

fn is_not_found(result: &Result<Value, CommandError>) -> bool {
    matches!(result, Err(CommandError::Failed { message, .. }) if message.key == "error.not-found")
}

/// An engine whose open blocks until it is cancelled; the flag tells that it has begun.
fn blocking(begun: &Arc<AtomicBool>) -> FakeEngine {
    let begun = begun.clone();
    FakeEngine::default().with_open(move |_, cancel| {
        // Told before it blocks, so no test has to wait a fixed time
        begun.store(true, Ordering::SeqCst);
        // A real engine looks at the token now and then too
        while !cancel.is_cancelled() {
            std::thread::yield_now();
        }
        Err(EngineError::Cancelled)
    })
}

// Ported: $SRC packages/core/test/services/document-service.test.ts "[F-CORE-15] opens, registers and mirrors metadata into the store"
#[test]
fn opening_registers_the_document_and_closing_removes_it() {
    let mut s = Setup::new();
    s.open(&[WORD]);
    // Everything the shell shows without asking the handle
    let document = s.only();
    assert_eq!((document.kind, document.count, document.name.as_str()), (DocumentKind::Word, 3, "a.docx"));
    assert_eq!(document.size_bytes, corpus("word/a-ab5c44b9.docx").len() as u64);
    assert_eq!(s.documents().active, Some(document.id));
    assert_eq!(s.opened.all(), [DocumentOpened { doc: document.id, replaces: None }]);
    assert_eq!(s.state(), OpenState::default());
    // Closing clears the active one too
    s.run(CommandRequest::of::<Close>(document.id)).unwrap();
    assert_eq!((s.documents().list.len(), s.documents().active), (0, None));
    assert_eq!(s.closed.all(), [DocumentClosed(document.id)]);
    // Closing it again is nothing
    s.run(CommandRequest::of::<Close>(document.id)).unwrap();
    assert_eq!(s.closed.all().len(), 1);
}

// Ported: $SRC packages/core/test/services/document-service.test.ts "[F-CORE-03] refuses files over the hard limit before reading them"
#[test]
fn a_file_over_the_hard_limit_is_never_read() {
    let size = corpus("word/a-ab5c44b9.docx").len() as u64;
    // At the limit it opens, one byte over it does not
    let mut s = Setup::with(OpenLimits { max_file_bytes: size, ..limits() }, by_name);
    s.open(&[WORD]);
    assert_eq!(s.tabs(), ["a.docx*"]);
    let mut s = Setup::with(OpenLimits { max_file_bytes: size - 1, ..limits() }, by_name);
    s.open(&[WORD]);
    assert_eq!(s.failure().as_deref(), Some("error.limit"));
    // The listing was enough to refuse it
    assert!(s.reads().is_empty());
    assert!(s.engine.opened().is_empty());
}

// Ported: $SRC packages/core/test/services/document-service.test.ts "[F-CORE-03] asks before opening files over the soft limit and stops when declined"
#[test]
fn a_file_over_the_soft_limit_is_asked_about() {
    let size = corpus("word/a-ab5c44b9.docx").len() as u64;
    // At the limit nobody is asked
    let mut s = Setup::with(OpenLimits { soft_file_bytes: size, ..limits() }, by_name);
    s.open(&[WORD]);
    assert_eq!((s.dialog(), s.tabs()), (None, vec!["a.docx*".to_owned()]));
    // One byte over: the question comes before the file is read
    let soft_limit = size - 1;
    let mut s = Setup::with(OpenLimits { soft_file_bytes: soft_limit, ..limits() }, by_name);
    s.open(&[WORD]);
    assert_eq!(s.dialog(), Some(Dialog::LargeFile { file_name: "a.docx".into(), bytes: size, soft_limit }));
    assert!(s.reads().is_empty());
    // "No" is no failure
    s.answer(Some(DialogAnswer::Yes(false)));
    assert_eq!((s.state(), s.tabs().len()), (OpenState::default(), 0));
    assert!(s.reads().is_empty());
    // "Yes" opens it
    s.open(&[WORD]);
    s.answer(Some(DialogAnswer::Yes(true)));
    assert_eq!(s.tabs(), ["a.docx*"]);
}

// Ported: $SRC packages/core/test/services/document-service.test.ts "[F-CORE-01] refuses unsupported and legacy-only formats before the engine is asked"
#[test]
fn formats_that_cannot_be_read_do_not_reach_the_engine() {
    let mut s = Setup::new();
    let files = &s.k.platform.files;
    // Bytes of no format, and a real deck of PowerPoint 97
    files.add("/x/a.bin", "a.bin", b"\x01\x02nonsense\x00");
    files.add("/x/old.ppt", "old.ppt", &corpus("slides/a-0a406ff9.ppt"));
    files.add("/x/new.xlsb", "new.xlsb", &corpus("other/a-3cb12e1d.xlsb"));
    // What the message names: the format, or the one that the name claims
    let mut failed = |path: &str| {
        s.open(&[path]);
        let error = s.state().failure.unwrap().error;
        (error.key.clone(), error.params)
    };
    let (key, params) = failed("/x/a.bin");
    assert_eq!(key, "error.unsupported-format");
    assert_eq!(params, [("format", ErrorParam::Text("unknown".into()))]);
    let (key, params) = failed("/x/old.ppt");
    // Another text: it can be saved in the new format
    assert_eq!(key, "error.legacy-format");
    assert_eq!(params, [("format", ErrorParam::Text("ppt".into()))]);
    // Known and not read by this engine, but no old format: saving it anew would not help
    let (key, params) = failed("/x/new.xlsb");
    assert_eq!(key, "error.unsupported-format");
    assert_eq!(params, [("format", ErrorParam::Text("xlsb".into()))]);
    assert!(s.engine.opened().is_empty());
}

// Ported: $SRC packages/core/test/services/design-kind.test.ts "[F-FIG-02] routes damaged files named for FigCraft to the reader, which reports them"
#[test]
fn a_damaged_file_named_for_figcraft_reaches_the_reader() {
    let damaged = |_: &EngineOpenRequest| Err(EngineError::CorruptDocument { reason: "json".into() });
    let mut s = Setup::with(limits(), damaged);
    // Cut JSON and a broken zip
    for (n, bytes) in [&b"{ truncated"[..], &[0x50, 0x4b, 3, 4, 1, 2]].into_iter().enumerate() {
        s.k.platform.files.add("/x/a.figcraft", "a.figcraft", bytes);
        s.open(&["/x/a.figcraft"]);
        assert_eq!(s.failure().as_deref(), Some("error.corrupt"));
        assert_eq!(s.engine.opened().len(), n + 1);
    }
    // The same bytes under another name are nothing the engine is asked about
    s.k.platform.files.add("/x/a.bin", "a.bin", b"{ truncated");
    s.open(&["/x/a.bin"]);
    assert_eq!((s.failure().as_deref(), s.engine.opened().len()), (Some("error.unsupported-format"), 2));
}

#[test]
fn an_encrypted_file_needs_a_kind_that_takes_passwords() {
    let mut s = Setup::with(limits(), protected);
    // An encrypted package is an OLE file; its name says the kind
    let bytes = corpus(&encrypted_docx());
    s.k.platform.files.add("/x/e.docx", "e.docx", &bytes);
    s.k.platform.files.add("/x/e.pptx", "e.pptx", &bytes);
    // Decks have no passwords
    s.open(&["/x/e.pptx"]);
    let error = s.state().failure.unwrap().error;
    assert_eq!(error.key.clone(), "error.unsupported-format");
    assert!(s.engine.opened().is_empty());
    s.open(&["/x/e.docx"]);
    assert!(matches!(s.dialog(), Some(Dialog::Password { .. })));
}

/// The first corpus document that has a password and is a package.
fn encrypted_docx() -> String {
    let files = vd_test_support::corpus::manifest().unwrap();
    let found = files.iter().find(|f| f.password.is_some() && f.path.ends_with(".docx"));
    found.unwrap().path.clone()
}

// Ported: $SRC packages/core/test/services/document-service.test.ts "[F-WORD-22] password loop: asks, retries after a wrong password, never stores it"
// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-03] asks for a password through a dialog and retries after a wrong one"
#[test]
fn a_password_is_asked_for_until_it_is_right() {
    let mut s = Setup::with(limits(), protected);
    s.open(&[WORD]);
    let asked = |retry, attempt| Some(Dialog::Password { file_name: "a.docx".into(), retry, attempt });
    assert_eq!(s.dialog(), asked(false, 1));
    // The next question says that the password was wrong
    s.password("wrong");
    assert_eq!(s.dialog(), asked(true, 2));
    s.password("pw");
    assert_eq!((s.dialog(), s.tabs()), (None, vec!["a.docx*".to_owned()]));
    // The file was read once for the three tries
    assert_eq!(s.reads().len(), 1);
    // Nothing keeps the password: no log line, no recent file, no stored setting
    let lines = format!("{:?}", s.k.platform.log.lines());
    let stored = format!("{:?}", s.k.platform.store.calls());
    assert!(!lines.contains("wrong") && !lines.contains("pw"), "{lines}");
    assert!(!stored.contains("wrong") && !stored.contains("\"pw\""), "{stored}");
}

// Ported: $SRC packages/core/test/services/document-service.test.ts "[F-WORD-22] gives up after the bounded number of attempts"
#[test]
fn five_opens_without_the_right_password_are_the_end() {
    let mut s = Setup::with(limits(), protected);
    s.open(&[WORD]);
    let mut questions = 0;
    // Wrong until nobody asks any more
    while s.dialog().is_some() {
        questions += 1;
        s.password("bad");
    }
    // One open without a password, then one per question
    assert_eq!(questions, MAX_PASSWORD_ATTEMPTS - 1);
    assert_eq!(s.engine.opened().len(), MAX_PASSWORD_ATTEMPTS as usize);
    assert_eq!(s.failure().as_deref(), Some("error.wrong-password"));
}

// Ported: $SRC packages/core/test/services/document-service.test.ts "[F-CORE-17] a cancelled password dialog cancels the open"
#[test]
fn cancelling_the_password_dialog_is_no_failure() {
    let mut s = Setup::with(limits(), protected);
    s.open(&[WORD]);
    // The user closed the dialog
    s.answer(None);
    assert_eq!((s.state(), s.tabs().len(), s.dialog()), (OpenState::default(), 0, None));
}

// Ported: $SRC packages/core/test/services/document-service.test.ts "[F-CORE-17] engine opens past the deadline time out"
#[test]
fn an_open_that_takes_too_long_is_given_up() {
    let begun = Arc::new(AtomicBool::new(false));
    let mut s = Setup::engine(OpenLimits { max_open_millis: 5_000, ..limits() }, blocking(&begun));
    s.k.kernel.inbox().post(CommandRequest::of::<Open>(OpenParams { paths: vec![WORD.into()] }), Origin::Ui);
    pump_until(&mut s, &begun);
    // Not before the limit
    s.k.platform.clock.advance(Duration::from_millis(4_999));
    s.k.kernel.pump();
    assert_eq!((s.failure(), s.state().opening.len()), (None, 1));
    // At the limit: a failure that can be tried again
    s.k.advance(Duration::from_millis(1)).unwrap();
    assert_eq!((s.failure().as_deref(), s.state().opening.len()), (Some("error.timeout"), 0));
    assert!(s.state().failure.unwrap().can_retry);
}

#[test]
fn two_requests_at_once_have_names_and_deadlines_of_their_own() {
    let begun = Arc::new(AtomicBool::new(false));
    let mut s = Setup::engine(OpenLimits { max_open_millis: 5_000, ..limits() }, blocking(&begun));
    // What the system calls them differs from their paths, so the look has something to correct
    let docx = corpus("word/a-ab5c44b9.docx");
    s.k.platform.files.add("/x/1", "first.docx", &docx);
    s.k.platform.files.add("/x/2", "second.docx", &docx);
    let send = |s: &mut Setup, path: &str| {
        begun.store(false, Ordering::SeqCst);
        s.k.kernel.inbox().post(CommandRequest::of::<Open>(OpenParams { paths: vec![path.into()] }), Origin::Ui);
        pump_until(s, &begun);
    };
    // The second one begins a second later
    send(&mut s, "/x/1");
    s.k.platform.clock.advance(Duration::from_millis(1_000));
    send(&mut s, "/x/2");
    let names = |s: &Setup| s.state().opening.into_iter().map(|opening| opening.file_name).collect::<Vec<_>>();
    assert_eq!(names(&s), ["first.docx", "second.docx"]);
    // Each ends 5 s after its own begin
    s.k.platform.clock.advance(Duration::from_millis(4_000));
    s.k.kernel.pump();
    assert_eq!((names(&s), s.state().failure.unwrap().file_name), (vec!["second.docx".into()], "first.docx".into()));
    s.k.advance(Duration::from_millis(1_000)).unwrap();
    assert_eq!((names(&s), s.state().failure.unwrap().file_name), (Vec::<String>::new(), "second.docx".into()));
}

/// Pumps until the engine has begun to open.
fn pump_until(s: &mut Setup, begun: &AtomicBool) {
    // Reached only when something hangs
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while !begun.load(Ordering::SeqCst) {
        assert!(std::time::Instant::now() < end, "the engine was not asked");
        s.k.kernel.pump();
        std::thread::yield_now();
    }
}

// Ported: $SRC packages/core/test/services/document-service.test.ts "[F-CORE-11] shows reader warnings once per document"
#[test]
fn warnings_and_missing_fonts_are_shown_together_once() {
    let skipped = Warning { code: WarningCode::ImageSkipped, count: 2 };
    let mut fake = FakePaged::word(1);
    fake.warnings.lock().unwrap().push(skipped);
    fake.missing_fonts = vec!["Calibri".into()];
    let mut s = Setup::with(limits(), move |_| Ok(fake.open()));
    s.open(&[WORD]);
    // The document is there while the notice is open
    assert_eq!(s.tabs(), ["a.docx*"]);
    let (file_name, missing_fonts) = ("a.docx".to_owned(), vec!["Calibri".to_owned()]);
    assert_eq!(s.dialog(), Some(Dialog::Warnings { file_name, warnings: vec![skipped], missing_fonts }));
    assert_eq!((s.only().warnings.clone(), s.only().missing_fonts.clone()), (vec![skipped], vec!["Calibri".into()]));
    // Once closed it does not come back
    s.answer(None);
    assert_eq!(s.dialog(), None);
    // Fonts alone are worth a notice too
    let mut fake = FakePaged::word(1);
    fake.missing_fonts = vec!["Calibri".into()];
    let mut s = Setup::with(limits(), move |_| Ok(fake.open()));
    s.open(&[WORD]);
    assert!(matches!(s.dialog(), Some(Dialog::Warnings { .. })));
}

// Ported: $SRC packages/core/test/services/document-service.test.ts "[F-CORE-15] reload opens the new version before disposing the old handle"
#[test]
fn a_reload_replaces_the_document_only_when_the_new_version_is_there() {
    let fails = Arc::new(AtomicBool::new(false));
    // Every open gives a handle of the same fake, which counts the dropped ones
    let (flag, fake) = (fails.clone(), FakePaged::word(3));
    let recorded = fake.recorded.clone();
    let open = move |_: &EngineOpenRequest| {
        if flag.load(Ordering::SeqCst) {
            Err(EngineError::CorruptDocument { reason: "x".into() })
        } else {
            Ok(fake.open())
        }
    };
    let mut s = Setup::with(limits(), open);
    s.open(&[WORD, SHEET]);
    let (old, other) = (s.id(0), s.id(1));
    s.run(CommandRequest::of::<Reload>(old)).unwrap();
    // The new version is another document, at the end
    let new = s.id(1);
    assert_eq!((s.id(0), s.documents().active), (other, Some(new)));
    assert!(new != old && s.documents().list.len() == 2);
    assert_eq!(s.opened.all().last(), Some(&DocumentOpened { doc: new, replaces: Some(old) }));
    assert_eq!((s.closed.all(), recorded.closed()), (vec![DocumentClosed(old)], 1));
    // A version that cannot be read leaves the old one alone
    fails.store(true, Ordering::SeqCst);
    s.run(CommandRequest::of::<Reload>(new)).unwrap();
    assert_eq!((s.failure().as_deref(), recorded.closed()), (Some("error.corrupt"), 1));
    assert_eq!(s.documents().active, Some(new));
    assert!(is_not_found(&s.run(CommandRequest::of::<Reload>(old))));
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-01] opens files, tracks the active document and closes with cleanup"
#[test]
fn several_files_open_in_order_and_the_last_is_active() {
    let fake = FakePaged::word(3);
    let recorded = fake.recorded.clone();
    let open = move |r: &EngineOpenRequest| if r.name == "a.docx" { Ok(fake.open()) } else { by_name(r) };
    let mut s = Setup::with(limits(), open);
    s.open(&[WORD, SHEET]);
    let kinds: Vec<_> = s.documents().list.iter().map(|d| (d.kind, d.count)).collect();
    assert_eq!(kinds, [(DocumentKind::Word, 3), (DocumentKind::Sheet, 2)]);
    assert_eq!(s.tabs(), ["a.docx", "b.xlsx*"]);
    let recents: Vec<String> = s.recents().into_iter().map(|(name, _)| name).collect();
    // The newest file is on top
    assert_eq!(recents, ["b.xlsx", "a.docx"]);
    // The sheet lists its tabs, the hidden one too
    assert_eq!(s.documents().list[1].sheets.len(), 2);
    // Showing the first, then closing it: the other one is shown and the handle is free
    let first = s.id(0);
    s.run(CommandRequest::of::<Activate>(first)).unwrap();
    assert_eq!(s.tabs(), ["a.docx*", "b.xlsx"]);
    s.run(CommandRequest::of::<Close>(first)).unwrap();
    assert_eq!((s.tabs(), recorded.closed()), (vec!["b.xlsx*".to_owned()], 1));
    assert!(is_not_found(&s.run(CommandRequest::of::<Activate>(first))));
    assert_eq!(s.tabs(), ["b.xlsx*"]);
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-CORE-30] closing the active tab activates the tab that slid into its place"
#[test]
fn closing_the_active_tab_shows_its_neighbour() {
    let mut s = Setup::new();
    s.open(&[WORD, SHEET, SLIDES]);
    // The middle one: its right neighbour slides into its place
    s.run(CommandRequest::of::<Activate>(s.id(1))).unwrap();
    s.run(CommandRequest::of::<Close>(s.id(1))).unwrap();
    assert_eq!(s.tabs(), ["a.docx", "c.pptx*"]);
    // The last one: its left neighbour
    s.run(CommandRequest::of::<Close>(s.id(1))).unwrap();
    assert_eq!(s.tabs(), ["a.docx*"]);
    // One in the background changes nothing
    s.open(&[SHEET]);
    s.run(CommandRequest::of::<Activate>(s.id(0))).unwrap();
    s.run(CommandRequest::of::<Close>(s.id(1))).unwrap();
    assert_eq!(s.tabs(), ["a.docx*"]);
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-02] reports a failed open as state with a retry file and treats cancel as no error"
#[test]
fn a_failed_open_is_state_that_can_be_retried_or_dismissed() {
    let fails = Arc::new(AtomicBool::new(true));
    // A file that can be read or not, as the test wants
    let flag = fails.clone();
    let open = move |r: &EngineOpenRequest| {
        if flag.load(Ordering::SeqCst) {
            Err(EngineError::CorruptDocument { reason: "bad".into() })
        } else {
            by_name(r)
        }
    };
    let mut s = Setup::with(limits(), open);
    s.open(&[WORD]);
    let failure = s.state().failure.unwrap();
    assert_eq!((failure.file_name.as_str(), failure.can_retry), ("a.docx", true));
    assert_eq!((s.failure().as_deref(), s.tabs().len()), (Some("error.corrupt"), 0));
    // The same file again, once the engine can read it
    fails.store(false, Ordering::SeqCst);
    s.run(CommandRequest::of::<Retry>(())).unwrap();
    assert_eq!((s.failure(), s.tabs()), (None, vec!["a.docx*".to_owned()]));
    // A dismissed failure leaves nothing to retry
    fails.store(true, Ordering::SeqCst);
    s.open(&[SHEET]);
    s.run(CommandRequest::of::<DismissFailure>(())).unwrap();
    assert_eq!(s.failure(), None);
    let asked = s.engine.opened().len();
    s.run(CommandRequest::of::<Retry>(())).unwrap();
    assert_eq!((s.engine.opened().len(), s.tabs()), (asked, vec!["a.docx*".to_owned()]));
    // The files after one that failed open all the same
    fails.store(false, Ordering::SeqCst);
    s.open(&["/gone.docx", SLIDES]);
    assert_eq!(s.tabs(), ["a.docx", "c.pptx*"]);
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-11] disposing cancels dialogs and closes every document"
#[test]
fn quitting_cancels_the_questions_and_closes_everything() {
    let fake = FakePaged::word(1);
    let recorded = fake.recorded.clone();
    let open = move |r: &EngineOpenRequest| if r.name == "a.docx" { Ok(fake.open()) } else { protected(r) };
    let mut s = Setup::with(limits(), open);
    s.open(&[WORD]);
    // The second file waits for its password, the third for the second
    s.open(&[SHEET, SLIDES]);
    assert!(s.dialog().is_some());
    s.run(CommandRequest::of::<CloseAll>(())).unwrap();
    s.run(CommandRequest::of::<CancelAll>(())).unwrap();
    assert_eq!((s.tabs().len(), recorded.closed(), s.dialog()), (0, 1, None));
    assert_eq!(s.state(), OpenState::default());
    // The third file was never begun
    assert_eq!(s.engine.opened(), ["a.docx", "b.xlsx"]);
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-12] reopening a recent file checks its current size against the hard limit before reading it"
#[test]
fn a_recent_file_that_grew_over_the_limit_is_not_read() {
    let size = corpus("word/a-ab5c44b9.docx").len();
    let mut s = Setup::with(OpenLimits { max_file_bytes: size as u64 + 50, ..limits() }, by_name);
    s.open(&[WORD]);
    s.run(CommandRequest::of::<Close>(s.id(0))).unwrap();
    // It grew since it was opened
    s.k.platform.files.add(WORD, "a.docx", &vec![7; size + 51]);
    let token = s.k.kernel.read().slice::<RecentFiles>().unwrap().0[0].source_id.clone();
    s.run(CommandRequest::named("recents.open", json!(token))).unwrap();
    assert_eq!(s.failure().as_deref(), Some("error.limit"));
    assert_eq!(s.reads(), [WORD]);
    // A path of one's own is no token
    assert!(is_not_found(&s.run(CommandRequest::named("recents.open", json!(WORD)))));
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-12] a recent file that no longer exists becomes a failed open, not a rejected call"
// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-13] a chosen file that cannot be read becomes a failed open, and cancelling the dialog is not an error"
#[test]
fn a_file_that_is_gone_is_a_failed_open_without_a_retry() {
    let mut s = Setup::new();
    s.k.platform.files.vanish(WORD);
    s.open(&[WORD]);
    let failure = s.state().failure.unwrap();
    assert_eq!((failure.file_name.as_str(), failure.can_retry), ("a.docx", false));
    assert_eq!((s.failure().as_deref(), s.tabs().len()), (Some("error.not-found"), 0));
    // A picker that was cancelled names no file, and that changes nothing
    s.open(&[]);
    assert_eq!(s.failure().as_deref(), Some("error.not-found"));
    // A file that opens takes the message away
    s.open(&[SHEET]);
    assert_eq!((s.failure(), s.tabs()), (None, vec!["b.xlsx*".to_owned()]));
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-15] a file that changed on disk raises a notice that can be dismissed, and a later change raises it again"
#[test]
fn a_change_on_disk_is_told_until_dismissed_and_told_again() {
    let mut s = Setup::new();
    s.open(&[WORD, SHEET]);
    let changed = |s: &Setup| s.documents().list.iter().map(|d| d.changed_on_disk).collect::<Vec<_>>();
    assert_eq!(changed(&s), [false, false]);
    // The first of two files that were opened together
    s.k.platform.files.touch(WORD);
    s.k.settle().unwrap();
    assert_eq!(changed(&s), [true, false]);
    let doc = s.id(0);
    s.run(CommandRequest::of::<DismissChange>(doc)).unwrap();
    assert_eq!(changed(&s), [false, false]);
    // The next one is news again; the file is loaded only when the user asks
    s.k.platform.files.touch(WORD);
    s.k.settle().unwrap();
    assert_eq!((changed(&s), s.reads().len()), (vec![true, false], 2));
    s.run(CommandRequest::of::<Reload>(doc)).unwrap();
    assert_eq!(changed(&s), [false, false]);
    assert!(is_not_found(&s.run(CommandRequest::of::<DismissChange>(doc))));
    // Nobody watches the file of a closed document
    s.run(CommandRequest::of::<CloseAll>(())).unwrap();
    s.k.platform.files.touch(WORD);
    assert!(s.k.settle().unwrap().is_empty());
}

// Ported: $SRC packages/core/test/services/pdf-kind.test.ts "[F-PDF-01] opens a PDF into the viewer snapshot with its page count and paper"
// Ported: $SRC packages/core/test/services/vector-kind.test.ts "[F-VEC-01] opens a vector document into the viewer snapshot with its artboard count and paper"
// Ported: $SRC packages/core/test/services/design-kind.test.ts "[F-FIG-01] opens a design into the viewer snapshot with its screen count and paper"
#[test]
fn pdf_vector_and_design_open_with_their_count_and_paper() {
    type Made = fn(u32) -> FakePaged;
    // A real file of each kind, so that its content is recognised
    let cases: [(&str, DocumentKind, &str, Made); 3] = [
        ("report.pdf", DocumentKind::Pdf, "pdf/a-ee2748ae.pdf", FakePaged::pdf),
        ("poster.vectorcraft", DocumentKind::Vector, "vector/a-0160373c.vectorcraft", FakePaged::vector),
        ("ridgeline.figcraft", DocumentKind::Design, "design/a-3b60b701.figcraft", FakePaged::design),
    ];
    for (name, kind, bytes, make) in cases {
        let fake = make(2);
        let recorded = fake.recorded.clone();
        let mut s = Setup::with(limits(), move |_| Ok(fake.open()));
        s.k.platform.files.add("/x/file", name, &corpus(bytes));
        // The path says nothing about the kind
        s.open(&["/x/file"]);
        let document = s.only();
        assert_eq!((document.kind, document.count), (kind, 2), "{name}");
        // The paper is all these kinds take from the preferences
        assert_eq!(document.view.map(|v| v.paper), Some(PaperTheme::Light));
        assert_eq!(recorded.papers(), [PdfView { paper: PaperTheme::Light }]);
        assert_eq!(s.recents(), [(name.to_owned(), Some(kind))]);
    }
}

#[test]
fn a_word_document_opens_with_the_saved_view() {
    let fake = FakePaged::word(1);
    let recorded = fake.recorded.clone();
    let mut s = Setup::with(limits(), move |_| Ok(fake.open()));
    // Preferences that differ from the defaults
    let patch = json!({ "showMarkup": false, "showFieldCodes": true, "paper": "sepia" });
    s.run(CommandRequest::named("settings.load", Value::Null)).unwrap();
    s.run(CommandRequest::named("settings.update", patch)).unwrap();
    s.open(&[WORD]);
    // As pages, whatever the last document was shown as
    let paper = PaperTheme::Sepia;
    let view = WordView { mode: WordMode::Print, markup: false, field_codes: true, paper, web_width_pt: None };
    assert_eq!((recorded.word_views(), s.only().view), (vec![view], Some(view)));
}

#[test]
fn slides_have_a_size_and_no_view() {
    let mut s = Setup::new();
    s.open(&[SLIDES, SHEET]);
    let documents = s.documents();
    assert_eq!((documents.list[0].count, documents.list[0].view), (3, None));
    // Wider than high, for the frames of the thumbnails
    assert!(documents.list[0].slide_size.is_some_and(|size| size.w > size.h));
    assert_eq!((documents.list[1].slide_size, documents.list[1].view), (None, None));
}

#[test]
fn the_engine_gets_the_bytes_the_name_the_limits_and_the_local_time() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let keep = seen.clone();
    let mut s = Setup::with(limits(), move |request| {
        // What crosses the border to the engine
        keep.lock().unwrap().push(request.clone());
        by_name(request)
    });
    s.open(&[WORD]);
    let seen = seen.lock().unwrap();
    // No path among it
    let request = &seen[0];
    assert_eq!((request.name.as_str(), &*request.bytes), ("a.docx", &*corpus("word/a-ab5c44b9.docx")));
    assert_eq!((request.limits, request.today, request.password.is_some()), (limits(), FAKE_LOCAL, false));
}

/// Sends what features send that made the handle lay out.
fn refresh(s: &mut Setup, view: Option<WordView>, is_stale: bool) {
    let doc = s.id(0);
    s.run(CommandRequest::of::<AskRefresh>(RefreshParams { doc, view, is_stale })).unwrap();
}

// Ported: $SRC packages/core/test/services/memory.test.ts "[F-VIEWER-16] a warning that layout adds reaches the snapshot as a late warning, once, after the sizes are asked for"
#[test]
fn a_warning_found_by_layout_is_a_late_one() {
    let fake = FakePaged::word(3);
    let warnings = fake.warnings.clone();
    let mut s = Setup::with(limits(), move |_| Ok(fake.open()));
    s.open(&[WORD]);
    let first = s.only();
    assert_eq!((first.warnings.len(), first.late_warnings.len(), s.dialog()), (0, 0, None));
    // Laying out found something: no dialog, a late warning
    let cut = Warning { code: WarningCode::PagesTruncated, count: 1 };
    warnings.lock().unwrap().push(cut);
    refresh(&mut s, None, false);
    let second = s.only();
    assert_eq!((second.warnings.as_slice(), second.late_warnings.as_slice()), (&[cut][..], &[cut][..]));
    assert_eq!((second.revision, s.dialog()), (first.revision, None));
    // Asking again changes nothing: it is the same object
    refresh(&mut s, None, false);
    assert!(Arc::ptr_eq(&second, &s.only()));
    // More warnings do not make a layout old
    assert!(s.revised.all().is_empty());
}

// Ported: $SRC packages/core/test/services/memory.test.ts "[F-VIEWER-16] a warning the open dialog already listed is not late, and a document with none stays quiet"
#[test]
fn what_the_dialog_listed_is_not_late() {
    let cut = Warning { code: WarningCode::PagesTruncated, count: 1 };
    let fake = FakePaged::word(3);
    fake.warnings.lock().unwrap().push(cut);
    let mut s = Setup::with(limits(), move |_| Ok(fake.open()));
    s.open(&[WORD]);
    // Laid out again: the same warning is no news
    refresh(&mut s, None, false);
    assert_eq!((s.only().warnings.as_slice(), s.only().late_warnings.len()), (&[cut][..], 0));
    // Without any the document stays the same object
    let mut s = Setup::new();
    s.open(&[WORD]);
    let before = s.only();
    refresh(&mut s, None, false);
    assert!(Arc::ptr_eq(&before, &s.only()));
}

// Ported: $SRC packages/core/test/services/memory.test.ts "[F-VIEWER-16] decks have no late warnings: a deck that learns of its substituted fonts as it is drawn gets no notice"
#[test]
fn only_word_and_sheets_have_late_warnings() {
    let warnings = LiveWarnings::default();
    let now = warnings.clone();
    let mut s = Setup::with(limits(), move |_| {
        let mut deck = FakeSlides::new(2, &[], &[]);
        // The warning comes after the open
        deck.warnings = now.clone();
        Ok(deck.open())
    });
    s.open(&[SLIDES]);
    let before = s.only();
    // As when a slide with other fonts is drawn
    warnings.lock().unwrap().push(Warning { code: WarningCode::FontsSubstituted, count: 2 });
    refresh(&mut s, None, false);
    assert!(Arc::ptr_eq(&before, &s.only()));
    assert!(before.warnings.is_empty() && before.late_warnings.is_empty());
}

// Ported: $SRC packages/ui-dom/test/app.test.tsx "[F-VIEWER-16] a warning that layout finds after the open dialog is shown as one notice, however many snapshots carry it"
#[test]
fn a_late_warning_is_told_once() {
    let warnings = LiveWarnings::default();
    let now = warnings.clone();
    let mut s = Setup::with(limits(), move |_| {
        let mut fake = FakePaged::word(3);
        fake.warnings = now.clone();
        Ok(fake.open())
    });
    s.open(&[WORD]);
    // Nothing to say yet
    assert!(s.cards().is_empty());
    // Laying out cuts the pages off; every later look at the document finds the same
    warnings.lock().unwrap().push(Warning { code: WarningCode::PagesTruncated, count: 1 });
    for _ in 0..3 {
        refresh(&mut s, None, false);
    }
    let card = ("a.docx".to_owned(), "Only the first pages are shown.".to_owned());
    assert_eq!((s.cards(), s.dialog()), (vec![card], None));
    // Named after its document, with no dialog over the page
    let shown = s.k.kernel.read().slice::<Notifications>().unwrap().items[0].clone();
    assert_eq!((shown.level, shown.count), (NotificationLevel::Warning, 1));
    // Another kind later: only that one is told, the first is not counted again
    warnings.lock().unwrap().push(Warning { code: WarningCode::ImageSkipped, count: 1 });
    refresh(&mut s, None, false);
    let counts: Vec<_> =
        s.k.kernel.read().slice::<Notifications>().unwrap().items.iter().map(|card| card.count).collect();
    assert_eq!(counts, [1, 1]);
}

// Ported: $SRC packages/ui-dom/test/app.test.tsx "[F-VIEWER-16] a sheet that cannot be read when it is first shown is a notice, and a second such sheet is a new one"
#[test]
fn each_sheet_that_cannot_be_shown_is_news() {
    let skipped = |count| vec![Warning { code: WarningCode::SheetSkipped, count }];
    let warnings = LiveWarnings::default();
    let now = warnings.clone();
    let mut s = Setup::with(limits(), move |_| {
        let mut sheet = FakeSheet::default();
        sheet.warnings = now.clone();
        Ok(sheet.open())
    });
    // Its other sheets are read only when they are shown
    s.open(&[SHEET]);
    // Shown twice, told once
    *warnings.lock().unwrap() = skipped(1);
    refresh(&mut s, None, false);
    refresh(&mut s, None, false);
    let card = |message: &str| ("b.xlsx".to_owned(), message.to_owned());
    assert_eq!(s.cards(), [card("1 sheet couldn't be shown.")]);
    // The next one
    *warnings.lock().unwrap() = skipped(2);
    refresh(&mut s, None, false);
    assert_eq!(s.cards(), [card("1 sheet couldn't be shown."), card("2 sheets couldn't be shown.")]);
    assert_eq!(s.dialog(), None);
}

#[test]
fn a_sheet_reports_only_the_sheets_skipped_since_the_dialog() {
    let skipped = |count| Warning { code: WarningCode::SheetSkipped, count };
    let warnings = Arc::new(Mutex::new(vec![skipped(1)]));
    let now = warnings.clone();
    let mut s = Setup::with(limits(), move |_| {
        let mut sheet = FakeSheet::default();
        sheet.warnings = now.clone();
        Ok(sheet.open())
    });
    // One was skipped at once, and the dialog said so
    s.open(&[SHEET]);
    assert!(s.only().late_warnings.is_empty());
    // Two more sheets could not be read when they were shown first; another warning is not told late
    *warnings.lock().unwrap() = vec![skipped(3), Warning { code: WarningCode::ImageSkipped, count: 1 }];
    refresh(&mut s, None, false);
    assert_eq!(s.only().late_warnings, [skipped(2)]);
}

#[test]
fn a_refresh_shows_the_view_and_counts_the_revision() {
    let mut s = Setup::new();
    s.open(&[WORD]);
    // What the user chose for this document
    let view = WordView { mode: WordMode::Web, web_width_pt: Some(400.0), ..s.only().view.unwrap() };
    refresh(&mut s, Some(view), true);
    assert_eq!((s.only().view, s.only().revision), (Some(view), 1));
    refresh(&mut s, None, true);
    assert_eq!((s.only().view, s.only().revision), (Some(view), 2));
    // Counts alone make nothing stale; each revision is told once
    refresh(&mut s, None, false);
    assert_eq!((s.only().revision, s.revised.all()), (2, vec![DocumentRevised(s.id(0)); 2]));
    // One that is gone cannot be asked
    let doc = DocId(999);
    let asked = s.k.run(CommandRequest::of::<AskRefresh>(RefreshParams { doc, view: None, is_stale: true })).unwrap();
    assert!(is_not_found(&asked[1].result));
}

// Ported: $SRC packages/react/test/react.test.ts "[F-REACT-03] subscribes before asking and never goes back to an older snapshot"
#[test]
fn the_state_only_moves_forward() {
    let mut s = Setup::new();
    // A view taken early keeps what it showed; a later one is never older
    let before = s.k.kernel.read();
    // Everything between them happened on the kernel
    s.open(&[WORD]);
    let after = s.k.kernel.read();
    assert!(after.version() > before.version());
    assert!(before.slice::<OpenDocuments>().unwrap().list.is_empty());
    assert_eq!(after.slice::<OpenDocuments>().unwrap().list.len(), 1);
}

// Ported: $SRC packages/react/test/react.test.ts "[F-PERF-19] a snapshot that only moves the index keeps every document object, the list, the view, the recents and the capabilities"
// Ported: $SRC packages/react/test/snapshot-hooks.test.tsx "[F-PERF-19] returns the same object when only the index progress changed, and a new one when the document did"
// Ported: $SRC packages/react/test/react.test.ts "[F-PERF-19] shareStructure treats a missing key and an undefined one alike, and compares nested arrays element by element"
#[test]
fn a_change_elsewhere_keeps_every_document_object() {
    let mut s = Setup::new();
    s.open(&[WORD, SHEET]);
    let before = s.documents();
    // A setting, a panel and a failed open are none of the documents' business
    s.run(CommandRequest::named("interaction.showPanel", json!("properties"))).unwrap();
    s.open(&["/gone.docx"]);
    // The shell compares pointers to know what to draw
    let after = s.documents();
    assert!(before.list.iter().zip(&after.list).all(|(a, b)| Arc::ptr_eq(a, b)));
    assert_eq!(before.active, after.active);
}

// Ported: $SRC packages/react/test/react.test.ts "[F-PERF-19] a document that changed gets a new object while its neighbours keep theirs, and a removed one disappears"
#[test]
fn a_change_of_one_document_leaves_the_others_alone() {
    let mut s = Setup::new();
    s.open(&[WORD, SHEET]);
    let before = s.documents();
    // News about the second one only
    s.k.platform.files.touch(SHEET);
    s.k.settle().unwrap();
    let after = s.documents();
    assert!(Arc::ptr_eq(&before.list[0], &after.list[0]));
    assert!(!Arc::ptr_eq(&before.list[1], &after.list[1]));
    // The view that was taken before still shows the old one
    assert!(!before.list[1].changed_on_disk && after.list[1].changed_on_disk);
    s.run(CommandRequest::of::<Close>(before.list[1].id)).unwrap();
    assert!(Arc::ptr_eq(&before.list[0], &s.only()));
}

// Ported: $SRC packages/react/test/react.test.ts "[F-PERF-19] a failed open is never shared: each snapshot that carries it is a new occurrence"
#[test]
fn the_same_failure_twice_is_two_failures() {
    let mut s = Setup::with(limits(), |_| Err(EngineError::CorruptDocument { reason: "x".into() }));
    s.open(&[WORD]);
    let first = s.state().failure.unwrap();
    // It fails in the same way
    s.run(CommandRequest::of::<Retry>(())).unwrap();
    let second = s.state().failure.unwrap();
    assert_eq!((first.file_name.as_str(), &first.error), (second.file_name.as_str(), &second.error));
    // Equal messages, and still the view can tell them apart
    assert_ne!(first, second);
}

// Ported: $SRC apps/desktop/test/masked-viewer.test.ts "[F-DESK-120] the renderer sees tokens instead of paths, in snapshots and in pushed changes"
// Ported: $SRC apps/desktop/test/masked-viewer.test.ts "[F-DESK-120] a token opens the real file, an unknown token is refused, and other calls pass straight through"
#[test]
fn nothing_that_can_be_read_holds_a_path() {
    let fails = |r: &EngineOpenRequest| {
        if r.name == "c.pptx" { Err(EngineError::CorruptDocument { reason: "x".into() }) } else { by_name(r) }
    };
    let mut s = Setup::with(limits(), fails);
    // One document, one failure, recent files; all in folders of "someone"
    s.open(&[WORD, SLIDES]);
    let read = s.k.kernel.read();
    let documents = read.slice::<OpenDocuments>().unwrap();
    let mut shown = format!("{:?} {:?}", read.slice::<OpenState>(), read.slice::<RecentFiles>());
    for d in &documents.list {
        shown += &format!("{:?} {:?} {:?} {:?}", d.name, d.info, d.warnings, d.missing_fonts);
    }
    assert!(shown.contains("a.docx") && shown.contains("c.pptx"), "{shown}");
    let lines = format!("{:?}", s.k.platform.log.lines());
    // The folders stand for any path
    for text in [&shown, &lines] {
        assert!(!text.contains("someone") && !text.contains("secret"), "{text}");
    }
    // The log names neither a file; the token opens the real one
    assert!(!lines.contains("a.docx") && !lines.contains("c.pptx"), "{lines}");
    let token = read.slice::<RecentFiles>().unwrap().0[0].source_id.clone();
    s.run(CommandRequest::named("recents.open", json!(token))).unwrap();
    assert_eq!(s.reads().last().map(String::as_str), Some(WORD));
}

#[test]
fn a_file_is_shown_by_its_name_before_it_was_looked_at() {
    let mut s = Setup::new();
    // The command alone: the job that looks at the file has not been heard of yet
    let open = CommandRequest::of::<Open>(OpenParams { paths: vec![WORD.into()] });
    s.k.kernel.dispatch(open, Origin::Ui).unwrap();
    let names: Vec<String> = s.state().opening.into_iter().map(|opening| opening.file_name).collect();
    assert_eq!(names, ["a.docx"]);
}

#[test]
fn the_log_names_the_ending_the_kind_and_the_size() {
    let mut s = Setup::new();
    // A name that nobody else should read
    s.k.platform.files.add("/x/My diary.bin", "My diary.bin", b"\x01\x02\x00");
    s.open(&[WORD, "/x/My diary.bin"]);
    let lines: Vec<String> = s.k.platform.log.lines().into_iter().map(|(_, line)| line).collect();
    // One line per file
    let size = corpus("word/a-ab5c44b9.docx").len();
    let opened = lines.iter().find(|l| l.starts_with("document opened")).unwrap();
    assert!(opened.contains("Word") && opened.contains(".docx") && opened.contains(&size.to_string()), "{opened}");
    let failed = lines.iter().find(|l| l.starts_with("open failed")).unwrap();
    assert!(failed.contains(".bin") && !failed.contains("diary"), "{failed}");
}

// Ported: $SRC apps/desktop/test/masked-viewer.test.ts "[F-DESK-120] launch and drop paths are filtered: absolute, supported extension, bounded"
#[test]
fn paths_from_outside_are_filtered() {
    let list = |paths: &[&str]| paths.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>();
    let given = ["/a/b.docx", "/a/b.XLSX", "/a/c.pptx", "relative.docx", "/a/b.exe", "/a/noext", "/a/d.csv", ""];
    assert_eq!(openable_paths(&list(&given)), ["/a/b.docx", "/a/b.XLSX", "/a/c.pptx", "/a/d.csv"]);
    // Formats that are known and not read pass: the user is told what to do
    assert_eq!(openable_paths(&list(&["/a/old.ppt", "/a/x.odp"])), ["/a/old.ppt", "/a/x.odp"]);
    let many: Vec<String> = (0..200).map(|i| format!("/a/{i}.docx")).collect();
    assert_eq!(openable_paths(&many), many[..64]);
}

#[test]
fn only_what_comes_from_outside_is_filtered() {
    let paths = || OpenParams { paths: vec!["/x/notes".into()] };
    // A path without an ending, which no drop may open
    for origin in [Origin::Drop, Origin::Launch, Origin::SecondInstance] {
        let mut s = Setup::new();
        s.k.platform.files.add("/x/notes", "notes.txt", b"hello");
        s.k.kernel.inbox().post(CommandRequest::of::<Open>(paths()), origin);
        s.k.settle().unwrap();
        assert_eq!((s.tabs().len(), s.failure()), (0, None), "{origin:?}");
        // The user chose this one in the picker
        s.open(&["/x/notes"]);
        assert_eq!(s.tabs(), ["notes.txt*"]);
    }
}

#[test]
fn cancelling_while_the_engine_opens_ends_the_whole_request() {
    let begun = Arc::new(AtomicBool::new(false));
    let mut s = Setup::engine(limits(), blocking(&begun));
    let paths = vec![WORD.into(), SHEET.into()];
    s.k.kernel.inbox().post(CommandRequest::of::<Open>(OpenParams { paths }), Origin::Ui);
    pump_until(&mut s, &begun);
    // Shown while it opens, one file at a time
    let opening = s.state().opening;
    assert_eq!((opening.len(), opening[0].file_name.as_str()), (1, "a.docx"));
    s.run(CommandRequest::of::<CancelOpen>(opening[0].id)).unwrap();
    // No failure, no document, and the second file is not begun
    assert_eq!((s.state(), s.tabs().len()), (OpenState::default(), 0));
    assert_eq!(s.engine.opened(), ["a.docx"]);
    assert!(s.recents().is_empty());
}

#[test]
fn cancelling_while_the_file_is_read_opens_nothing() {
    let mut s = Setup::new();
    s.k.kernel.inbox().post(CommandRequest::of::<Open>(OpenParams { paths: vec![WORD.into()] }), Origin::Ui);
    // Pumped until the read was started; its answer is not taken in yet
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while s.reads().is_empty() {
        assert!(std::time::Instant::now() < end, "the file was not read");
        s.k.kernel.pump();
        std::thread::yield_now();
    }
    let id = s.state().opening[0].id;
    // The cancel is queued first or the answer is: neither may open the document
    s.run(CommandRequest::of::<CancelOpen>(id)).unwrap();
    assert_eq!((s.state(), s.tabs().len()), (OpenState::default(), 0));
}

#[test]
fn an_answer_after_a_cancel_opens_nothing() {
    let size = corpus("word/a-ab5c44b9.docx").len() as u64;
    // Both questions: the large file, then the password
    let mut s = Setup::with(OpenLimits { soft_file_bytes: size - 1, ..limits() }, protected);
    // The first question outlives its open
    s.open(&[WORD]);
    s.run(CommandRequest::of::<CancelOpen>(s.state().opening[0].id)).unwrap();
    s.answer(Some(DialogAnswer::Yes(true)));
    assert!(s.reads().is_empty());
    s.open(&[WORD]);
    s.answer(Some(DialogAnswer::Yes(true)));
    s.run(CommandRequest::of::<CancelOpen>(s.state().opening[0].id)).unwrap();
    s.password("pw");
    assert_eq!((s.state(), s.tabs().len(), s.engine.opened().len()), (OpenState::default(), 0, 1));
}

#[test]
fn the_time_in_front_of_a_question_does_not_count() {
    let mut s = Setup::with(OpenLimits { max_open_millis: 5_000, ..limits() }, protected);
    s.open(&[WORD]);
    // The user looks for the password for an hour
    s.k.advance(Duration::from_secs(3600)).unwrap();
    assert!(matches!(s.dialog(), Some(Dialog::Password { .. })) && s.failure().is_none());
    s.password("pw");
    assert_eq!(s.tabs(), ["a.docx*"]);
    // Nor does the deadline of an open that has ended come back
    s.k.advance(Duration::from_secs(3600)).unwrap();
    assert_eq!((s.tabs(), s.failure()), (vec!["a.docx*".to_owned()], None));
}

#[test]
fn a_new_engine_closes_every_document_of_the_old_one() {
    let mut s = Setup::new();
    s.open(&[WORD, SHEET]);
    // What the engine feature sends after a crash
    s.run(CommandRequest::of::<Crash>(())).unwrap();
    assert_eq!((s.tabs().len(), s.documents().active, s.closed.all().len()), (0, None, 2));
}

#[test]
fn an_engine_that_has_not_started_is_said_so() {
    let mut s = Setup::new();
    // A file that is fine
    let platform = FakePlatform::default();
    platform.files.add(WORD, "a.docx", &corpus("word/a-ab5c44b9.docx"));
    // No capabilities yet
    let builder = TestKernelBuilder::default().platform(platform).feature(DocumentsFeature::new(limits()));
    s.k = builder.feature(SettingsFeature).feature(RecentsFeature).build().unwrap();
    s.open(&[WORD]);
    assert_eq!(s.failure().as_deref(), Some("error.engine-unavailable"));
}

#[test]
fn only_its_own_jobs_and_questions_move_an_open_on() {
    let mut s = Setup::new();
    // From the UI none of these is allowed, whatever it says
    let steps = [
        ("documents.looked", json!({ "attempt": 1 })),
        ("documents.read", json!({ "attempt": 1 })),
        ("documents.opened", json!({ "attempt": 1 })),
        ("documents.confirmed", json!({ "attempt": 1, "answer": true })),
        ("documents.password", json!({ "attempt": 1, "answer": "x" })),
        ("documents.timedOut", json!(1)),
        ("documents.changed", json!(1)),
        ("documents.refresh", json!({ "doc": 1 })),
        ("documents.refreshed", json!({ "doc": 1 })),
        ("documents.engineLost", Value::Null),
    ];
    // A bad parameter would be another error, and none may succeed
    for (id, params) in steps {
        // No origin but the feature's own work
        let result = s.run(CommandRequest::named(id, params));
        assert!(matches!(result, Err(CommandError::Forbidden { .. })), "{id}: {result:?}");
    }
}

/// The real engine behind the pipes of a child process, on a thread of this one.
struct ThreadHost;

struct Thread;

impl EngineProcess for Thread {
    fn id(&self) -> u32 {
        0
    }

    fn kill(&self) -> Result<(), EngineError> {
        Ok(())
    }
}

impl EngineHost for ThreadHost {
    fn spawn(&self, on_exit: ExitListener) -> Result<EngineChild, EngineError> {
        // What it is told and what it answers
        let (engine_in, to_engine) = pipe().unwrap();
        let (from_engine, engine_out) = pipe().unwrap();
        std::thread::spawn(move || {
            let engine = RustEngine::new();
            serve(&engine, &EngineStats::default, engine_in, engine_out, move || on_exit(EngineExit::Code(0)));
        });
        // It ends when the pipes close
        Ok(EngineChild {
            to_engine: Box::new(to_engine),
            from_engine: Box::new(from_engine),
            process: Box::new(Thread),
        })
    }
}

#[test]
fn a_text_file_opens_through_the_remote_engine() {
    let platform = FakePlatform::default();
    platform.files.add("/x/notes.txt", "notes.txt", b"Hello from another process");
    let engine = Arc::new(RemoteEngine::new(Arc::new(ThreadHost), platform.clock.clone()));
    // The app as the composition root puts it together
    let builder = TestKernelBuilder::default().platform(platform).engine(engine.clone());
    let builder = builder.feature(EngineFeature { engine: engine.clone() }).feature(DocumentsFeature::new(limits()));
    let mut k = builder.feature(InteractionFeature).feature(SettingsFeature).feature(RecentsFeature).build().unwrap();
    engine.report_to(k.kernel.inbox());
    k.kernel.inbox().post(CommandRequest::of::<Start>(()), Origin::Launch);
    k.settle().unwrap();
    // From the path to the text on the page
    k.run(CommandRequest::of::<Open>(OpenParams { paths: vec!["/x/notes.txt".into()] })).unwrap();
    let read = k.kernel.read();
    assert_eq!(read.slice::<OpenState>(), Some(&OpenState::default()));
    let document = read.slice::<OpenDocuments>().unwrap().list[0].clone();
    assert_eq!((document.kind, document.count, document.info.source_format.as_str()), (DocumentKind::Word, 1, "txt"));
    // The handle works across the pipes too
    let handle = document.handle.lock();
    let EngineDocument::Word(word) = &*handle else { panic!("not a Word document") };
    assert_eq!(word.text(None), "Hello from another process");
}
