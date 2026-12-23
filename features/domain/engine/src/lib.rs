//! L3: the engine process: it is started, watched, started again when it ends, and given up on when it cannot stay up.
// Ported: $SRC apps/desktop/src/main/engine-process.ts, packages/core/src/services/app-service.ts

mod handles;
mod platform;
mod remote_engine;

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use vd_contracts::{EngineRestarted, EngineStatus, MemoryLevel, MemoryRelease, Origin};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, InstallError, Installer, JobEnv, JobSpec,
    Origins, Pool,
};
use vd_platform::LogLevel;
use vd_viewer_model::capabilities::{PlatformCapabilities, derive_capabilities};
use vd_viewer_model::host_policy::{RESTART_WINDOW_MS, RestartDecision, next_restart};

pub use platform::desktop_platform;
pub use remote_engine::RemoteEngine;

/// The timer of the next start.
const RESTART_TIMER: &str = "engine.restart";

/// What only this feature needs to know.
#[derive(Clone)]
struct Supervisor {
    engine: Arc<RemoteEngine>,
    /// Counts the starts: a message about an older engine is told by its number.
    generation: u64,
    /// This engine is starting or running.
    is_up: bool,
    /// When engines ended, within the last minute.
    exits: Vec<i64>,
}

/// An engine that ended, and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Ended {
    pub generation: u64,
    pub at_ms: i64,
}

/// Starts the engine: at launch, and when a restart is due.
pub struct Start;

impl Command for Start {
    const ID: &'static str = "engine.start";
    type Params = ();
    type Output = ();

    fn metadata() -> CommandMeta {
        // Not the user: a stopped engine stays down until the app is started again
        CommandMeta { origins: Origins::Only(&[Origin::Launch, Origin::Timer]), ..CommandMeta::default() }
    }

    fn run(ctx: &mut Ctx<'_>, _params: ()) -> Result<(), CommandError> {
        let supervisor = ctx.slice_mut::<Supervisor>()?;
        // One engine at a time
        if supervisor.is_up {
            return Ok(());
        }
        supervisor.is_up = true;
        // The number tells messages of this engine from those of an older one
        supervisor.generation += 1;
        let (engine, generation) = (supervisor.engine.clone(), supervisor.generation);
        let run = Box::new(move |env: &JobEnv<'_>| start_job(env, &engine, generation));
        ctx.start_job(JobSpec { pool: Pool::Io, key: None, name: "engine.start", run });
        Ok(())
    }
}

fn start_job(env: &JobEnv<'_>, engine: &RemoteEngine, generation: u64) -> CommandRequest {
    // The bundled pack only, as `$SRC`; a pack that cannot be read is a broken install, and nothing would draw right
    let fonts = env.platform.fonts.bundled_fonts().and_then(|pack| engine.add_fonts(&pack));
    let started = fonts.and_then(|_| engine.start(generation));
    if let Err(error) = &started {
        env.platform.log.write(LogLevel::Warn, &format!("engine start failed: {}", error.kind()));
    }
    // The moment is taken here: a command has no clock
    let ended = Ended { generation, at_ms: engine.now_ms() };
    CommandRequest::of::<Started>(StartedParams { ended: started.is_err().then_some(ended), generation })
}

#[derive(Serialize, Deserialize)]
struct StartedParams {
    generation: u64,
    /// Set when it could not be started.
    ended: Option<Ended>,
}

struct Started;

impl Command for Started {
    const ID: &'static str = "engine.started";
    type Params = StartedParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        CommandMeta { origins: Origins::Only(&[Origin::Job]), ..CommandMeta::default() }
    }

    fn run(ctx: &mut Ctx<'_>, params: StartedParams) -> Result<(), CommandError> {
        // A failed start is an exit like any other
        if let Some(ended) = params.ended {
            return engine_ended(ctx, ended);
        }
        let supervisor = ctx.slice::<Supervisor>()?;
        // It may have ended between its start and this message
        if !supervisor.is_up || supervisor.generation != params.generation {
            return Ok(());
        }
        let capabilities =
            derive_capabilities(&desktop_platform(), vd_contracts::DocumentEngine::capabilities(&*supervisor.engine));
        *ctx.slice_mut::<PlatformCapabilities>()? = capabilities;
        *ctx.slice_mut::<EngineStatus>()? = EngineStatus::Ready;
        // The first start is no restart
        if params.generation > 1 {
            ctx.emit(EngineRestarted);
        }
        Ok(())
    }
}

/// The engine process has ended.
struct Exited;

impl Command for Exited {
    const ID: &'static str = "engine.exited";
    type Params = Ended;
    type Output = ();

    fn metadata() -> CommandMeta {
        CommandMeta { origins: Origins::Only(&[Origin::EngineExit]), ..CommandMeta::default() }
    }

    fn run(ctx: &mut Ctx<'_>, ended: Ended) -> Result<(), CommandError> {
        engine_ended(ctx, ended)
    }
}

/// Starts the engine again after the delay of the policy, or stays down.
fn engine_ended(ctx: &mut Ctx<'_>, ended: Ended) -> Result<(), CommandError> {
    let supervisor = ctx.slice_mut::<Supervisor>()?;
    // An engine ends once: a failed start is told by its job and by its exit, whichever comes first counts
    if !supervisor.is_up || supervisor.generation != ended.generation {
        return Ok(());
    }
    supervisor.is_up = false;
    // Decided on the exits before this one
    let decision = next_restart(&supervisor.exits, ended.at_ms);
    supervisor.exits.push(ended.at_ms);
    // Older exits never count again
    supervisor.exits.retain(|at| ended.at_ms.saturating_sub(*at) < RESTART_WINDOW_MS);
    let attempt = u32::try_from(supervisor.exits.len()).unwrap_or(u32::MAX);
    let status = match decision {
        RestartDecision::Restart { delay_ms } => {
            ctx.schedule(RESTART_TIMER, Duration::from_millis(delay_ms), CommandRequest::of::<Start>(()));
            EngineStatus::Restarting { attempt }
        }
        RestartDecision::GiveUp => EngineStatus::Stopped,
    };
    *ctx.slice_mut::<EngineStatus>()? = status;
    Ok(())
}

/// Tells the engine to drop what it can build again. Open documents stay.
pub struct ReleaseMemory;

impl Command for ReleaseMemory {
    const ID: &'static str = "engine.releaseMemory";
    type Params = MemoryLevel;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, _level: MemoryLevel) -> Result<(), CommandError> {
        // The engine has one kind of cache, so both levels do the same here
        let run = Box::new(|env: &JobEnv<'_>| {
            env.engine.release_memory();
            CommandRequest::of::<MemoryReleased>(())
        });
        ctx.start_job(JobSpec { pool: Pool::Io, key: None, name: "engine.releaseMemory", run });
        Ok(())
    }
}

/// The completion of `ReleaseMemory`; nothing visible changes.
struct MemoryReleased;

impl Command for MemoryReleased {
    const ID: &'static str = "engine.memoryReleased";
    type Params = ();
    type Output = ();

    fn metadata() -> CommandMeta {
        CommandMeta { origins: Origins::Only(&[Origin::Job]), ..CommandMeta::default() }
    }

    fn run(_ctx: &mut Ctx<'_>, _params: ()) -> Result<(), CommandError> {
        Ok(())
    }
}

/// Supervises `engine`, which is also the engine of the kernel.
pub struct EngineFeature {
    pub engine: Arc<RemoteEngine>,
}

impl Feature for EngineFeature {
    fn id(&self) -> &'static str {
        "engine"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        installer.slice(EngineStatus::default())?;
        // Empty until the engine has said what it can do
        installer.slice(PlatformCapabilities::default())?;
        installer.slice(Supervisor { engine: self.engine.clone(), generation: 0, is_up: false, exits: Vec::new() })?;
        installer.command::<Start>()?;
        installer.command::<Started>()?;
        installer.command::<Exited>()?;
        installer.command::<ReleaseMemory>()?;
        installer.command::<MemoryReleased>()?;
        // Whoever sees the app go idle only says so
        installer.on(|_view, event: &MemoryRelease, out| out.push(CommandRequest::of::<ReleaseMemory>(event.0)));
        Ok(())
    }
}
