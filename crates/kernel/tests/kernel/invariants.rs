//! One test or more per invariant of ARCHITECTURE §20 that the kernel guarantees: I1, I2, I3, I6, I9.

use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use serde::Serialize;
use serde_json::json;
use vd_contracts::{EngineError, Origin};
use vd_kernel::{
    Command, CommandError, CommandRequest, Ctx, Effect, Feature, InstallError, Installer, JobKey, Pool, ReadView,
};
use vd_test_support::kernel::TestKernelBuilder;

use crate::common::{Add, NoteFeature, Notes, Page, WAIT, Written, add, job, kernel, notes, off, page, script};

const ALL_ORIGINS: [Origin; 14] = [
    Origin::Ui,
    Origin::Shortcut,
    Origin::Menu,
    Origin::Drop,
    Origin::Launch,
    Origin::SecondInstance,
    Origin::Watcher,
    Origin::Power,
    Origin::Timer,
    Origin::Control,
    Origin::Job,
    Origin::EngineExit,
    Origin::Command,
    Origin::Event,
];

#[test]
fn i1_the_store_changes_only_when_a_command_commits() {
    let mut k = kernel();
    let before = k.kernel.read();
    assert_eq!(before.version(), 0);
    // Posting, checking and looking change nothing
    k.kernel.inbox().post(add("a"), Origin::Ui);
    assert_eq!(k.kernel.check(add("b"), Origin::Ui), Ok(()));
    assert_eq!((k.kernel.read().version(), notes(&k)), (0, vec![]));
    assert!(!k.kernel.is_settled(), "mail waits");
    // One command, one version
    k.settle().unwrap();
    assert_eq!((k.kernel.read().version(), notes(&k)), (1, vec!["a@Ui".to_owned()]));
    // A view that was taken before keeps showing the old state (I7: drawing sees one version)
    assert_eq!((before.version(), before.slice::<Notes>().unwrap().0.len()), (0, 0));
}

#[test]
fn i1_a_document_belongs_to_the_store_from_create_to_close() {
    let mut k = kernel();
    k.run(script(|ctx| {
        // Every document starts with its own copy of the installed value
        let (first, second) = (ctx.create_document(), ctx.create_document());
        ctx.document_mut::<Page>(second)?.0 = 7;
        assert_eq!(ctx.document::<Page>(first)?.0, 1);
        Ok(())
    }))
    .unwrap();
    let docs: Vec<_> = k.kernel.read().documents().collect();
    assert_eq!(docs.iter().map(|doc| page(&k, *doc)).collect::<Vec<_>>(), [Some(1), Some(7)]);
    // Closing drops the slices; closing again says that nothing was there
    let last = docs[1];
    k.run(script(move |ctx| {
        assert!(ctx.close_document(last));
        assert!(!ctx.close_document(last));
        Ok(())
    }))
    .unwrap();
    assert_eq!((page(&k, last), k.kernel.read().documents().count()), (None, 1));
    // An id is never used again, so late messages cannot reach a newer document
    k.run(script(move |ctx| {
        assert_ne!(ctx.create_document(), last);
        Ok(())
    }))
    .unwrap();
    assert_eq!(k.kernel.read().documents().count(), 2);
}

/// Everything a command can ask for, so a failing one shows that all of it is dropped.
fn ask_for_everything(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    // App state, a new document and its state
    ctx.slice_mut::<Notes>()?.0.push("half".into());
    let open = ctx.create_document();
    ctx.document_mut::<Page>(open)?.0 = 99;
    // One of each kind of request
    ctx.emit(Written("event".into()));
    ctx.effect(Effect::CopyText("copied".into()));
    ctx.effect(Effect::FullScreen(true));
    ctx.enqueue(add("follow-up"));
    ctx.schedule("timer", Duration::ZERO, add("timer"));
    ctx.cancel_timer("kept");
    ctx.cancel_job(&JobKey("kept".into()));
    Ok(())
}

#[test]
fn i2_a_failed_command_leaves_state_events_jobs_timers_and_effects_as_they_were() {
    let mut builder = TestKernelBuilder::default().feature(NoteFeature);
    let events = builder.record::<Written>();
    let mut k = builder.build().unwrap();
    // A timer and a running job that the failing command tries to cancel
    let (open_gate, gate) = mpsc::channel::<()>();
    let gate = Arc::new(Mutex::new(gate));
    k.kernel
        .dispatch(
            job(Some("kept"), Pool::Io, move |env| {
                gate.lock().unwrap().recv_timeout(WAIT).unwrap();
                format!("job cancelled: {}", env.cancel.is_cancelled())
            }),
            Origin::Ui,
        )
        .unwrap();
    k.kernel
        .dispatch(
            script(|ctx| {
                ctx.schedule("kept", Duration::from_secs(5), add("kept timer"));
                Ok(())
            }),
            Origin::Ui,
        )
        .unwrap();
    // From here on nothing may change
    let version = k.kernel.read().version();

    // Writes and asks for everything, and fails at the very end
    let failed = k.kernel.dispatch(
        script(|ctx| {
            ask_for_everything(ctx)?;
            Err(EngineError::Permission.into())
        }),
        Origin::Ui,
    );
    assert_eq!(failed.unwrap_err().kind(), "failed");
    // Nothing is visible, now or after everything ran
    open_gate.send(()).unwrap();
    k.settle().unwrap();
    assert_eq!(k.kernel.read().version(), version + 1, "only the job's completion committed");
    assert_eq!(notes(&k), ["job cancelled: false"]);
    assert_eq!(k.kernel.read().documents().count(), 0);
    assert_eq!((events.all(), k.platform.clipboard.writes(), k.full_screen), (vec![], vec![], None));
    // The timer it tried to cancel still runs
    k.advance(Duration::from_secs(5)).unwrap();
    assert_eq!(notes(&k), ["job cancelled: false", "kept timer@Timer"]);
}

#[test]
fn i2_the_same_requests_all_arrive_when_the_command_succeeds() {
    let mut builder = TestKernelBuilder::default().feature(NoteFeature);
    let events = builder.record::<Written>();
    // The same script without the error at its end
    let mut k = builder.build().unwrap();
    k.run(script(ask_for_everything)).unwrap();
    k.settle().unwrap();
    // The mirror of the test above: without it, "nothing happened" would prove little
    assert_eq!(notes(&k), ["half", "follow-up@Command", "timer@Timer"]);
    assert_eq!(k.kernel.read().documents().count(), 1);
    let texts: Vec<String> = events.all().into_iter().map(|event| event.0).collect();
    assert_eq!(texts, ["event", "follow-up", "timer"]);
    assert_eq!((k.platform.clipboard.writes(), k.full_screen), (vec!["copied".to_owned()], Some(true)));
}

/// Fails to serialise.
struct NoText;
impl Serialize for NoText {
    fn serialize<S: serde::Serializer>(&self, _s: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("no"))
    }
}

struct BadOutput;
impl Command for BadOutput {
    const ID: &'static str = "note.badOutput";
    type Params = ();
    type Output = NoText;
    fn run(ctx: &mut Ctx<'_>, _params: ()) -> Result<NoText, CommandError> {
        ctx.slice_mut::<Flag>()?.0 = true;
        Ok(NoText)
    }
}

#[derive(Clone)]
struct Flag(bool);

struct FlagFeature;
impl Feature for FlagFeature {
    fn id(&self) -> &'static str {
        "flag"
    }
    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        installer.slice(Flag(false))?;
        installer.command::<BadOutput>()
    }
}

#[test]
fn i2_an_output_that_cannot_be_written_fails_the_command_before_the_commit() {
    let mut k = TestKernelBuilder::default().feature(FlagFeature).build().unwrap();
    // The slice was written on the draft before the output failed
    let result = k.kernel.dispatch(CommandRequest::of::<BadOutput>(()), Origin::Control);
    assert_eq!(result, Err(CommandError::Internal { detail: "output is not serialisable".into() }));
    let view: ReadView = k.kernel.read();
    assert_eq!((view.version(), view.slice::<Flag>().unwrap().0), (0, false));
}

#[test]
fn i3_every_origin_passes_the_same_checks() {
    for origin in ALL_ORIGINS {
        let mut k = kernel();
        // Unknown, bad parameters, disabled: the same answer for everyone, and nothing runs
        let unknown = k.kernel.dispatch(CommandRequest::named("note.none", json!(null)), origin);
        assert_eq!(unknown, Err(CommandError::Unknown { id: "note.none".into() }));
        let bad = k.kernel.dispatch(CommandRequest::named("note.add", json!(3)), origin);
        assert_eq!(bad, Err(CommandError::InvalidParams { id: "note.add".into() }));
        assert_eq!(k.kernel.dispatch(add("off"), origin), Err(CommandError::Disabled(off())));
        // A completion is for jobs only
        let done = k.kernel.dispatch(CommandRequest::named("note.done", json!("x")), origin);
        let forbidden = Err(CommandError::Forbidden { id: "note.done".into(), origin });
        assert_eq!(done, if origin == Origin::Job { Ok(json!(null)) } else { forbidden });
        // And an allowed command knows where it came from
        assert_eq!(k.kernel.dispatch(CommandRequest::named("note.add", json!("ok")), origin).err(), None);
        assert_eq!(notes(&k).last(), Some(&format!("ok@{origin:?}")));
    }
}

#[test]
fn i3_inbox_follow_ups_timers_and_jobs_are_checked_like_a_direct_call() {
    let mut k = kernel();
    // Through the inbox
    let mut outcomes = k.run(add("off")).unwrap();
    outcomes.extend(
        k.run(script(|ctx| {
            // The same refused command through two more doors
            ctx.enqueue(add("off"));
            ctx.schedule("t", Duration::ZERO, add("off"));
            Ok(())
        }))
        .unwrap(),
    );
    let refused: Vec<_> =
        outcomes.iter().filter(|o| o.result == Err(CommandError::Disabled(off()))).map(|o| o.origin).collect();
    assert_eq!(refused, [Origin::Ui, Origin::Command, Origin::Timer]);
    assert!(notes(&k).is_empty());
}

struct Chain;
impl Feature for Chain {
    fn id(&self) -> &'static str {
        "chain"
    }
    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // The handler sees the committed state and may only enqueue; the refused text goes through the checks as well
        installer.on(|view, event: &Written, out| {
            // Only the first text is answered, or the handler would answer itself for ever
            if event.0 == "first" {
                out.push(CommandRequest::of::<Add>(format!("saw {}", view.slice::<Notes>().unwrap().0.len())));
                out.push(CommandRequest::of::<Add>("off".into()));
            }
        });
        Ok(())
    }
}

#[test]
fn i3_an_event_handler_reaches_state_only_through_a_command() {
    let mut k = TestKernelBuilder::default().feature(NoteFeature).feature(Chain).build().unwrap();
    // The handler ran after the commit: it counted the new note
    let outcomes = k.run(add("first")).unwrap();
    assert_eq!(notes(&k), ["first@Ui", "saw 1@Event"]);
    let last = outcomes.last().unwrap();
    assert_eq!((last.origin, &last.result), (Origin::Event, &Err(CommandError::Disabled(off()))));
}

#[test]
fn i6_a_command_returns_while_its_job_and_effect_still_wait() {
    let mut k = kernel();
    k.platform.files.add("/a.docx", "a.docx", b"bytes");
    let (open_gate, gate) = mpsc::channel::<()>();
    let gate = Arc::new(Mutex::new(gate));
    // The job blocks until the test lets it go; the command that asked for it must not
    // A read of a file, held until the test allows it
    let request = job(None, Pool::Io, move |env| {
        gate.lock().unwrap().recv_timeout(WAIT).unwrap();
        let file = env.platform.files.describe(std::path::Path::new("/a.docx")).unwrap();
        let bytes = env.platform.files.read(&file, 100, env.cancel).unwrap();
        format!("{} bytes on {}", bytes.len(), std::thread::current().name().unwrap())
    });
    k.kernel.dispatch(request, Origin::Ui).unwrap();
    assert!(k.platform.files.calls().is_empty(), "no file was touched while the command ran");
    assert!(!k.kernel.is_settled());
    // The read happens on a pool thread
    open_gate.send(()).unwrap();
    k.settle().unwrap();
    assert_eq!(notes(&k), ["5 bytes on vd-io"]);
}
