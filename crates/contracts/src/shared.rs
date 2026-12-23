//! What features know of each other: shared slices and events (ARCHITECTURE §5.2, §6). `ViewSettings` is a shared
//! slice too and stands with the other models.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::{DocId, DocumentInfo, DocumentKind, EngineDocument, RecentFile, SheetSummary, SizePt, Warning, WordView};
use serde::{Deserialize, Serialize};

/// The recent files, newest first. Here `source_id` is a token of this session, never a path (§6).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentFiles(pub Vec<RecentFile>);

/// The view preferences changed; the new ones are in the `ViewSettings` slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsChanged;

/// How the engine process is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EngineStatus {
    #[default]
    Starting,
    Ready,
    /// It ended and is started again: the first, second or third time within a minute.
    Restarting {
        attempt: u32,
    },
    /// It keeps ending and is not started again.
    Stopped,
}

/// The engine runs again after it ended; every document it held is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineRestarted;

/// Why memory is given back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoryLevel {
    /// The app is hidden or idle.
    Background,
    /// The system goes to sleep or the screen is locked.
    Suspend,
}

/// Everything that can be rebuilt should be dropped now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryRelease(pub MemoryLevel);

/// The engine's side of an open document. It goes when its last copy does, so a job that still runs keeps it alive.
#[derive(Clone)]
pub struct SharedHandle(Arc<Handle>);

struct Handle {
    document: Mutex<EngineDocument>,
    waiting: AtomicUsize,
}

impl SharedHandle {
    #[must_use]
    pub fn new(document: EngineDocument) -> Self {
        Self(Arc::new(Handle { document: Mutex::new(document), waiting: AtomicUsize::new(0) }))
    }

    /// The document, when no other job uses it. Waits for the engine: only jobs may call it, never the UI thread.
    pub fn lock(&self) -> MutexGuard<'_, EngineDocument> {
        // Counted only until it is this one's turn
        self.0.waiting.fetch_add(1, Ordering::SeqCst);
        let document = self.0.document.lock().unwrap_or_else(PoisonError::into_inner);
        self.0.waiting.fetch_sub(1, Ordering::SeqCst);
        document
    }

    /// Jobs that wait for the document now. Work that nobody is waiting for should let them go first.
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.0.waiting.load(Ordering::SeqCst)
    }
}

/// What everyone may know of an open document: metadata, never a path or content.
#[derive(Clone)]
pub struct OpenDocument {
    pub id: DocId,
    /// The file name without its folder.
    pub name: String,
    pub size_bytes: u64,
    pub kind: DocumentKind,
    pub info: DocumentInfo,
    /// Pages, artboards, screens, slides or sheets.
    pub count: u32,
    /// What the reader skipped, as far as it is known now.
    pub warnings: Vec<Warning>,
    /// The warnings that the dialog after the open could not list, because they were found later.
    pub late_warnings: Vec<Warning>,
    pub missing_fonts: Vec<String>,
    /// The file is no longer what is shown.
    pub changed_on_disk: bool,
    /// Grows when what was read from the handle before is no longer true (another layout, a recalculation).
    pub revision: u32,
    /// How the pages are laid out and coloured. Only Word uses more than the paper; `None` for slides and sheets.
    pub view: Option<WordView>,
    /// Slides share one size.
    pub slide_size: Option<SizePt>,
    pub sheets: Vec<SheetSummary>,
    pub handle: SharedHandle,
}

/// The open documents in the order of their tabs. One that did not change stays the same `Arc`.
#[derive(Clone, Default)]
pub struct OpenDocuments {
    pub list: Vec<Arc<OpenDocument>>,
    pub active: Option<DocId>,
}

impl OpenDocuments {
    #[must_use]
    pub fn get(&self, id: DocId) -> Option<&Arc<OpenDocument>> {
        self.list.iter().find(|document| document.id == id)
    }
}

/// A document is open and active. After a reload it stands for `replaces`, which closes right after this event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocumentOpened {
    pub doc: DocId,
    pub replaces: Option<DocId>,
}

/// What was read of a document before is no longer true: another layout or a recalculation. Its revision has grown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocumentRevised(pub DocId);

/// A document is gone, and everything kept about it should go too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocumentClosed(pub DocId);
