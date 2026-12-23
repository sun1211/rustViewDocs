//! The app's side: a call is a frame out and one answer back. A thread reads the answers; callers wait for theirs and
//! notice a cancel, a dead engine and an engine that hangs (ARCHITECTURE §10, approved difference L4).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use vd_contracts::{CancelToken, EngineError};

use crate::encode;
use crate::frame::{FrameKind, read_frame, write_frame};
use crate::message::{Answer, Request, decode_answer};

/// How often a waiting caller looks at its cancel token, which cannot wake it.
const CANCEL_POLL: Duration = Duration::from_millis(5);

/// How long an answer may take before the engine counts as hung.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallTimes {
    /// Added to the deadline of a call that has one: the engine answers `Timeout` itself when it can.
    pub grace: Duration,
    /// For a call without a deadline.
    pub other: Duration,
}

impl Default for CallTimes {
    fn default() -> Self {
        // ARCHITECTURE §10
        Self { grace: Duration::from_secs(5), other: Duration::from_secs(60) }
    }
}

enum Slot {
    Waiting,
    Answered(Vec<u8>),
    /// The caller has gone; the answer is dropped when it comes.
    Abandoned,
}

struct Pending {
    slot: Slot,
    /// The longest this request may run.
    limit: Duration,
    is_foreground: bool,
    /// An open: if its answer comes after the caller left, the document has to be closed.
    is_open: bool,
}

struct State {
    /// By id, which is the order the engine runs them in.
    pending: BTreeMap<u32, Pending>,
    next_id: u32,
    /// When the oldest unanswered request became the oldest: the engine works on it since then.
    head_since: Instant,
    closed: bool,
    /// The request the engine hung on.
    hung: Option<u32>,
}

impl State {
    fn head(&self) -> Option<(u32, Duration)> {
        let unanswered = |pending: &Pending| !matches!(pending.slot, Slot::Answered(_));
        self.pending.iter().find(|(_, pending)| unanswered(pending)).map(|(id, pending)| (*id, pending.limit))
    }

    /// Changes the pending requests; the clock starts again when another one becomes the oldest.
    fn update<R>(&mut self, change: impl FnOnce(&mut Self) -> R) -> R {
        // Compared by id: answers to later requests do not touch the clock
        let before = self.head().map(|(id, _)| id);
        let result = change(self);
        if self.head().map(|(id, _)| id) != before {
            self.head_since = Instant::now();
        }
        result
    }
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    /// `None` once closed: dropping it is the end of input that tells the engine to exit.
    output: Mutex<Option<Box<dyn Write + Send>>>,
    /// Ends the engine process.
    kill: Box<dyn Fn() + Send + Sync>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn stopped() -> EngineError {
    EngineError::Engine { message: "the engine stopped".into() }
}

impl Shared {
    fn close(&self) {
        lock(&self.state).closed = true;
        self.changed.notify_all();
    }

    /// Writes one request and returns its id.
    fn send(&self, request: Request, limit: Duration) -> Result<u32, EngineError> {
        let is_open = matches!(request, Request::Open(_));
        // What the reader of a page waits for; opening waits for a file instead (`$SRC` UNCOUNTED_METHODS)
        let is_foreground = matches!(request, Request::Call { .. });
        let body = encode(request)?;
        // Held from taking the id to the last byte: ids go out in order
        let mut output = lock(&self.output);
        let id = {
            let mut state = lock(&self.state);
            if state.closed {
                return Err(stopped());
            }
            // Registered before it is written, because the answer can come at once
            let id = state.next_id;
            state.next_id = state.next_id.wrapping_add(1);
            let pending = Pending { slot: Slot::Waiting, limit, is_foreground, is_open };
            state.update(|state| state.pending.insert(id, pending));
            id
        };
        let written = output.as_mut().map(|out| write_frame(out, FrameKind::Request, id, &body.parts()));
        match written {
            Some(Ok(())) => {}
            // Refused for its size before a byte was written: the connection is still good
            Some(Err(error)) if error.kind() == std::io::ErrorKind::InvalidInput => {
                lock(&self.state).update(|state| state.pending.remove(&id));
                return Err(EngineError::Limit { limit: "maxFrameBytes".into(), value: None, max: None });
            }
            _ => {
                self.close();
                return Err(stopped());
            }
        }
        let mut state = lock(&self.state);
        // Sending a large file takes time that the engine did not have
        if state.head().is_some_and(|(head, _)| head == id) {
            state.head_since = Instant::now();
        }
        Ok(id)
    }

    fn wait(&self, id: u32, operation: &str, cancel: &CancelToken) -> Result<Answer, EngineError> {
        let mut state = lock(&self.state);
        loop {
            // 1. The answer wins over everything that happened since
            if matches!(state.pending.get(&id), Some(Pending { slot: Slot::Answered(_), .. })) {
                let answered = state.pending.remove(&id);
                drop(state);
                let Some(Pending { slot: Slot::Answered(body), .. }) = answered else { return Err(stopped()) };
                return decode_answer(&body);
            }
            // 2. No answer will come any more
            if state.closed {
                state.pending.remove(&id);
                let hung = state.hung == Some(id);
                return Err(if hung { EngineError::Timeout { operation: operation.into() } } else { stopped() });
            }
            // 3. The caller gave up: it is told at once, the engine as soon as the pipe is free
            if cancel.is_cancelled() {
                if let Some(pending) = state.pending.get_mut(&id) {
                    pending.slot = Slot::Abandoned;
                }
                drop(state);
                if let Some(out) = lock(&self.output).as_mut() {
                    // A write that fails means a dead engine, which the reading thread reports
                    write_frame(out, FrameKind::Cancel, id, &[]).ok();
                }
                return Err(EngineError::Cancelled);
            }
            // 4. The engine works on the oldest request; past its time it hangs, whoever is waiting
            let head = state.head();
            if let Some((head, limit)) = head
                && state.head_since.elapsed() > limit
            {
                state.hung = Some(head);
                state.closed = true;
                self.changed.notify_all();
                drop(state);
                (self.kill)();
                state = lock(&self.state);
                continue;
            }
            state = self.changed.wait_timeout(state, CANCEL_POLL).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Hands an answer to its caller. Returns the document that nobody waits for any more.
    fn deliver(&self, id: u32, body: Vec<u8>) -> Option<u32> {
        let mut state = lock(&self.state);
        let abandoned = state.update(|state| {
            // An id that is not pending is ignored: each request has one answer
            let pending = state.pending.get_mut(&id)?;
            match pending.slot {
                Slot::Waiting => {
                    pending.slot = Slot::Answered(body);
                    None
                }
                // A second answer: the caller has not fetched the first yet, and keeps it
                Slot::Answered(_) => None,
                // Only an open leaves something behind
                Slot::Abandoned => state.pending.remove(&id).filter(|pending| pending.is_open).map(|_| body),
            }
        });
        self.changed.notify_all();
        drop(state);
        match decode_answer(&abandoned?) {
            Ok(Answer::Opened(opened)) => Some(opened.doc),
            _ => None,
        }
    }

    /// A request without a caller: its answer is dropped.
    fn post(&self, request: Request, limit: Duration) {
        // A dead engine holds no document to close
        if let Ok(id) = self.send(request, limit) {
            lock(&self.state).update(|state| {
                match state.pending.get_mut(&id) {
                    // Answered already, or the answer is still to come
                    Some(Pending { slot: Slot::Answered(_), .. }) => drop(state.pending.remove(&id)),
                    Some(pending) => pending.slot = Slot::Abandoned,
                    None => {}
                }
            });
        }
    }
}

/// One engine process, as long as it lives. Dropping it closes the engine's input, at which the engine exits.
pub struct Connection {
    shared: Arc<Shared>,
    times: CallTimes,
}

impl Connection {
    /// Talks over the pipes of a started engine. `kill` ends its process: when it hangs, or when what it sends is no
    /// frame.
    #[must_use]
    pub fn new(
        mut input: Box<dyn Read + Send>,
        output: Box<dyn Write + Send>,
        times: CallTimes,
        kill: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        // Nothing is pending yet
        let state =
            State { pending: BTreeMap::new(), next_id: 1, head_since: Instant::now(), closed: false, hung: None };
        let output = Mutex::new(Some(output));
        let shared = Arc::new(Shared { state: Mutex::new(state), changed: Condvar::new(), output, kill });
        let reader = shared.clone();
        std::thread::spawn(move || {
            // Until the pipe ends; every length is checked by `read_frame`
            while let Ok(frame) = read_frame(&mut input) {
                if frame.kind == FrameKind::Response
                    && let Some(doc) = reader.deliver(frame.id, frame.body)
                {
                    // On its own thread: a write from here could wait for a caller that waits for this thread to read
                    let closer = reader.clone();
                    std::thread::spawn(move || closer.post(Request::Close { doc }, times.other));
                }
            }
            // Dead, or not to be trusted any more: ending it is harmless in the first case
            reader.close();
            (reader.kill)();
        });
        Self { shared, times }
    }

    /// Sends a request and waits for its answer. `deadline` is what the engine itself holds the request to.
    pub fn call(
        &self,
        request: Request,
        deadline: Option<Duration>,
        cancel: &CancelToken,
    ) -> Result<Answer, EngineError> {
        // Given up before it started: it never reaches the engine
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        let operation = match &request {
            Request::Open(_) => "open",
            Request::Call { call, .. } => call.timed_operation().unwrap_or("engine"),
            _ => "engine",
        };
        // Past this the engine did not keep its own deadline
        let limit = deadline.map_or(self.times.other, |deadline| deadline.saturating_add(self.times.grace));
        let id = self.shared.send(request, limit)?;
        self.shared.wait(id, operation, cancel)
    }

    /// Sends a request whose answer nobody needs.
    pub fn post(&self, request: Request) {
        self.shared.post(request, self.times.other);
    }

    /// Whether the engine is gone.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        lock(&self.shared.state).closed
    }

    /// Calls to open documents that wait for an answer now; indexing gives way to them.
    #[must_use]
    pub fn foreground(&self) -> usize {
        let state = lock(&self.shared.state);
        // After a crash nothing will be answered, so nothing is being waited for
        if state.closed {
            return 0;
        }
        state.pending.values().filter(|p| p.is_foreground && matches!(p.slot, Slot::Waiting)).count()
    }

    /// Ends the connection: every caller that waits is told, and the engine sees the end of its input.
    pub fn close(&self) {
        self.shared.close();
        lock(&self.shared.output).take();
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.close();
    }
}
