//! What the app does to the outside world after a commit (ARCHITECTURE §7.2).
//!
//! Effects run on the Io pool, one at a time and in the order they were asked for: two writes of one setting must
//! not change places. The window's effects go to the shell instead.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use vd_platform::{LogLevel, Platform};

use crate::sync::lock;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Stores a value (settings, recents).
    WriteValue {
        key: String,
        value: String,
    },
    DeleteValue {
        key: String,
    },
    /// Opens a URL that the link policy accepted.
    OpenUrl(String),
    CopyText(String),
    /// Carried out by the shell, which owns the window (`PumpReport::full_screen`).
    FullScreen(bool),
}

impl Effect {
    fn name(&self) -> &'static str {
        match self {
            // The only part of an effect a log line may hold
            Self::WriteValue { .. } => "write-value",
            Self::DeleteValue { .. } => "delete-value",
            Self::OpenUrl(_) => "open-url",
            Self::CopyText(_) => "copy-text",
            // Never queued, named so that the match stays complete
            Self::FullScreen(_) => "full-screen",
        }
    }

    fn run(&self, platform: &Platform) {
        let result = match self {
            Self::WriteValue { key, value } => platform.store.set(key, value),
            Self::DeleteValue { key } => platform.store.delete(key),
            Self::OpenUrl(url) => platform.links.open(url),
            Self::CopyText(text) => platform.clipboard.write_text(text),
            // The kernel hands this one to the shell and never queues it
            Self::FullScreen(_) => Ok(()),
        };
        if let Err(error) = result {
            // Names only: the value may be document text, a URL or a file name (I15)
            platform.log.write(LogLevel::Warn, &format!("effect {} failed: {}", self.name(), error.kind()));
        }
    }
}

#[derive(Default)]
pub(crate) struct EffectQueue {
    waiting: Mutex<VecDeque<Effect>>,
    /// Held while one effect runs, so the order holds whichever threads drain the queue.
    lane: Mutex<()>,
    /// Waiting and running.
    pending: AtomicUsize,
}

impl EffectQueue {
    pub(crate) fn push(&self, effect: Effect) {
        self.pending.fetch_add(1, Ordering::SeqCst);
        lock(&self.waiting).push_back(effect);
    }

    /// Runs what waits, until nothing does.
    pub(crate) fn drain(&self, platform: &Platform) {
        loop {
            // Taken inside the lane: the next effect cannot overtake the one that runs
            let _lane = lock(&self.lane);
            let Some(effect) = lock(&self.waiting).pop_front() else { return };
            effect.run(platform);
            self.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }

    pub(crate) fn is_idle(&self) -> bool {
        self.pending.load(Ordering::SeqCst) == 0
    }
}
