//! The order in which pages are asked for: visible ones first, then neighbours, then thumbnails.
//!
//! Work that is cancelled before it starts never reaches the engine, so fast scrolling does not flood it. Background work
//! (thumbnails) gives way: it starts only while nothing more urgent waits or runs, after a short quiet spell, and one at
//! a time. The engine draws a document on one thread, so a thumbnail that got in first would hold up the page the
//! reader is looking at.
// Ported: $SRC packages/react/src/load-queue.ts

use std::collections::BTreeMap;
use std::time::Duration;

/// How soon something is needed; smaller goes first.
pub type Priority = u8;

pub const VISIBLE: Priority = 0;
pub const NEIGHBOUR: Priority = 1;
/// From here on it is background work.
pub const BACKGROUND: Priority = 2;
/// Requests to the engine that may run at once.
const MOST_AT_ONCE: usize = 3;
/// Time without foreground work before background work may start (a few frames, with room for a slow machine).
pub const QUIET: Duration = Duration::from_millis(80);

#[derive(Clone)]
struct Task<T> {
    key: String,
    priority: Priority,
    /// Equal priorities run in the order they came.
    order: u64,
    work: T,
}

/// What to do with the timer of the quiet spell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuietTimer {
    Keep,
    Start,
    Stop,
}

#[derive(Clone)]
pub struct Queue<T> {
    waiting: Vec<Task<T>>,
    /// Key → whether it is background work.
    running: BTreeMap<String, bool>,
    last: u64,
    /// The foreground has been idle for the quiet spell; any foreground activity ends it.
    is_quiet: bool,
    is_timer_on: bool,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self { waiting: Vec::new(), running: BTreeMap::new(), last: 0, is_quiet: false, is_timer_on: false }
    }
}

impl<T> Queue<T> {
    /// Asks for something. What waits already only changes its place, what runs already is shared.
    pub fn add(&mut self, key: &str, priority: Priority, work: T) {
        // It is on its way: whoever asks now gets the same one
        if self.running.contains_key(key) {
            return;
        }
        // Coming into view makes a waiting neighbour urgent
        if let Some(task) = self.waiting.iter_mut().find(|task| task.key == key) {
            task.priority = priority;
        } else {
            self.last += 1;
            self.waiting.push(Task { key: key.to_owned(), priority, order: self.last, work });
        }
        if priority < BACKGROUND {
            self.is_quiet = false;
        }
    }

    /// No longer wanted: it leaves at once. `true` when it runs and has to be stopped.
    pub fn cancel(&mut self, key: &str) -> bool {
        self.waiting.retain(|task| task.key != key);
        self.finish(key)
    }

    /// It has ended. `false` when it was not running, that is, cancelled before.
    pub fn finish(&mut self, key: &str) -> bool {
        // The foreground was busy until now; background work that ends disturbs nobody
        let was_background = self.running.remove(key);
        if was_background == Some(false) {
            self.is_quiet = false;
        }
        was_background.is_some()
    }

    /// The quiet spell has passed.
    pub fn quiet(&mut self) {
        (self.is_quiet, self.is_timer_on) = (true, false);
    }

    /// What starts now, most urgent first, and what the timer has to do.
    pub fn start(&mut self) -> (Vec<(String, T)>, QuietTimer) {
        let mut started = Vec::new();
        while self.running.len() < MOST_AT_ONCE {
            let urgent = self.waiting.iter().enumerate().min_by_key(|(_, task)| (task.priority, task.order));
            let Some((at, is_background)) = urgent.map(|(at, task)| (at, task.priority >= BACKGROUND)) else { break };
            // The most urgent one is background work: it needs the quiet spell and an idle engine
            if is_background && (!self.running.is_empty() || !self.is_quiet) {
                break;
            }
            // It leaves the waiting ones and takes a slot
            let task = self.waiting.swap_remove(at);
            self.running.insert(task.key.clone(), is_background);
            started.push((task.key, task.work));
        }
        (started, self.timer())
    }

    /// The spell is measured only while background work waits and nothing else happens.
    fn timer(&mut self) -> QuietTimer {
        let is_needed = !self.is_quiet && self.running.is_empty() && !self.waiting.is_empty();
        // Started once: more thumbnails do not make the spell longer
        match (std::mem::replace(&mut self.is_timer_on, is_needed), is_needed) {
            (false, true) => QuietTimer::Start,
            (true, false) => QuietTimer::Stop,
            _ => QuietTimer::Keep,
        }
    }

    /// Waiting and running, in no order.
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.waiting.iter().map(|task| &task.key).chain(self.running.keys())
    }
}
