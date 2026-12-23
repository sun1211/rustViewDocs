//! Questions: the palette's search over the documents, and other spellings for the find of one document.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vd_contracts::{DocId, EngineError, OpenDocuments, Origin, SearchRequest, SearchResponse, SearchScope};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobEnv, JobKey, JobSpec, Pool,
};

use crate::{Asked, MAX_RESULTS, PAGE_SIZE, Search, TYPING_PAUSE, internal, reading};

/// The job and the timer of the palette's search.
const KEY: &str = "search.run";

fn suggest_key(doc: DocId) -> JobKey {
    JobKey(format!("search.suggest/{}", doc.0))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskParams {
    pub query: String,
    /// Only this document; every open one without it.
    #[serde(default)]
    pub doc: Option<DocId>,
}

/// Searches the open documents. Sent with every change of the text; the search starts when the typing pauses.
pub struct Ask;

impl Command for Ask {
    const ID: &'static str = "search.ask";
    type Params = AskParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, AskParams { query, doc }: AskParams) -> Result<(), CommandError> {
        if let Some(doc) = doc {
            is_open(ctx, doc)?;
        }
        // Searching starts the index
        reading::prepare(ctx)?;
        // Nothing to look for
        if query.trim().is_empty() {
            return rest(ctx);
        }
        let search = ctx.slice_mut::<Search>()?;
        // "Show more" belongs to the question it was pressed for
        let is_same = search.asked.as_ref().is_some_and(|asked| asked.query == query && asked.doc == doc);
        if !is_same {
            search.asked = Some(Asked { query, doc, limit: PAGE_SIZE });
        }
        again(ctx)
    }
}

fn is_open(ctx: &Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    let missing = || EngineError::NotFound { what: "document".into() };
    ctx.slice::<OpenDocuments>()?.get(doc).ok_or_else(missing)?;
    Ok(())
}

/// Asks the question that stands once more, after a pause; the one on its way is given up.
pub(crate) fn again(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    let search = ctx.slice_mut::<Search>()?;
    // The palette is closed
    if search.asked.is_none() {
        return Ok(());
    }
    // Shown at once, because the pause belongs to the search
    search.is_searching = true;
    ctx.cancel_job(&JobKey(KEY.into()));
    ctx.schedule(KEY, TYPING_PAUSE, CommandRequest::of::<Run>(()));
    Ok(())
}

fn rest(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    // An answer that comes later would open the results again
    ctx.cancel_job(&JobKey(KEY.into()));
    ctx.cancel_timer(KEY);
    ctx.slice_mut::<Search>()?.rest();
    Ok(())
}

/// Shows the next results of the same question.
pub struct More;

impl Command for More {
    const ID: &'static str = "search.more";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        let Some(asked) = &mut ctx.slice_mut::<Search>()?.asked else { return Ok(()) };
        asked.limit = asked.limit.saturating_add(PAGE_SIZE).min(MAX_RESULTS);
        again(ctx)
    }
}

/// The palette closed. What was indexed stays for the next time.
pub struct Close;

impl Command for Close {
    const ID: &'static str = "search.close";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        rest(ctx)
    }
}

/// The typing paused.
struct Run;

impl Command for Run {
    const ID: &'static str = "search.run";
    type Params = ();
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Timer])
    }

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        let search = ctx.slice::<Search>()?;
        let Some(Asked { query, doc, limit }) = search.asked.clone() else { return Ok(()) };
        let (index, documents, limits) = (search.index.clone(), search.documents.clone(), search.limits.search);
        // The one document it was about is closed
        if doc.is_some_and(|doc| is_open(ctx, doc).is_err()) {
            return answer(ctx, None);
        }
        let scope = doc.map_or(SearchScope::All, |doc| SearchScope::Document { doc_id: doc.0.to_string() });
        let request = SearchRequest { query, scope, limit: Some(limit), offset: None, candidate_limit: None };
        // As many as are shown, always from the first: the index may have grown
        let run = move |env: &JobEnv<'_>| {
            let answer = index.search(&request, &documents, &limits, env.cancel).ok();
            CommandRequest::of::<Answered>(AnsweredParams { answer })
        };
        let key = Some(JobKey(KEY.into()));
        ctx.start_job(JobSpec { pool: Pool::Cpu, key, name: "search documents", run: Box::new(run) });
        Ok(())
    }
}

/// Puts an answer on screen; `None` when there is none, so that old results do not pass for new ones.
fn answer(ctx: &mut Ctx<'_>, answer: Option<SearchResponse>) -> Result<(), CommandError> {
    let search = ctx.slice_mut::<Search>()?;
    (search.is_searching, search.has_failed) = (false, answer.is_none());
    // Shared, because the state is copied with every command
    search.answer = answer.map(Arc::new);
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct AnsweredParams {
    /// Holds text of the documents: never written to a log.
    #[serde(skip)]
    answer: Option<SearchResponse>,
}

struct Answered;

impl Command for Answered {
    const ID: &'static str = "search.answered";
    type Params = AnsweredParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, params: AnsweredParams) -> Result<(), CommandError> {
        // A newer question, or a closed palette, has cancelled every answer that is not wanted
        answer(ctx, params.answer)
    }
}

/// Other spellings for a word that one document does not have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suggestions {
    pub query: String,
    pub words: Arc<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuggestParams {
    pub doc: DocId,
    /// What was not found; empty takes the suggestions away.
    pub query: String,
}

/// Looks for other spellings among the document's own words.
pub struct Suggest;

impl Command for Suggest {
    const ID: &'static str = "search.suggest";
    type Params = SuggestParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, SuggestParams { doc, query }: SuggestParams) -> Result<(), CommandError> {
        is_open(ctx, doc)?;
        // The words come from the index of the document. As in `$SRC`, search is in use from now on
        reading::prepare(ctx)?;
        *ctx.document_mut::<Suggestions>(doc)? = Suggestions { query, words: Arc::default() };
        suggest(ctx, doc)
    }
}

/// Answers from the words that are known so far; asked again when the document was read to the end.
pub(crate) fn suggest(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    // Closed, or nothing was asked
    let Ok(Suggestions { query, .. }) = ctx.document::<Suggestions>(doc).cloned() else { return Ok(()) };
    ctx.cancel_job(&suggest_key(doc));
    if query.trim().is_empty() {
        return Ok(());
    }
    // The words are read on a pool thread, as they may be very many
    let index = ctx.slice::<Search>()?.index.clone();
    let run = move |_: &JobEnv<'_>| {
        let words = index.suggest(doc, &query);
        CommandRequest::of::<Suggested>(SuggestedParams { doc, words })
    };
    let key = Some(suggest_key(doc));
    ctx.start_job(JobSpec { pool: Pool::Cpu, key, name: "suggest spellings", run: Box::new(run) });
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct SuggestedParams {
    doc: DocId,
    /// Words of the document: never written to a log.
    #[serde(skip)]
    words: Vec<String>,
}

struct Suggested;

impl Command for Suggested {
    const ID: &'static str = "search.suggested";
    type Params = SuggestedParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, SuggestedParams { doc, words }: SuggestedParams) -> Result<(), CommandError> {
        // Closed while it looked
        if let Ok(suggestions) = ctx.document_mut::<Suggestions>(doc) {
            suggestions.words = Arc::new(words);
        }
        Ok(())
    }
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    installer.document_slice(Suggestions::default())?;
    // What the UI sends
    installer.command::<Ask>()?;
    installer.command::<More>()?;
    installer.command::<Close>()?;
    installer.command::<Suggest>()?;
    // Its own
    installer.command::<Run>()?;
    installer.command::<Answered>()?;
    installer.command::<Suggested>()
}
