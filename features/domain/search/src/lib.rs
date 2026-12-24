//! L3: search over the open documents (ADR 0025).
//!
//! Nothing is read until search is used. Then one document after the other is read in the background, in short slices
//! that give way to whoever waits for the document. An answer comes from what is indexed so far, says how far that is,
//! and is given again as the index grows. Queries and passages stay in memory: none is logged or saved.
// Ported: $SRC packages/core/src/services/viewer-service.ts (search), packages/react/src/{use-workspace-search,use-search}.ts

mod ask;
mod index;
mod reading;
#[cfg(feature = "ui")]
pub mod ui;

use std::sync::Arc;
use std::time::Duration;

use vd_contracts::{
    DocId, DocumentClosed, DocumentOpened, DocumentRevised, IndexState, OpenLimits, Origin, SearchLimits,
    SearchResponse,
};
use vd_kernel::{CommandMeta, CommandRequest, Feature, InstallError, Installer, Origins};

pub use ask::{Ask, AskParams, Close, More, Suggest, SuggestParams, Suggestions};
pub use index::{Known, Rules, SearchIndex, Source};
pub use reading::Prepare;

/// The engine is asked when the typing stops for this long.
pub const TYPING_PAUSE: Duration = Duration::from_millis(120);
/// Results shown first, and added by each "show more".
pub const PAGE_SIZE: u32 = 20;
/// Most results that are ever shown.
pub const MAX_RESULTS: u32 = 200;

/// What the reader searches for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub query: String,
    /// `None` = every open document.
    pub doc: Option<DocId>,
    pub limit: u32,
}

/// Search over the open documents.
#[derive(Clone)]
pub struct Search {
    /// The documents that search knows, in the order they came. Empty until search is used.
    pub documents: Vec<Known>,
    /// Grows whenever a document changes its state, so an answer can be out of date.
    pub revision: u64,
    pub asked: Option<Asked>,
    /// The newest answer. It stays while the next one is on its way.
    pub answer: Option<Arc<SearchResponse>>,
    pub is_searching: bool,
    pub has_failed: bool,
    is_warm: bool,
    index: Arc<SearchIndex>,
    limits: Limits,
}

#[derive(Clone, Copy)]
struct Limits {
    search: SearchLimits,
    max_cell_window: u64,
}

impl Search {
    /// Documents that are not read to the end yet.
    #[must_use]
    pub fn pending(&self) -> usize {
        self.documents.iter().filter(|d| matches!(d.state, IndexState::Pending | IndexState::Indexing)).count()
    }

    #[must_use]
    pub fn can_show_more(&self) -> bool {
        let (Some(answer), Some(asked)) = (&self.answer, &self.asked) else { return false };
        answer.offset + (answer.hits.len() as u64) < answer.total && asked.limit < MAX_RESULTS
    }

    /// Passages that are kept, of all documents.
    #[must_use]
    pub fn passages(&self) -> usize {
        self.index.size()
    }

    /// Nothing asked, nothing shown. The index stays.
    fn rest(&mut self) {
        (self.asked, self.answer) = (None, None);
        (self.is_searching, self.has_failed) = (false, false);
    }
}

/// For commands that only this feature's own jobs, timers and handlers may run.
fn internal(origins: &'static [Origin]) -> CommandMeta {
    CommandMeta { origins: Origins::Only(origins), ..CommandMeta::default() }
}

pub struct SearchFeature(Limits);

impl SearchFeature {
    #[must_use]
    pub fn new(search: SearchLimits, open: &OpenLimits) -> Self {
        Self(Limits { search, max_cell_window: open.max_cell_window })
    }
}

impl Feature for SearchFeature {
    fn id(&self) -> &'static str {
        "search"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // At rest: no document is known and none is read
        installer.slice(Search {
            documents: Vec::new(),
            revision: 0,
            asked: None,
            answer: None,
            is_searching: false,
            has_failed: false,
            is_warm: false,
            index: Arc::default(),
            limits: self.0,
        })?;
        // The commands
        reading::install(installer)?;
        ask::install(installer)?;
        // A document that is closed frees its passages; the others are read when search is in use
        installer.on(|_view, event: &DocumentClosed, out| out.push(CommandRequest::of::<reading::Drop>(event.0)));
        installer.on(|_view, event: &DocumentOpened, out| out.push(CommandRequest::of::<reading::Ensure>(event.doc)));
        installer.on(|_view, event: &DocumentRevised, out| out.push(CommandRequest::of::<reading::Again>(event.0)));
        Ok(())
    }
}
