//! The dispatcher: one pipeline for every command, whatever asked for it (I3).

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use vd_contracts::{DocumentEngine, Origin};
use vd_platform::{LogLevel, Platform};

use crate::command::{CommandInfo, CommandRequest};
use crate::ctx::{Ctx, Requests};
use crate::effects::{Effect, EffectQueue};
use crate::error::{CommandError, InstallError};
use crate::inbox::{Inbox, Mail};
use crate::install::{Enqueue, Feature, Installer, Registry};
use crate::jobs::{JobKey, Jobs, Progress, Services};
use crate::scheduler::Scheduler;
use crate::store::{ReadView, State};

pub struct KernelParts {
    pub platform: Platform,
    pub engine: Arc<dyn DocumentEngine>,
    /// Installed in this order, which is also the order events are delivered in.
    pub features: Vec<Box<dyn Feature>>,
    /// Called from any thread when `pump` has something to do.
    pub wake: Arc<dyn Fn() + Send + Sync>,
}

/// How one queued command ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub id: String,
    pub origin: Origin,
    pub result: Result<Value, CommandError>,
}

/// What one `pump` did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PumpReport {
    pub outcomes: Vec<Outcome>,
    /// The last full-screen change asked for since the previous report; the shell carries it out.
    pub full_screen: Option<bool>,
}

pub struct Kernel {
    state: Arc<State>,
    registry: Registry,
    queue: VecDeque<Mail>,
    scheduler: Scheduler,
    full_screen: Option<bool>,
    jobs: Jobs,
    services: Arc<Services>,
}

impl Kernel {
    pub fn new(parts: KernelParts) -> Result<Self, InstallError> {
        let mut installer = Installer { feature: "", state: State::default(), registry: Registry::default() };
        let mut installed = Vec::new();
        // One installer goes round, so a clash with an earlier feature is seen
        for feature in &parts.features {
            // Two features with one id would own each other's slices
            if installed.contains(&feature.id()) {
                return Err(InstallError::DuplicateFeature(feature.id()));
            }
            installed.push(feature.id());
            installer.feature = feature.id();
            feature.install(&mut installer)?;
        }
        // Threads start last: a feature that fails to install leaves none behind
        let inbox = Inbox::new(parts.wake);
        let (platform, engine) = (parts.platform, parts.engine);
        let services = Arc::new(Services { platform, engine, effects: EffectQueue::default(), inbox });
        Ok(Self {
            state: Arc::new(installer.state),
            registry: installer.registry,
            queue: VecDeque::new(),
            scheduler: Scheduler::default(),
            full_screen: None,
            jobs: Jobs::new(services.clone()).map_err(InstallError::Threads)?,
            services,
        })
    }

    /// The state now; it does not change while the caller holds it.
    #[must_use]
    pub fn read(&self) -> ReadView {
        ReadView(self.state.clone())
    }

    /// Where other threads post commands.
    #[must_use]
    pub fn inbox(&self) -> Inbox {
        self.services.inbox.clone()
    }

    /// Every command with its metadata, in install order.
    pub fn commands(&self) -> impl Iterator<Item = CommandInfo> + '_ {
        self.registry.infos()
    }

    /// Whether a request would be accepted now, with the reason when not; for menus and buttons.
    pub fn check(&self, request: CommandRequest, origin: Origin) -> Result<(), CommandError> {
        let CommandRequest { id, params } = request;
        let entry = self.registry.command(&id).ok_or(CommandError::Unknown { id })?;
        entry.check(&self.read(), params, origin).map(drop)
    }

    /// Runs one command now and returns its output. What it asked for runs in the next `pump`.
    pub fn dispatch(&mut self, request: CommandRequest, origin: Origin) -> Result<Value, CommandError> {
        // The registry keeps the id, so the log never prints an unknown one, which came from outside
        let known = self.registry.command(&request.id).map(|entry| entry.info.id);
        let started = self.services.platform.clock.monotonic();
        let result = self.execute(request, origin);
        let elapsed = self.services.platform.clock.monotonic().saturating_sub(started);
        self.log(known.unwrap_or("?"), origin, elapsed, &result);
        result
    }

    fn execute(&mut self, request: CommandRequest, origin: Origin) -> Result<Value, CommandError> {
        let CommandRequest { id, params } = request;
        let entry = self.registry.command(&id).ok_or(CommandError::Unknown { id })?;
        let params = entry.check(&ReadView(self.state.clone()), params, origin)?;
        // The command changes a draft. An error returns from here, and the draft and its requests are gone (I2)
        let mut draft = (*self.state).clone();
        let mut ctx = Ctx { state: &mut draft, feature: entry.info.feature, origin, requests: Requests::default() };
        let output = entry.run(&mut ctx, params)?;
        let requests = ctx.requests;
        // Commit: from now on every reader sees all of it
        draft.version += 1;
        self.state = Arc::new(draft);
        self.carry_out(requests);
        Ok(output)
    }

    /// What a committed command asked for: jobs, timers, effects, then its follow-ups and those of its events.
    fn carry_out(&mut self, requests: Requests) {
        // All jobs in one step: the older ones of a key never start
        self.jobs.apply(requests.jobs);
        let now = self.services.platform.clock.monotonic();
        for op in requests.timers {
            self.scheduler.apply(op, now);
        }
        self.queue_effects(requests.effects);
        self.enqueue(requests.follow_ups, Origin::Command);
        // Handlers see the committed state and answer with commands only (§8)
        let mut out = Enqueue::default();
        for event in &requests.events {
            self.registry.publish(&self.read(), event, &mut out);
        }
        self.enqueue(out.0, Origin::Event);
    }

    fn queue_effects(&mut self, effects: Vec<Effect>) {
        let mut queued = false;
        for effect in effects {
            // The window belongs to the shell; everything else goes to the platform
            if let Effect::FullScreen(on) = effect {
                self.full_screen = Some(on);
            } else {
                self.services.effects.push(effect);
                queued = true;
            }
        }
        // One task drains them all, in order
        if queued {
            self.jobs.run_effects();
        }
    }

    fn enqueue(&mut self, requests: Vec<CommandRequest>, origin: Origin) {
        self.queue.extend(requests.into_iter().map(|request| Mail { request, origin, ticket: None }));
    }

    /// Runs everything that waits: follow-ups, due timers and what the inbox holds. Called once per frame.
    /// Mail that arrives meanwhile waits for the next call, so a busy pool cannot keep the frame from drawing.
    pub fn pump(&mut self) -> PumpReport {
        let mut report = PumpReport::default();
        // Follow-ups of an earlier dispatch are in the queue already and stay in front
        let due = self.scheduler.take_due(self.services.platform.clock.monotonic());
        self.enqueue(due, Origin::Timer);
        self.queue.extend(self.services.inbox.take());
        while let Some(mail) = self.queue.pop_front() {
            // A completion of a job that was replaced or cancelled is dropped here (I9)
            if mail.ticket.as_ref().is_some_and(|ticket| !self.jobs.accept(ticket)) {
                continue;
            }
            let (id, origin) = (mail.request.id.clone(), mail.origin);
            let result = self.dispatch(mail.request, origin);
            report.outcomes.push(Outcome { id, origin, result });
        }
        report.full_screen = self.full_screen.take();
        report
    }

    /// Sleeps until there is something to pump, at most `limit`. `false` when nothing came.
    #[must_use]
    pub fn wait(&self, limit: Duration) -> bool {
        self.services.inbox.wait(limit)
    }

    /// The clock time the app must pump at, when nothing wakes it earlier.
    #[must_use]
    pub fn next_timer(&self) -> Option<Duration> {
        self.scheduler.next_due()
    }

    /// How far the current job of a key is; `None` when none is live.
    #[must_use]
    pub fn progress(&self, key: &JobKey) -> Option<Progress> {
        self.jobs.progress(key)
    }

    /// Nothing queued, running, due or waiting for the shell (§17.4).
    #[must_use]
    pub fn is_settled(&self) -> bool {
        // Effects count as jobs. Jobs before the inbox: a job posts its completion before it stops counting as pending
        self.jobs.is_idle()
            && self.services.inbox.is_empty()
            && self.queue.is_empty()
            && self.full_screen.is_none()
            && self.next_timer().is_none_or(|due| due > self.services.platform.clock.monotonic())
    }

    /// Command id, origin, duration and outcome (§15); never parameters, output or an error's text.
    fn log(&self, id: &str, origin: Origin, elapsed: Duration, result: &Result<Value, CommandError>) {
        let (level, outcome) = match result {
            Ok(_) => (LogLevel::Debug, "ok"),
            // Only a bug in the app is an error in the log; E2E suites fail on error lines
            Err(error @ CommandError::Internal { .. }) => (LogLevel::Error, error.kind()),
            Err(error) => (LogLevel::Info, error.kind()),
        };
        // The id is a constant of the app, the origin a name: nothing here came from a document
        let line = format!("command {id} from {origin:?}: {outcome} in {} ms", elapsed.as_millis());
        self.services.platform.log.write(level, &line);
    }
}

impl Drop for Kernel {
    /// Settings asked for just before quitting must still be written.
    fn drop(&mut self) {
        self.services.effects.finish(&self.services.platform);
    }
}
