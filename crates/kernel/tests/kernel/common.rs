//! One small feature the kernel tests share. `note.*` writes its own slices and asks for whatever a test needs.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use vd_contracts::DocId;
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Event, Feature, InstallError, Installer, JobEnv, JobKey,
    JobSpec, Kernel, Message, Origins, Outcome, Pool, ReadView,
};
use vd_test_support::kernel::{TestKernel, TestKernelBuilder};

/// App state of the test feature: the texts in the order they were written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes(pub Vec<String>);

/// State per document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page(pub u32);

#[derive(Clone, Debug, PartialEq)]
pub struct Written(pub String);
impl Event for Written {}

pub type Script = Arc<dyn Fn(&mut Ctx<'_>) -> Result<(), CommandError> + Send + Sync>;

/// Runs a closure as a command, so each test shows what its command does.
pub struct Scripted;

#[derive(Default, Serialize, Deserialize)]
pub struct ScriptedParams {
    #[serde(skip)]
    pub script: Option<Script>,
}

impl Command for Scripted {
    const ID: &'static str = "note.script";
    type Params = ScriptedParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, params: ScriptedParams) -> Result<(), CommandError> {
        // Without a script there is nothing to do: that is the case of a request that came as JSON
        params.script.map_or(Ok(()), |script| script(ctx))
    }
}

/// Appends a text; "off" is refused as disabled and "bad" fails after everything was written.
pub struct Add;

pub fn off() -> Message {
    Message { key: "test.off".into(), params: Vec::new() }
}

impl Command for Add {
    const ID: &'static str = "note.add";
    type Params = String;
    type Output = usize;

    fn enabled(_view: &ReadView, text: &String) -> Result<(), Message> {
        if text == "off" { Err(off()) } else { Ok(()) }
    }

    fn run(ctx: &mut Ctx<'_>, text: String) -> Result<usize, CommandError> {
        // The origin is kept with the text, so a test sees which door it came through
        let line = format!("{text}@{:?}", ctx.origin());
        ctx.emit(Written(text));
        let notes = ctx.slice_mut::<Notes>()?;
        notes.0.push(line);
        Ok(notes.0.len())
    }
}

/// A completion only a job may send.
pub struct Done;

impl Command for Done {
    const ID: &'static str = "note.done";
    type Params = String;
    type Output = ();

    fn metadata() -> CommandMeta {
        CommandMeta { origins: Origins::Only(&[vd_contracts::Origin::Job]), ..CommandMeta::default() }
    }

    fn run(ctx: &mut Ctx<'_>, text: String) -> Result<(), CommandError> {
        ctx.slice_mut::<Notes>()?.0.push(text);
        Ok(())
    }
}

pub struct NoteFeature;

impl Feature for NoteFeature {
    fn id(&self) -> &'static str {
        "note"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // State first, then the commands that write it
        installer.slice(Notes::default())?;
        installer.document_slice(Page(1))?;
        installer.command::<Scripted>()?;
        installer.command::<Add>()?;
        installer.command::<Done>()
    }
}

pub fn kernel() -> TestKernel {
    TestKernelBuilder::default().feature(NoteFeature).build().unwrap()
}

pub fn script(run: impl Fn(&mut Ctx<'_>) -> Result<(), CommandError> + Send + Sync + 'static) -> CommandRequest {
    CommandRequest::of::<Scripted>(ScriptedParams { script: Some(Arc::new(run)) })
}

pub fn add(text: &str) -> CommandRequest {
    CommandRequest::of::<Add>(text.to_owned())
}

pub fn notes(kernel: &TestKernel) -> Vec<String> {
    kernel.kernel.read().slice::<Notes>().unwrap().0.clone()
}

pub fn page(kernel: &TestKernel, doc: DocId) -> Option<u32> {
    kernel.kernel.read().document::<Page>(doc).map(|page| page.0)
}

/// A job that does `work` and completes with its text.
pub fn job(
    key: Option<&str>,
    pool: Pool,
    work: impl Fn(&JobEnv<'_>) -> String + Send + Sync + Clone + 'static,
) -> CommandRequest {
    // Without a key the job stands alone
    let key = key.map(|key| JobKey(key.to_owned()));
    script(move |ctx| {
        // A script may run more than once in principle, so the work is cloned into the job
        let work = work.clone();
        let run = Box::new(move |env: &JobEnv<'_>| CommandRequest::of::<Done>(work(env)));
        ctx.start_job(JobSpec { pool, key: key.clone(), name: "test", run });
        Ok(())
    })
}

pub fn failures(outcomes: &[Outcome]) -> Vec<(String, CommandError)> {
    outcomes.iter().filter_map(|o| o.result.clone().err().map(|e| (o.id.clone(), e))).collect()
}

/// Longest wait for something that must happen: a broken kernel fails a test instead of hanging it.
pub const WAIT: Duration = Duration::from_secs(10);

/// Pumps a kernel that has no test kernel around it.
pub fn settle(kernel: &mut Kernel) {
    let start = Instant::now();
    while !kernel.is_settled() {
        // Pumping again and again is enough for a test; the app waits for `wake`
        assert!(start.elapsed() < WAIT, "the kernel did not settle");
        kernel.pump();
    }
}
