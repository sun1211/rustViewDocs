//! What the app does to the outside world after a commit (ARCHITECTURE §7.2).
//!
//! Effects run on the Io pool, one at a time and in the order they were asked for: two writes of one setting must
//! not change places. The window's effects go to the shell instead.

use std::collections::VecDeque;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use vd_platform::{LogLevel, Platform};

use crate::sync::lock;

/// Audio or video of a document.
#[derive(Clone, PartialEq, Eq)]
pub struct MediaCopy {
    pub mime: String,
    pub bytes: Arc<[u8]>,
}

impl fmt::Debug for MediaCopy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The type and the bytes are document content
        write!(f, "MediaCopy({} bytes)", self.bytes.len())
    }
}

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
    /// Gives a copy of audio or video to the player of the system.
    PlayMedia(MediaCopy),
    /// Deletes those copies.
    ClearMedia,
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
            Self::PlayMedia(_) => "play-media",
            Self::ClearMedia => "clear-media",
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
            Self::PlayMedia(copy) => platform.media.play(&copy.mime, &copy.bytes),
            Self::ClearMedia => platform.media.clear(),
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
struct Waiting {
    effects: VecDeque<Effect>,
    /// One thread is running effects and will take the rest too.
    draining: bool,
}

#[derive(Default)]
pub(crate) struct EffectQueue {
    waiting: Mutex<Waiting>,
    drained: Condvar,
}

impl EffectQueue {
    pub(crate) fn push(&self, effect: Effect) {
        lock(&self.waiting).effects.push_back(effect);
    }

    /// Runs what waits, until nothing does. While another thread is at it this returns at once: a slow disk may hold
    /// up one Io thread, never all of them.
    pub(crate) fn drain(&self, platform: &Platform) {
        let mut waiting = lock(&self.waiting);
        if waiting.draining {
            return;
        }
        waiting.draining = true;
        while let Some(effect) = waiting.effects.pop_front() {
            // Unlocked while it runs, so the UI thread can go on adding effects
            drop(waiting);
            run_guarded(&effect, platform);
            waiting = lock(&self.waiting);
        }
        // Still locked since the queue was found empty: no effect can be left behind
        waiting.draining = false;
        self.drained.notify_all();
    }

    /// Runs or waits for everything that was asked for.
    pub(crate) fn finish(&self, platform: &Platform) {
        self.drain(platform);
        // Another thread may be running the last ones
        let mut waiting = lock(&self.waiting);
        while waiting.draining {
            waiting = self.drained.wait(waiting).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// A panic must not end the draining, or the app would wait for it for ever when it quits.
fn run_guarded(effect: &Effect, platform: &Platform) {
    if catch_unwind(AssertUnwindSafe(|| effect.run(platform))).is_err() {
        platform.log.write(LogLevel::Error, &format!("effect {} panicked", effect.name()));
    }
}
