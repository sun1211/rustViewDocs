//! `DocumentEngine` over the engine process: starts it, gives it the fonts, and says when it has ended. When to start it
//! again is decided by the commands of this feature.

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, RwLock};
use std::time::Duration;

use vd_contracts::{
    CancelToken, DocumentEngine, ENGINE_API_VERSION, EngineCapabilities, EngineDetection, EngineDocument, EngineError,
    EngineOpenRequest, FontFile, Origin,
};
use vd_ipc::{
    Answer, Blob, CallTimes, Connection, EngineStats, OpenRequest, PROTOCOL_VERSION, Request, WireFont, WirePassword,
};
use vd_kernel::{CommandRequest, Inbox};
use vd_platform::{Clock, EngineHost};

use crate::handles::{remote_document, unexpected, value_of};
use crate::{Ended, Exited};

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The fonts of the app, once per id.
// Ported: $SRC packages/core/src/services/font-service.ts
#[derive(Default)]
struct Fonts {
    files: Vec<FontFile>,
    ids: HashSet<String>,
}

pub struct RemoteEngine {
    host: Arc<dyn EngineHost>,
    clock: Arc<dyn Clock>,
    times: CallTimes,
    /// Told by the engine at its first start; the same program answers the same every time.
    capabilities: OnceLock<EngineCapabilities>,
    before_start: EngineCapabilities,
    /// The engine that runs now. Handles hold their own connection, so those of an older engine stay dead.
    connection: RwLock<Option<Arc<Connection>>>,
    fonts: Mutex<Fonts>,
    renders: Arc<AtomicU64>,
    /// Where exits are reported; set once the kernel exists.
    inbox: OnceLock<Inbox>,
}

impl RemoteEngine {
    #[must_use]
    pub fn new(host: Arc<dyn EngineHost>, clock: Arc<dyn Clock>) -> Self {
        Self::with_times(host, clock, CallTimes::default())
    }

    /// With other waiting times than §10 has, for tests of an engine that hangs.
    #[must_use]
    pub fn with_times(host: Arc<dyn EngineHost>, clock: Arc<dyn Clock>, times: CallTimes) -> Self {
        Self {
            host,
            clock,
            times,
            // Nothing is supported before the engine has said so
            capabilities: OnceLock::new(),
            before_start: EngineCapabilities::default(),
            // No engine runs until the feature starts one
            connection: RwLock::default(),
            fonts: Mutex::default(),
            renders: Arc::default(),
            inbox: OnceLock::new(),
        }
    }

    /// Reports exits to this kernel from now on. The kernel is built with the engine, so it cannot be a parameter of `new`.
    pub fn report_to(&self, inbox: Inbox) {
        // A second kernel would be a mistake of the composition root; the first one stays
        self.inbox.set(inbox).ok();
    }

    /// Milliseconds on the clock that restarts are counted by.
    pub(crate) fn now_ms(&self) -> i64 {
        i64::try_from(self.clock.monotonic().as_millis()).unwrap_or(i64::MAX)
    }

    /// Starts an engine process, agrees on the protocol and hands over the fonts. Blocks: only a job calls it.
    pub(crate) fn start(&self, generation: u64) -> Result<(), EngineError> {
        let (inbox, clock) = (self.inbox.get().cloned(), self.clock.clone());
        let child = self.host.spawn(Box::new(move |_exit| {
            // Every exit counts, also a clean one: nobody asked the engine to end
            let at_ms = i64::try_from(clock.monotonic().as_millis()).unwrap_or(i64::MAX);
            if let Some(inbox) = inbox {
                inbox.post(CommandRequest::of::<Exited>(Ended { generation, at_ms }), Origin::EngineExit);
            }
        }))?;
        let process = child.process;
        let kill = Box::new(move || drop(process.kill()));
        let connection = Arc::new(Connection::new(child.from_engine, child.to_engine, self.times, kill));
        // The first exchange proves that this is our engine
        let hello = Request::Hello { version: PROTOCOL_VERSION };
        let capabilities = value_of!(
            connection.call(hello, None, &CancelToken::default()),
            Answer::Hello { version: PROTOCOL_VERSION, api_version: ENGINE_API_VERSION, capabilities } => capabilities.0
        )?;
        self.capabilities.get_or_init(|| capabilities);
        // Held until the engine is in place, so a font registered meanwhile reaches this engine too
        let fonts = lock(&self.fonts);
        if !fonts.files.is_empty() {
            send_fonts(&connection, &fonts.files)?;
        }
        *self.connection.write().unwrap_or_else(PoisonError::into_inner) = Some(connection);
        Ok(())
    }

    /// The running engine.
    fn connection(&self) -> Result<Arc<Connection>, EngineError> {
        let connection = self.connection.read().unwrap_or_else(PoisonError::into_inner).clone();
        // Starting, restarting or stopped
        let is_running = |connection: &Arc<Connection>| !connection.is_closed();
        connection.filter(is_running).ok_or_else(|| EngineError::EngineUnavailable { engine: "engine".into() })
    }

    /// Registers the fonts whose id is new and returns how many there were. An engine that starts later gets them too.
    pub fn add_fonts(&self, fonts: &[FontFile]) -> Result<usize, EngineError> {
        let mut known = lock(&self.fonts);
        let mut fresh = Vec::new();
        for font in fonts {
            // `insert` is false for an id that is there, also twice in one call
            if known.ids.insert(font.id.clone()) {
                fresh.push(font.clone());
            }
        }
        known.files.extend_from_slice(&fresh);
        // Without an engine they wait for the next start
        if let (false, Ok(connection)) = (fresh.is_empty(), self.connection()) {
            send_fonts(&connection, &fresh)?;
        }
        Ok(fresh.len())
    }

    /// What the engine holds now.
    pub fn stats(&self) -> Result<EngineStats, EngineError> {
        value_of!(self.connection()?.call(Request::Stats, None, &CancelToken::default()), Answer::Stats(stats) => stats)
    }

    /// Pictures asked for since the app started; tests look for one that was not needed.
    #[must_use]
    pub fn renders(&self) -> u64 {
        self.renders.load(Ordering::Relaxed)
    }

    /// Calls that somebody waits for now; indexing gives way to them.
    #[must_use]
    pub fn foreground(&self) -> usize {
        self.connection().map_or(0, |connection| connection.foreground())
    }
}

fn send_fonts(connection: &Connection, fonts: &[FontFile]) -> Result<(), EngineError> {
    let request = Request::RegisterFonts { fonts: fonts.iter().map(WireFont::from).collect() };
    value_of!(connection.call(request, None, &CancelToken::default()), Answer::Done => ())
}

impl DocumentEngine for RemoteEngine {
    fn api_version(&self) -> u32 {
        ENGINE_API_VERSION
    }

    fn capabilities(&self) -> &EngineCapabilities {
        self.capabilities.get().unwrap_or(&self.before_start)
    }

    fn detect(&self, head: &[u8], name: &str) -> Option<EngineDetection> {
        let request = Request::Detect { head: Blob(head.into()), name: name.to_owned() };
        let answer = self.connection().and_then(|c| c.call(request, None, &CancelToken::default()));
        value_of!(answer, Answer::Detection(detection) => detection).ok().flatten()
    }

    fn open(&self, request: EngineOpenRequest, cancel: &CancelToken) -> Result<EngineDocument, EngineError> {
        let connection = self.connection()?;
        let deadline = Duration::from_millis(request.limits.max_open_millis);
        let open = OpenRequest {
            // Shared, not copied: the frame is written from the same bytes
            bytes: Blob(request.bytes),
            password: request.password.as_ref().map(WirePassword::from),
            name: request.name,
            limits: request.limits,
            today: request.today,
        };
        let answer = connection.call(Request::Open(Box::new(open)), Some(deadline), cancel);
        // The handle keeps this connection, so it dies with this engine
        let opened = value_of!(answer, Answer::Opened(opened) => *opened)?;
        remote_document(connection, opened, deadline, Arc::clone(&self.renders))
    }

    fn register_fonts(&self, fonts: &[FontFile]) -> Result<(), EngineError> {
        self.add_fonts(fonts).map(drop)
    }

    fn release_memory(&self) {
        // A dead engine holds nothing
        if let Ok(connection) = self.connection() {
            connection.post(Request::ReleaseMemory);
        }
    }
}
