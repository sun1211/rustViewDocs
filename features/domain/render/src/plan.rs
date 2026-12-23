//! From the pictures that are wanted to the jobs that draw them.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vd_contracts::{Bitmap, DocId, EngineError, OpenDocuments, OpenLimits, Origin, Picture, PictureItem, PictureList};
use vd_doc_rules::lru::LruCache;
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobEnv, JobKey, JobSpec, Origins,
    Pool,
};

use crate::draw::Work;
use crate::queue::{BACKGROUND, NEIGHBOUR, Priority, QUIET, Queue, QuietTimer, VISIBLE};
use crate::{Pictures, SMALL_BUDGET, key_of};

const QUIET_TIMER: &str = "render.quiet";

/// What only this feature knows.
#[derive(Clone)]
struct Planner {
    limits: OpenLimits,
    page_budget: u64,
    /// Of the active document only: nobody sees the others.
    lists: BTreeMap<(DocId, PictureList), Vec<PictureItem>>,
    /// Every wanted picture by its key.
    wanted: HashMap<String, Want>,
    queue: Queue<Work>,
}

#[derive(Clone, Copy)]
struct Want {
    is_page: bool,
    is_visible: bool,
}

fn job_key(key: &str) -> JobKey {
    JobKey(format!("render/{key}"))
}

/// For commands that only this feature's own jobs, timers and handlers may run.
pub(crate) fn internal(origins: &'static [Origin]) -> CommandMeta {
    CommandMeta { origins: Origins::Only(origins), ..CommandMeta::default() }
}

fn priority_of(list: PictureList, item: &PictureItem) -> Priority {
    // A thumbnail on screen still waits for the pages
    match list {
        PictureList::Pages if item.is_visible => VISIBLE,
        PictureList::Pages => NEIGHBOUR,
        PictureList::Sidebar | PictureList::Grid => BACKGROUND,
    }
}

/// Makes the queue, the pins and the failures fit what the lists want now.
fn follow_lists(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    let documents = ctx.slice::<OpenDocuments>()?;
    let active = documents.active.and_then(|id| documents.get(id)).cloned();
    let planner = ctx.slice_mut::<Planner>()?;
    // Another tab came to the front: its lists come with its first frame
    planner.lists.retain(|(doc, _), _| active.as_ref().is_some_and(|active| active.id == *doc));
    // 1. Every wanted picture once, in the order it was asked for
    let mut order: Vec<(String, PictureItem, Priority)> = Vec::new();
    let mut wanted: HashMap<String, Want> = HashMap::new();
    if let Some(document) = &active {
        for ((_, list), items) in &planner.lists {
            for item in items {
                let key = key_of(document, item);
                let want = wanted.entry(key.clone()).or_insert(Want { is_page: false, is_visible: false });
                // Two lists that want the same picture share it
                want.is_page |= *list == PictureList::Pages;
                want.is_visible |= item.is_visible;
                order.push((key, *item, priority_of(*list, item)));
            }
        }
    }
    // The most urgent wish for a picture is added last and wins
    order.sort_by_key(|(_, _, priority)| std::cmp::Reverse(*priority));
    let old = std::mem::replace(&mut planner.wanted, wanted.clone());
    let limits = planner.limits;
    // 2. What nobody wants any more leaves the queue, or is stopped
    let gone: Vec<String> = planner.queue.keys().filter(|key| !wanted.contains_key(*key)).cloned().collect();
    let running: Vec<String> = gone.into_iter().filter(|key| planner.queue.cancel(key)).collect();
    for key in running {
        ctx.cancel_job(&job_key(&key));
    }
    // 3. What is on screen stays, whatever is evicted; asking for a picture is using it
    let pictures = ctx.slice_mut::<Pictures>()?;
    pictures.failed.retain(|key, _| wanted.contains_key(key));
    for key in old.iter().filter(|(_, want)| want.is_visible).map(|(key, _)| key) {
        pictures.pages.unpin(key);
        pictures.small.unpin(key);
    }
    for key in wanted.iter().filter(|(_, want)| want.is_visible).map(|(key, _)| key) {
        pictures.pages.pin(key);
        pictures.small.pin(key);
    }
    order.retain(|(key, _, _)| {
        let has = pictures.pages.get(key).is_some() || pictures.small.get(key).is_some();
        !has && !pictures.failed.contains_key(key)
    });
    // 4. The rest is asked for
    if let Some(document) = active {
        let queue = &mut ctx.slice_mut::<Planner>()?.queue;
        for (key, item, priority) in order {
            queue.add(&key, priority, Work { handle: document.handle.clone(), item, limits });
        }
    }
    advance(ctx)
}

/// Starts what may start now.
fn advance(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    let (start, timer) = ctx.slice_mut::<Planner>()?.queue.start();
    for (key, work) in start {
        let spec_key = Some(job_key(&key));
        let run = move |env: &JobEnv<'_>| {
            let result = Some(work.draw(env.cancel));
            CommandRequest::of::<Drawn>(DrawnParams { key, result })
        };
        // Its key lets a later plan stop it
        ctx.start_job(JobSpec { pool: Pool::Io, key: spec_key, name: "draw a page", run: Box::new(run) });
    }
    // The quiet spell in front of background work
    match timer {
        QuietTimer::Keep => {}
        QuietTimer::Start => ctx.schedule(QUIET_TIMER, QUIET, CommandRequest::of::<Quiet>(())),
        QuietTimer::Stop => ctx.cancel_timer(QUIET_TIMER),
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanParams {
    pub doc: DocId,
    pub list: PictureList,
    /// Everything the list wants now; what it wanted before and is not in here is given up. Of equal urgency the
    /// first is drawn first.
    pub items: Vec<PictureItem>,
}

/// A list says what it wants. Ignored for a document that is closed or not active.
pub struct Plan;

impl Command for Plan {
    const ID: &'static str = "render.plan";
    type Params = PlanParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, PlanParams { doc, list, items }: PlanParams) -> Result<(), CommandError> {
        ctx.slice_mut::<Planner>()?.lists.insert((doc, list), items);
        follow_lists(ctx)
    }
}

#[derive(Serialize, Deserialize)]
struct DrawnParams {
    key: String,
    #[serde(skip)]
    result: Option<Result<Bitmap, EngineError>>,
}

/// A job has ended.
struct Drawn;

impl Command for Drawn {
    const ID: &'static str = "render.drawn";
    type Params = DrawnParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, DrawnParams { key, result }: DrawnParams) -> Result<(), CommandError> {
        let planner = ctx.slice_mut::<Planner>()?;
        // Cancelled at the last moment: another one may be on its way under the same key
        if !planner.queue.finish(&key) {
            return Ok(());
        }
        // A picture both lists want is a page
        let is_page = planner.wanted.get(&key).is_some_and(|want| want.is_page);
        let budget = if is_page { planner.page_budget } else { SMALL_BUDGET };
        let pictures = ctx.slice_mut::<Pictures>()?;
        match result.unwrap_or(Err(EngineError::Cancelled)) {
            Ok(bitmap) => {
                let cache = if is_page { &mut pictures.pages } else { &mut pictures.small };
                if let Err(error) = keep(cache, &key, budget, bitmap) {
                    pictures.failed.insert(key, error.describe());
                }
            }
            // The document closed meanwhile
            Err(error) if error.is_gone() => {}
            Err(error) => {
                pictures.failed.insert(key, error.describe());
            }
        }
        advance(ctx)
    }
}

fn keep(cache: &mut LruCache<Arc<Picture>>, key: &str, budget: u64, bitmap: Bitmap) -> Result<(), EngineError> {
    // The pixels move into the picture; no copy of them is made
    let picture = Arc::new(Picture::new(bitmap));
    let value = Some(picture.bytes());
    cache.set(key, picture);
    // Refused, because it is larger than the whole cache: said, or the page would wait for ever
    if cache.has(key) {
        return Ok(());
    }
    Err(EngineError::Limit { limit: "renderBudget".into(), value, max: Some(budget) })
}

/// The foreground was quiet for long enough.
struct Quiet;

impl Command for Quiet {
    const ID: &'static str = "render.quietPassed";
    type Params = ();
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Timer])
    }

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        // Thumbnails may start now
        ctx.slice_mut::<Planner>()?.queue.quiet();
        advance(ctx)
    }
}

/// Drops every picture of a document: it closed or was laid out again. What is still wanted is drawn anew.
pub(crate) struct Forget;

impl Command for Forget {
    const ID: &'static str = "render.forget";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        // The colon keeps document 1 from standing for 12
        let prefix = format!("{}:", doc.0);
        let pictures = ctx.slice_mut::<Pictures>()?;
        pictures.pages.delete_prefix(&prefix);
        pictures.small.delete_prefix(&prefix);
        // The keys hold the revision, so the lists now name other pictures
        follow_lists(ctx)
    }
}

/// Gives memory back: everything but what is on screen can be drawn again.
pub(crate) struct Release;

impl Command for Release {
    const ID: &'static str = "render.release";
    type Params = ();
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        // The pins hold what is on screen
        let pictures = ctx.slice_mut::<Pictures>()?;
        pictures.pages.trim_to(0.0);
        pictures.small.trim_to(0.0);
        Ok(())
    }
}

pub(crate) fn install(installer: &mut Installer, limits: OpenLimits, page_budget: u64) -> Result<(), InstallError> {
    let (lists, wanted) = (BTreeMap::new(), HashMap::new());
    installer.slice(Planner { limits, page_budget, lists, wanted, queue: Queue::default() })?;
    // What others ask for
    installer.command::<Plan>()?;
    // What follows from it
    installer.command::<Drawn>()?;
    installer.command::<Quiet>()?;
    installer.command::<Forget>()?;
    installer.command::<Release>()
}
