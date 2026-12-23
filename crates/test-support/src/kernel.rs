//! The test kernel (ARCHITECTURE §17): the real kernel with chosen features, the fake platform and a fake or real
//! engine. Tests run commands and wait until everything has settled, never for a fixed time.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use vd_contracts::{
    CancelToken, DocumentEngine, ENGINE_API_VERSION, EngineCapabilities, EngineDetection, EngineDocument, EngineError,
    EngineOpenRequest, FontFile, Origin,
};
use vd_kernel::{CommandRequest, Event, Feature, InstallError, Installer, Kernel, KernelParts, Outcome};
use vd_platform::Clock;
use vd_platform::fake::FakePlatform;

/// How long a test may take to settle; reached only when something hangs.
const SETTLE_TIMEOUT: Duration = Duration::from_secs(20);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The kernel still had work after `SETTLE_TIMEOUT`.
#[derive(Debug, thiserror::Error)]
#[error("the kernel did not settle in {SETTLE_TIMEOUT:?}")]
pub struct Unsettled;

/// Counts wake-ups, so one that comes between a check and the wait is not lost.
#[derive(Default)]
struct Bell {
    rings: Mutex<u64>,
    rung: Condvar,
}

impl Bell {
    fn ring(&self) {
        *lock(&self.rings) += 1;
        self.rung.notify_all();
    }

    fn count(&self) -> u64 {
        *lock(&self.rings)
    }

    /// Waits until the bell has rung more than `seen` times; `false` at the deadline.
    fn wait_past(&self, seen: u64, deadline: Instant) -> bool {
        // The lock is held from the check to the wait, so no ring can fall between
        let mut rings = lock(&self.rings);
        while *rings <= seen {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            // A spurious wake-up only checks again
            rings = self.rung.wait_timeout(rings, left).unwrap_or_else(PoisonError::into_inner).0;
        }
        true
    }
}

type Recorder = Box<dyn Fn(&mut Installer) + Send + Sync>;

/// Installed last: keeps the events a test asked to see.
struct Probe(Vec<Recorder>);

impl Feature for Probe {
    fn id(&self) -> &'static str {
        "test-probe"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // Installed after the features under test, so their handlers ran before
        for recorder in &self.0 {
            recorder(installer);
        }
        Ok(())
    }
}

/// Events of one type, in the order they were delivered.
pub struct Recorded<E>(Arc<Mutex<Vec<E>>>);

impl<E: Clone> Recorded<E> {
    #[must_use]
    pub fn all(&self) -> Vec<E> {
        lock(&self.0).clone()
    }
}

pub struct TestKernelBuilder {
    platform: FakePlatform,
    engine: Arc<dyn DocumentEngine>,
    features: Vec<Box<dyn Feature>>,
    recorders: Vec<Recorder>,
}

impl Default for TestKernelBuilder {
    fn default() -> Self {
        Self {
            // No feature, no file and an engine that opens nothing
            platform: FakePlatform::default(),
            engine: Arc::new(FakeEngine::default()),
            features: Vec::new(),
            recorders: Vec::new(),
        }
    }
}

impl TestKernelBuilder {
    #[must_use]
    pub fn feature(mut self, feature: impl Feature) -> Self {
        self.features.push(Box::new(feature));
        self
    }

    /// A real engine, or a `FakeEngine` the test has set up.
    #[must_use]
    pub fn engine(mut self, engine: Arc<dyn DocumentEngine>) -> Self {
        self.engine = engine;
        self
    }

    /// Fakes the test has filled before the start (files, stored settings).
    #[must_use]
    pub fn platform(mut self, platform: FakePlatform) -> Self {
        self.platform = platform;
        self
    }

    /// Keeps every event of type `E` that is emitted.
    #[must_use]
    pub fn record<E: Event + Clone>(&mut self) -> Recorded<E> {
        // The test keeps one handle, the probe feature the other
        let list = Arc::new(Mutex::new(Vec::new()));
        let shared = list.clone();
        self.recorders.push(Box::new(move |installer| {
            // Each install gets its own handle to the same list
            let shared = shared.clone();
            installer.on(move |_view, event: &E, _out| lock(&shared).push(event.clone()));
        }));
        Recorded(list)
    }

    pub fn build(mut self) -> Result<TestKernel, InstallError> {
        self.features.push(Box::new(Probe(self.recorders)));
        // Pool threads ring the bell, the test waits for it
        let bell = Arc::new(Bell::default());
        let ring = bell.clone();
        let kernel = Kernel::new(KernelParts {
            // The bundle shares the fakes, so the test sees every call
            platform: self.platform.platform(),
            engine: self.engine,
            features: self.features,
            wake: Arc::new(move || ring.ring()),
        })?;
        Ok(TestKernel { kernel, platform: self.platform, full_screen: None, bell })
    }
}

pub struct TestKernel {
    pub kernel: Kernel,
    pub platform: FakePlatform,
    /// The last full-screen change, which the shell would have carried out.
    pub full_screen: Option<bool>,
    bell: Arc<Bell>,
}

impl TestKernel {
    /// Runs a command as if the user asked for it and waits until everything it caused has ended. The first outcome
    /// is the command's own.
    pub fn run(&mut self, request: CommandRequest) -> Result<Vec<Outcome>, Unsettled> {
        self.kernel.inbox().post(request, Origin::Ui);
        self.settle()
    }

    /// Pumps until nothing is queued, running or due, and returns how every command ended.
    pub fn settle(&mut self) -> Result<Vec<Outcome>, Unsettled> {
        let deadline = Instant::now() + SETTLE_TIMEOUT;
        let mut outcomes = Vec::new();
        loop {
            // Read before the work: a ring during it makes the wait below return at once
            let seen = self.bell.count();
            let report = self.kernel.pump();
            outcomes.extend(report.outcomes);
            self.full_screen = report.full_screen.or(self.full_screen);
            // Checked after the pump: it may have started new jobs
            if self.kernel.is_settled() {
                return Ok(outcomes);
            }
            // A timer that became due during the pump rings no bell: pump again at once
            let now = self.platform.clock.monotonic();
            if self.kernel.next_timer().is_some_and(|due| due <= now) && Instant::now() < deadline {
                continue;
            }
            if !self.bell.wait_past(seen, deadline) {
                return Err(Unsettled);
            }
        }
    }

    /// Moves the fake clock and settles, so timers that became due run.
    pub fn advance(&mut self, by: Duration) -> Result<Vec<Outcome>, Unsettled> {
        self.platform.clock.advance(by);
        self.settle()
    }
}

type OnOpen = Box<dyn Fn(&EngineOpenRequest, &CancelToken) -> Result<EngineDocument, EngineError> + Send + Sync>;

/// An engine that parses nothing: it answers what the test told it, and records what it was asked.
#[derive(Default)]
pub struct FakeEngine {
    capabilities: EngineCapabilities,
    detections: HashMap<String, EngineDetection>,
    on_open: Option<OnOpen>,
    opened: Mutex<Vec<String>>,
    fonts: Mutex<Vec<String>>,
    released: Mutex<u32>,
}

impl FakeEngine {
    #[must_use]
    pub fn with_capabilities(mut self, capabilities: EngineCapabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    /// What `detect` answers for a file name.
    #[must_use]
    pub fn with_detection(mut self, name: &str, detection: EngineDetection) -> Self {
        self.detections.insert(name.to_owned(), detection);
        self
    }

    /// What `open` does; without it every open is an unsupported format.
    #[must_use]
    pub fn with_open(
        mut self,
        open: impl Fn(&EngineOpenRequest, &CancelToken) -> Result<EngineDocument, EngineError> + Send + Sync + 'static,
    ) -> Self {
        self.on_open = Some(Box::new(open));
        self
    }

    /// Names of the files `open` was called with.
    #[must_use]
    pub fn opened(&self) -> Vec<String> {
        lock(&self.opened).clone()
    }

    /// How often `release_memory` was called.
    #[must_use]
    pub fn released(&self) -> u32 {
        *lock(&self.released)
    }

    /// Ids of the registered fonts.
    #[must_use]
    pub fn fonts(&self) -> Vec<String> {
        lock(&self.fonts).clone()
    }
}

impl DocumentEngine for FakeEngine {
    fn api_version(&self) -> u32 {
        ENGINE_API_VERSION
    }

    fn capabilities(&self) -> &EngineCapabilities {
        &self.capabilities
    }

    fn detect(&self, _head: &[u8], name: &str) -> Option<EngineDetection> {
        self.detections.get(name).cloned()
    }

    fn open(&self, request: EngineOpenRequest, cancel: &CancelToken) -> Result<EngineDocument, EngineError> {
        lock(&self.opened).push(request.name.clone());
        // Outside the lock, so a scripted open may block while the test looks at the calls
        match &self.on_open {
            Some(open) => open(&request, cancel),
            None => Err(EngineError::UnsupportedFormat { format: "fake".into(), legacy: false }),
        }
    }

    fn register_fonts(&self, fonts: &[FontFile]) -> Result<(), EngineError> {
        lock(&self.fonts).extend(fonts.iter().map(|font| font.id.clone()));
        Ok(())
    }

    fn release_memory(&self) {
        *lock(&self.released) += 1;
    }
}
