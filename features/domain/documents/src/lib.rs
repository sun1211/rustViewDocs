//! L3: the open documents: opening with limits and passwords, tabs, reload, and what the reader has to say.
//!
//! An open runs as three jobs (look at the file, read it, let the engine open it) with questions to the user between
//! them. The files of one request open one after another; requests run side by side.
// Ported: $SRC packages/core/src/services/{document-service,viewer-service,create-viewer}.ts,
// apps/desktop/src/engine/masked-viewer.ts, apps/desktop/src/main/file-gateway.ts

mod jobs;
mod opening;
mod paths;
mod tabs;
#[cfg(feature = "ui")]
pub mod ui;

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use vd_contracts::{DocId, EngineRestarted, ErrorDescription, OpenDocuments, OpenLimits, Origin};
use vd_kernel::{CommandRequest, Feature, Inbox, InstallError, Installer};

pub use opening::{Announce, CancelOpen, DismissFailure, MAX_PASSWORD_ATTEMPTS, Open, OpenParams, Retry};
pub use paths::openable_paths;
pub use tabs::{Activate, Close, CloseAll, DismissChange, Refresh, RefreshParams, Reload};

use opening::Attempts;
use tabs::{Changed, Source};

/// Files that are being opened, and the last one that could not be.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OpenState {
    /// In the order they were asked for.
    pub opening: Vec<Opening>,
    pub failure: Option<OpenFailure>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    /// What `documents.cancelOpen` takes.
    pub id: u64,
    pub file_name: String,
}

/// A file that did not open. The document that was active stays as it is.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenFailure {
    /// Another number for each failure, so one that fails again in the same way is news.
    pub number: u64,
    pub file_name: String,
    pub error: ErrorDescription,
    /// `documents.retry` can try the same file; not for one that is gone.
    pub can_retry: bool,
}

/// What only this feature knows.
#[derive(Clone)]
struct Private {
    limits: OpenLimits,
    attempts: Attempts,
    /// Where each document came from.
    sources: BTreeMap<DocId, Source>,
    /// The file `documents.retry` opens.
    retry: Option<String>,
    /// The files of the newest failures that were told in a card, for its button "Try again".
    announced: BTreeMap<u64, String>,
    changes: FileChanges,
}

/// Tells the kernel that a watched file changed.
#[derive(Clone, Default)]
pub struct FileChanges(Arc<OnceLock<Inbox>>);

impl FileChanges {
    /// Reports to this kernel from now on. The kernel is built with the feature, so it cannot be known earlier.
    pub fn report_to(&self, inbox: Inbox) {
        // The first kernel stays: a second one would be a mistake of the composition root
        self.0.set(inbox).ok();
    }

    /// The file opened as `source` changed.
    fn report(&self, source: u64) {
        if let Some(inbox) = self.0.get() {
            inbox.post(CommandRequest::of::<Changed>(source), Origin::Watcher);
        }
    }
}

pub struct DocumentsFeature {
    limits: OpenLimits,
    changes: FileChanges,
}

impl DocumentsFeature {
    #[must_use]
    pub fn new(limits: OpenLimits) -> Self {
        Self { limits, changes: FileChanges::default() }
    }

    /// Give it the inbox of the kernel, or no change of a file is heard of.
    #[must_use]
    pub fn changes(&self) -> FileChanges {
        self.changes.clone()
    }
}

impl Feature for DocumentsFeature {
    fn id(&self) -> &'static str {
        "documents"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // Two slices for everyone, one behind them
        installer.slice(OpenDocuments::default())?;
        installer.slice(OpenState::default())?;
        installer.slice(Private {
            limits: self.limits,
            attempts: Attempts::default(),
            sources: BTreeMap::new(),
            retry: None,
            announced: BTreeMap::new(),
            changes: self.changes.clone(),
        })?;
        // Opening
        opening::install(installer)?;
        tabs::install(installer)?;
        // The documents of an engine die with it
        installer.on(|_view, _event: &EngineRestarted, out| out.push(CommandRequest::of::<tabs::EngineLost>(())));
        Ok(())
    }
}
