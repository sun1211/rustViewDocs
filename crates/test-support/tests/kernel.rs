//! The test kernel itself: chosen features, fake platform, fake or real engine, and "settled".
// Helpers outside #[test] functions unwrap too: a failure there is a failing test
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::json;
use vd_contracts::{CivilDateTime, DocumentEngine, DocumentKind, EngineDetection, EngineError, EngineOpenRequest};
use vd_engine::RustEngine;
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::{Command, CommandError, CommandRequest, Ctx, Event, Feature, InstallError, Installer, JobSpec, Pool};
use vd_test_support::fixtures;
use vd_test_support::kernel::{FakeEngine, TestKernelBuilder};

#[derive(Clone, Debug, PartialEq)]
struct Opened(String);
impl Event for Opened {}

/// Opens the bytes of a file of the fake platform in the engine, as a job.
struct Open;
impl Command for Open {
    const ID: &'static str = "probe.open";
    type Params = String;
    type Output = ();
    fn run(ctx: &mut Ctx<'_>, path: String) -> Result<(), CommandError> {
        let run = Box::new(move |env: &vd_kernel::JobEnv<'_>| {
            let result = env.platform.files.describe(path.as_ref()).and_then(|file| {
                // Read-only and capped, as the open pipeline will do
                let bytes = env.platform.files.read(&file, 1 << 20, env.cancel)?;
                let today = CivilDateTime { year: 2026, month: 1, day: 1, hour: 0, minute: 0, second: 0 };
                let limits = limits_for(LimitsProfile::Desktop);
                // The engine gets a name and bytes, never the path
                let request = EngineOpenRequest { name: file.name, bytes: bytes.into(), password: None, limits, today };
                env.engine.open(request, env.cancel)
            });
            // What the test looks at: the kind, or the error's name
            let text = match result {
                Ok(vd_contracts::EngineDocument::Word(word)) => format!("word, {} page(s)", word.page_count()),
                Ok(_) => "another kind".into(),
                Err(error) => error.kind().into(),
            };
            CommandRequest::of::<Finished>(Finish { text })
        });
        ctx.start_job(JobSpec { pool: Pool::Io, key: None, name: "open", run });
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Finish {
    text: String,
}
struct Finished;
impl Command for Finished {
    const ID: &'static str = "probe.finished";
    type Params = Finish;
    type Output = ();
    fn run(ctx: &mut Ctx<'_>, params: Finish) -> Result<(), CommandError> {
        ctx.emit(Opened(params.text));
        Ok(())
    }
}

struct ProbeFeature;
impl Feature for ProbeFeature {
    fn id(&self) -> &'static str {
        "probe"
    }
    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        installer.command::<Open>()?;
        installer.command::<Finished>()
    }
}

/// Opens one file and returns what was recorded.
fn open_with(engine: Arc<dyn DocumentEngine>, name: &str, bytes: &[u8]) -> Vec<Opened> {
    let mut builder = TestKernelBuilder::default().feature(ProbeFeature).engine(engine);
    let opened = builder.record::<Opened>();
    let mut k = builder.build().unwrap();
    // The file exists only in the fake platform
    k.platform.files.add("/f", name, bytes);
    let outcomes = k.run(CommandRequest::named("probe.open", json!("/f"))).unwrap();
    // The command and the completion of its job, both successful
    assert_eq!(
        outcomes.iter().map(|o| (o.id.as_str(), o.result.is_ok())).collect::<Vec<_>>(),
        [("probe.open", true), ("probe.finished", true)]
    );
    opened.all()
}

#[test]
fn a_command_reaches_the_real_engine_through_a_job_and_settles_after_its_completion() {
    let bytes = std::fs::read(fixtures().join("corpus/word/Quarterly report-e3bed78d.docx")).unwrap();
    assert_eq!(open_with(Arc::new(RustEngine::new()), "a.docx", &bytes), [Opened("word, 8 page(s)".into())]);
}

#[test]
fn the_real_engine_answers_an_empty_file_with_its_typed_error() {
    assert_eq!(open_with(Arc::new(RustEngine::new()), "a.docx", b""), [Opened("unsupported-format".into())]);
}

#[test]
fn a_fake_engine_answers_what_the_test_scripted_and_records_the_calls() {
    let engine = Arc::new(FakeEngine::default().with_open(|request, _cancel| {
        // Only the name decides here; the fake reads no bytes
        if request.name == "locked.pdf" { Err(EngineError::NeedsPassword) } else { Err(EngineError::Permission) }
    }));
    assert_eq!(open_with(engine.clone(), "locked.pdf", b"x"), [Opened("needs-password".into())]);
    assert_eq!(open_with(engine.clone(), "other.pdf", b"x"), [Opened("permission".into())]);
    assert_eq!(engine.opened(), ["locked.pdf", "other.pdf"]);
    // Without a script nothing opens
    assert_eq!(open_with(Arc::new(FakeEngine::default()), "a.pdf", b"x"), [Opened("unsupported-format".into())]);
}

#[test]
fn a_fake_engine_detects_by_name_and_keeps_the_ids_of_fonts() {
    let detection = EngineDetection { kind: DocumentKind::Pdf, format: "pdf".into(), encrypted: false };
    let engine = FakeEngine::default().with_detection("a.pdf", detection.clone());
    // A name without an entry is no document
    assert_eq!((engine.detect(b"", "a.pdf"), engine.detect(b"", "b.pdf")), (Some(detection), None));
    let font = vd_contracts::FontFile {
        id: "inter".into(),
        family: "Inter".into(),
        style: vd_contracts::FontStyle::Regular,
        bytes: Arc::from([]),
    };
    // Ids only: a test compares names, not font bytes
    engine.register_fonts(&[font]).unwrap();
    assert_eq!(engine.fonts(), ["inter"]);
}
