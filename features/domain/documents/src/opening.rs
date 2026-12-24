//! The way of a file from its path to a document: look, ask about a large file, read, open, ask for a password.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use vd_contracts::{
    DocId, DocumentOpened, EngineError, ErrorDescription, ErrorParam, OpenDocument, OpenDocuments, Origin, RecentFile,
    Secret, ViewSettings, Warning,
};
use vd_kernel::i18n::{Param, t};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobEnv, JobKey, JobSpec, Origins,
    Pool,
};
use vd_platform::OpenedFile;

use crate::jobs::{self, Opened, ToOpen};
use crate::paths::{name_of, openable_paths};
use crate::tabs::{Close, Source};
use crate::{OpenFailure, OpenState, Opening, Private};

/// How often a password is tried before the open is given up.
pub const MAX_PASSWORD_ATTEMPTS: u32 = 5;

/// One request to open files; the first of them is on its way.
#[derive(Clone)]
struct Attempt {
    paths: VecDeque<String>,
    /// Known once it was looked at.
    file: Option<OpenedFile>,
    /// Kept while a password is asked for, so the file is read once.
    bytes: Option<Arc<[u8]>>,
    /// Opens in the engine so far.
    tries: u32,
    /// The document that is loaded again.
    replaces: Option<DocId>,
}

/// The requests that have not ended, by number.
#[derive(Clone, Default)]
pub(crate) struct Attempts {
    list: BTreeMap<u64, Attempt>,
    last: u64,
    failures: u64,
    /// Opens in the engine so far, of every request.
    opens: u64,
}

fn job_key(attempt: u64) -> JobKey {
    JobKey(format!("documents.open/{attempt}"))
}

/// The timer that ends an open the engine does not answer.
fn deadline_key(attempt: u64) -> String {
    format!("documents.deadline/{attempt}")
}

/// For commands that only this feature's own jobs, timers and questions may run.
fn internal(origins: &'static [Origin]) -> CommandMeta {
    CommandMeta { origins: Origins::Only(origins), ..CommandMeta::default() }
}

/// Starts opening `paths`, one after another.
pub(crate) fn begin(ctx: &mut Ctx<'_>, paths: Vec<String>, replaces: Option<DocId>) -> Result<(), CommandError> {
    // Numbers are never used twice, so an answer that comes late finds nothing
    let attempts = &mut ctx.slice_mut::<Private>()?.attempts;
    attempts.last += 1;
    let id = attempts.last;
    let attempt = Attempt { paths: paths.into(), file: None, bytes: None, tries: 0, replaces };
    attempts.list.insert(id, attempt);
    look_at_next(ctx, id)
}

/// Looks at the first file that is left, or ends the request.
fn look_at_next(ctx: &mut Ctx<'_>, id: u64) -> Result<(), CommandError> {
    // A cancelled request is gone; one without files left has ended
    let private = ctx.slice_mut::<Private>()?;
    let limits = private.limits;
    let Some(attempt) = private.attempts.list.get_mut(&id) else { return Ok(()) };
    let Some(path) = attempt.paths.front().cloned() else {
        private.attempts.list.remove(&id);
        return Ok(());
    };
    // Shown by its name until the file has been looked at
    let file_name = name_of(&path);
    ctx.slice_mut::<OpenState>()?.opening.push(Opening { id, file_name });
    let run = move |env: &JobEnv<'_>| {
        let result = Some(jobs::look(env, &path, &limits));
        CommandRequest::of::<Looked>(LookedParams { attempt: id, result })
    };
    start(ctx, id, "look at a file", run);
    Ok(())
}

/// Runs the next job of a request; the one before it has ended.
fn start(
    ctx: &mut Ctx<'_>,
    id: u64,
    name: &'static str,
    run: impl FnOnce(&JobEnv<'_>) -> CommandRequest + Send + 'static,
) {
    ctx.start_job(JobSpec { pool: Pool::Io, key: Some(job_key(id)), name, run: Box::new(run) });
}

/// The file at the front is done, however it ended; the next one is looked at.
fn finish(ctx: &mut Ctx<'_>, id: u64) -> Result<(), CommandError> {
    // The next file gets a deadline of its own
    ctx.cancel_timer(&deadline_key(id));
    ctx.slice_mut::<OpenState>()?.opening.retain(|opening| opening.id != id);
    if let Some(attempt) = ctx.slice_mut::<Private>()?.attempts.list.get_mut(&id) {
        attempt.paths.pop_front();
        // Nothing of one file is left for the next, least of all its bytes
        (attempt.file, attempt.bytes, attempt.tries) = (None, None, 0);
    }
    look_at_next(ctx, id)
}

/// Shows why the file did not open, unless the user stopped it, and goes on with the next.
fn fail(ctx: &mut Ctx<'_>, id: u64, error: &EngineError, can_retry: bool) -> Result<(), CommandError> {
    // Nobody waits for a request that was cancelled
    let private = ctx.slice_mut::<Private>()?;
    let Some(attempt) = private.attempts.list.get(&id) else { return Ok(()) };
    if *error != EngineError::Cancelled {
        let path = attempt.paths.front().cloned().unwrap_or_default();
        let file_name = attempt.file.as_ref().map_or_else(|| name_of(&path), |file| file.name.clone());
        private.attempts.failures += 1;
        let number = private.attempts.failures;
        // The path stays here; the view only learns that there is one
        private.retry = can_retry.then_some(path);
        let failure = OpenFailure { number, file_name, error: error.describe(), can_retry };
        ctx.slice_mut::<OpenState>()?.failure = Some(failure);
    }
    finish(ctx, id)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenParams {
    pub paths: Vec<String>,
}

/// Opens files by path. Those from a drop or a command line are filtered first; the picker and the list of recent files
/// name files that the user chose.
pub struct Open;

impl Command for Open {
    const ID: &'static str = "documents.open";
    type Params = OpenParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, OpenParams { paths }: OpenParams) -> Result<(), CommandError> {
        // Anything can be dropped or stand on a command line
        let is_from_outside = matches!(ctx.origin(), Origin::Drop | Origin::Launch | Origin::SecondInstance);
        let paths = if is_from_outside { openable_paths(&paths) } else { paths };
        if paths.is_empty() { Ok(()) } else { begin(ctx, paths, None) }
    }
}

/// How a look at a file ended; the flag says whether trying again makes sense.
type Look = Result<OpenedFile, (EngineError, bool)>;

#[derive(Serialize, Deserialize)]
struct LookedParams {
    attempt: u64,
    #[serde(skip)]
    result: Option<Look>,
}

/// The file was looked at.
struct Looked;

impl Command for Looked {
    const ID: &'static str = "documents.looked";
    type Params = LookedParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, LookedParams { attempt: id, result }: LookedParams) -> Result<(), CommandError> {
        let file = match result {
            Some(Ok(file)) => file,
            Some(Err((error, can_retry))) => return fail(ctx, id, &error, can_retry),
            None => return fail(ctx, id, &EngineError::Cancelled, false),
        };
        // A new open takes the message about an older one away
        let state = ctx.slice_mut::<OpenState>()?;
        state.failure = None;
        if let Some(opening) = state.opening.iter_mut().find(|opening| opening.id == id) {
            opening.file_name.clone_from(&file.name);
        }
        // Neither can the older one be tried again
        let private = ctx.slice_mut::<Private>()?;
        private.retry = None;
        let soft_limit = private.limits.soft_file_bytes;
        let Some(attempt) = private.attempts.list.get_mut(&id) else { return Ok(()) };
        attempt.file = Some(file.clone());
        // Above the soft limit the user decides
        if file.size > soft_limit {
            let dialog =
                json!({ "kind": "large-file", "fileName": file.name, "bytes": file.size, "softLimit": soft_limit });
            ask(ctx, &dialog, Confirmed::ID, id);
            return Ok(());
        }
        read(ctx, id)
    }
}

/// Asks the user; the answer comes to `command`.
fn ask(ctx: &mut Ctx<'_>, dialog: &Value, command: &str, id: u64) {
    let reply = json!({ "command": command, "params": { "attempt": id } });
    ctx.enqueue(CommandRequest::named("interaction.ask", json!({ "dialog": dialog, "reply": reply })));
}

#[derive(Serialize, Deserialize)]
struct ConfirmedParams {
    attempt: u64,
    answer: bool,
}

/// The user answered whether a large file should be opened.
struct Confirmed;

impl Command for Confirmed {
    const ID: &'static str = "documents.confirmed";
    type Params = ConfirmedParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Command])
    }

    fn run(ctx: &mut Ctx<'_>, params: ConfirmedParams) -> Result<(), CommandError> {
        // "No" is no failure
        if params.answer { read(ctx, params.attempt) } else { finish(ctx, params.attempt) }
    }
}

/// Reads the file.
fn read(ctx: &mut Ctx<'_>, id: u64) -> Result<(), CommandError> {
    let private = ctx.slice::<Private>()?;
    let limits = private.limits;
    // The request may have been cancelled while the user was asked
    let file = private.attempts.list.get(&id).and_then(|attempt| attempt.file.clone());
    let Some(file) = file else { return Ok(()) };
    // Off the UI thread: it may be on a slow network drive
    let run = move |env: &JobEnv<'_>| {
        let result = Some(jobs::read(env, &file, &limits));
        CommandRequest::of::<ReadDone>(ReadParams { attempt: id, result })
    };
    start(ctx, id, "read a file", run);
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct ReadParams {
    attempt: u64,
    #[serde(skip)]
    result: Option<Result<Arc<[u8]>, EngineError>>,
}

/// The file was read.
struct ReadDone;

impl Command for ReadDone {
    const ID: &'static str = "documents.read";
    type Params = ReadParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, ReadParams { attempt: id, result }: ReadParams) -> Result<(), CommandError> {
        // A completion without a result comes from a job that was stopped
        match result.unwrap_or(Err(EngineError::Cancelled)) {
            Ok(bytes) => {
                // Kept for the case that a password is needed
                if let Some(attempt) = ctx.slice_mut::<Private>()?.attempts.list.get_mut(&id) {
                    attempt.bytes = Some(bytes);
                }
                open(ctx, id, None)
            }
            Err(error) => fail(ctx, id, &error, true),
        }
    }
}

/// Hands the bytes to the engine, with a time by which it has to answer.
fn open(ctx: &mut Ctx<'_>, id: u64, password: Option<Secret>) -> Result<(), CommandError> {
    // The preferences of now, applied before the first page is drawn
    let settings = ctx.slice::<ViewSettings>()?.clone();
    let private = ctx.slice_mut::<Private>()?;
    let (limits, changes) = (private.limits, private.changes.clone());
    // Not the number of the request: that can open several files
    private.attempts.opens += 1;
    let source = private.attempts.opens;
    let Some(attempt) = private.attempts.list.get_mut(&id) else { return Ok(()) };
    let (Some(file), Some(bytes)) = (attempt.file.clone(), attempt.bytes.clone()) else { return Ok(()) };
    attempt.tries += 1;
    // The password lives in this request only: it is in no slice, no log and no event
    let open = ToOpen { file, bytes, password, limits, settings, source, changes };
    let run = move |env: &JobEnv<'_>| {
        let result = Some(jobs::open(env, open));
        CommandRequest::of::<OpenDone>(OpenDoneParams { attempt: id, result })
    };
    start(ctx, id, "open a document", run);
    let limit = Duration::from_millis(limits.max_open_millis);
    ctx.schedule(&deadline_key(id), limit, CommandRequest::of::<TimedOut>(id));
    Ok(())
}

/// The engine did not answer in time. Its answer is not waited for any longer.
struct TimedOut;

impl Command for TimedOut {
    const ID: &'static str = "documents.timedOut";
    type Params = u64;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Timer])
    }

    fn run(ctx: &mut Ctx<'_>, id: u64) -> Result<(), CommandError> {
        ctx.cancel_job(&job_key(id));
        fail(ctx, id, &EngineError::Timeout { operation: "open".into() }, true)
    }
}

#[derive(Serialize, Deserialize)]
struct OpenDoneParams {
    attempt: u64,
    #[serde(skip)]
    result: Option<Result<Opened, EngineError>>,
}

/// The engine has answered.
struct OpenDone;

impl Command for OpenDone {
    const ID: &'static str = "documents.opened";
    type Params = OpenDoneParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, OpenDoneParams { attempt: id, result }: OpenDoneParams) -> Result<(), CommandError> {
        ctx.cancel_timer(&deadline_key(id));
        // The time of the user in front of the password dialog does not count
        match result.unwrap_or(Err(EngineError::Cancelled)) {
            Ok(opened) => {
                register(ctx, id, opened)?;
                finish(ctx, id)
            }
            // Only a password can help here; everything else is final
            Err(EngineError::NeedsPassword) => ask_password(ctx, id, false),
            Err(EngineError::WrongPassword) => ask_password(ctx, id, true),
            Err(error) => fail(ctx, id, &error, true),
        }
    }
}

/// Asks for the password, or gives up after the last try.
fn ask_password(ctx: &mut Ctx<'_>, id: u64, retry: bool) -> Result<(), CommandError> {
    let Some(attempt) = ctx.slice::<Private>()?.attempts.list.get(&id) else { return Ok(()) };
    // Every open counts, the one without a password too
    let tries = attempt.tries;
    if tries >= MAX_PASSWORD_ATTEMPTS {
        return fail(ctx, id, &EngineError::WrongPassword, true);
    }
    // The dialog says that the last password was wrong
    let file_name = attempt.file.as_ref().map(|file| file.name.clone());
    let dialog = json!({ "kind": "password", "fileName": file_name, "retry": retry, "attempt": tries });
    ask(ctx, &dialog, PasswordGiven::ID, id);
    Ok(())
}

/// Reads the answer straight into the holder that overwrites it when it goes.
fn secret<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Secret>, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.map(|text| Secret::new(&text)))
}

#[derive(Serialize, Deserialize)]
struct PasswordParams {
    attempt: u64,
    /// `None` when the user cancelled. Never written back.
    #[serde(skip_serializing, default, deserialize_with = "secret")]
    answer: Option<Secret>,
}

/// The user gave a password or cancelled.
struct PasswordGiven;

impl Command for PasswordGiven {
    const ID: &'static str = "documents.password";
    type Params = PasswordParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Command])
    }

    fn run(ctx: &mut Ctx<'_>, PasswordParams { attempt, answer }: PasswordParams) -> Result<(), CommandError> {
        // Without a password nothing opens, and that is no failure
        match answer {
            Some(password) => open(ctx, attempt, Some(password)),
            None => finish(ctx, attempt),
        }
    }
}

/// Makes the opened file a document: the last tab, and the active one.
fn register(ctx: &mut Ctx<'_>, id: u64, opened: Opened) -> Result<(), CommandError> {
    let Opened { file, handle, info, missing_fonts, listed, state, view, opened_at, source, watch } = opened;
    // Cancelled while it opened: the handle is dropped with `opened`
    let private = ctx.slice::<Private>()?;
    let Some(attempt) = private.attempts.list.get(&id) else { return Ok(()) };
    let replaces = attempt.replaces;
    // Every document slice starts afresh, also for one that is loaded again
    let doc = ctx.create_document();
    let kind = info.kind;
    // The path stays with this feature; the document carries the name
    let source = Source { path: file.id.clone(), number: source, listed: listed.clone(), watch, is_stale: false };
    ctx.slice_mut::<Private>()?.sources.insert(doc, source);
    let document = OpenDocument {
        id: doc,
        name: file.name.clone(),
        size_bytes: file.size,
        kind,
        info,
        count: state.count,
        warnings: state.warnings,
        late_warnings: state.late,
        missing_fonts: missing_fonts.clone(),
        changed_on_disk: false,
        revision: 0,
        view,
        slide_size: state.slide_size,
        sheets: state.sheets,
        handle,
    };
    // Loaded again, it may say what was already told
    let told =
        replaces.and_then(|old| ctx.slice::<OpenDocuments>().ok()?.get(old).map(|old| old.late_warnings.clone()));
    tell_late(ctx, &document.name, &told.unwrap_or_default(), &document.late_warnings);
    // New documents open at the end and are shown
    let documents = ctx.slice_mut::<OpenDocuments>()?;
    documents.list.push(Arc::new(document));
    documents.active = Some(doc);
    // Said once; nothing waits for the answer
    if !listed.is_empty() || !missing_fonts.is_empty() {
        let dialog = json!({
            "kind": "warnings", "fileName": file.name, "warnings": listed, "missingFonts": missing_fonts,
        });
        ctx.enqueue(CommandRequest::named("interaction.ask", json!({ "dialog": dialog })));
    }
    match replaces {
        // The old version goes only now that the new one is there
        Some(old) => ctx.enqueue(CommandRequest::of::<Close>(old)),
        None => {
            let recent = RecentFile { name: file.name, source_id: file.id, kind: Some(kind), opened_at };
            ctx.enqueue(CommandRequest::named("recents.add", json!(recent)));
        }
    }
    ctx.emit(DocumentOpened { doc, replaces });
    Ok(())
}

/// Tells each warning in `now` that `before` did not have: found by layout, or when a sheet was first read, so the dialog
/// of the open could not list it.
pub(crate) fn tell_late(ctx: &mut Ctx<'_>, name: &str, before: &[Warning], now: &[Warning]) {
    // Another count of the same kind is news as well
    for warning in now.iter().filter(|warning| !before.contains(warning)) {
        // The catalog has the names of the codes
        let code = json!(warning.code);
        let key = format!("warning.{}", code.as_str().unwrap_or_default());
        let message = t(&key, &[("count", Param::Int(warning.count.into()))]);
        let card = json!({ "message": message, "level": "warning", "title": name });
        ctx.enqueue(CommandRequest::named("notifications.show", card));
    }
}

/// Stops a request to open files: the one on its way and those after it. Not a failure.
pub struct CancelOpen;

impl Command for CancelOpen {
    const ID: &'static str = "documents.cancelOpen";
    type Params = u64;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, id: u64) -> Result<(), CommandError> {
        cancel(ctx, id)
    }
}

fn cancel(ctx: &mut Ctx<'_>, id: u64) -> Result<(), CommandError> {
    // A completion or an answer that still comes finds no request
    ctx.cancel_job(&job_key(id));
    ctx.cancel_timer(&deadline_key(id));
    ctx.slice_mut::<Private>()?.attempts.list.remove(&id);
    ctx.slice_mut::<OpenState>()?.opening.retain(|opening| opening.id != id);
    Ok(())
}

/// Stops every request (the app quits).
pub(crate) fn cancel_all(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    let ids: Vec<u64> = ctx.slice::<Private>()?.attempts.list.keys().copied().collect();
    ids.into_iter().try_for_each(|id| cancel(ctx, id))
}

/// Cards that can be on screen at the same time, each with a file to try again.
const MAX_ANNOUNCED: usize = 4;

/// Tells the last failure in a card and takes it away. For when a document is open: a message, not a screen.
pub struct Announce;

impl Command for Announce {
    const ID: &'static str = "documents.announceFailure";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        let Some(failure) = ctx.slice_mut::<OpenState>()?.failure.take() else { return Ok(()) };
        let private = ctx.slice_mut::<Private>()?;
        // The card has the number of the failure, never the path
        let action = private.retry.take().map(|path| {
            private.announced.insert(failure.number, path);
            json!({ "label": t("ui.error.retry", &[]), "command": RetryAnnounced::ID, "params": failure.number })
        });
        // The oldest card has left the screen by then
        while private.announced.len() > MAX_ANNOUNCED {
            private.announced.pop_first();
        }
        let card = json!({
            "message": message_of(&failure.error), "level": "error", "title": t("ui.error.title", &[]), "action": action,
        });
        ctx.enqueue(CommandRequest::named("notifications.show", card));
        Ok(())
    }
}

/// The words of an error.
fn message_of(error: &ErrorDescription) -> String {
    // The catalog takes numbers as they are and texts by reference
    let param = |value| match value {
        &ErrorParam::Number(number) => Param::Int(i64::try_from(number).unwrap_or(i64::MAX)),
        ErrorParam::Text(text) => Param::Text(text),
    };
    let params: Vec<_> = error.params.iter().map(|(name, value)| (*name, param(value))).collect();
    t(&error.key, &params)
}

/// The button of such a card: opens its file again.
struct RetryAnnounced;

impl Command for RetryAnnounced {
    const ID: &'static str = "documents.retryAnnounced";
    type Params = u64;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, number: u64) -> Result<(), CommandError> {
        // Once: the card closes with its button
        match ctx.slice_mut::<Private>()?.announced.remove(&number) {
            Some(path) => begin(ctx, vec![path], None),
            None => Ok(()),
        }
    }
}

/// Tries the file that failed again.
pub struct Retry;

impl Command for Retry {
    const ID: &'static str = "documents.retry";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        ctx.slice_mut::<OpenState>()?.failure = None;
        // Nothing to try when the file was gone, or when there was no failure
        match ctx.slice_mut::<Private>()?.retry.take() {
            Some(path) => begin(ctx, vec![path], None),
            None => Ok(()),
        }
    }
}

/// Takes the message about the failed open away.
pub struct DismissFailure;

impl Command for DismissFailure {
    const ID: &'static str = "documents.dismissFailure";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        ctx.slice_mut::<OpenState>()?.failure = None;
        ctx.slice_mut::<Private>()?.retry = None;
        Ok(())
    }
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    // What the user asks for
    installer.command::<Open>()?;
    installer.command::<CancelOpen>()?;
    installer.command::<Retry>()?;
    installer.command::<Announce>()?;
    installer.command::<RetryAnnounced>()?;
    installer.command::<DismissFailure>()?;
    // The steps in between
    installer.command::<Looked>()?;
    installer.command::<Confirmed>()?;
    installer.command::<ReadDone>()?;
    installer.command::<OpenDone>()?;
    installer.command::<PasswordGiven>()?;
    installer.command::<TimedOut>()
}
