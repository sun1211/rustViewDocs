//! When memory is given back: the window hidden for a while, the system idle, asleep or locked.
// Ported: $SRC packages/react/src/use-memory-release.ts, apps/desktop/src/main/main.ts (watchPower)

use std::time::Duration;

use vd_contracts::{MemoryLevel, MemoryRelease, OpenDocuments, Origin};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Inbox, InstallError, Installer, JobEnv, JobKey, JobSpec,
    Pool,
};
use vd_platform::Platform;

use crate::plan::internal;

/// How long the window is hidden before memory is given back; a quick switch to another window costs nothing.
pub const HIDDEN_DELAY: Duration = Duration::from_secs(30);
/// How long nobody touched the computer.
pub const IDLE_RELEASE: Duration = Duration::from_secs(5 * 60);
/// How often that is looked at: the only timer that runs while nothing happens (RS4).
pub const IDLE_POLL: Duration = Duration::from_secs(60);

const HIDDEN_TIMER: &str = "render.hidden";
const IDLE_TIMER: &str = "render.idle";

#[derive(Clone, Default)]
struct Memory {
    /// `HIDDEN_DELAY`, or what a test chose.
    hidden_delay: Duration,
    is_hidden: bool,
    /// The idle time is looked at every minute.
    is_watching: bool,
    /// Given back in this idle spell already.
    is_released: bool,
}

/// Tells the kernel when the system goes to sleep or is locked. Called once by the composition root.
pub fn watch_power(platform: &Platform, inbox: Inbox) -> vd_platform::Result<()> {
    // Sleep and lock mean the same here: nobody will look at the pages for a while
    platform.power.subscribe(Box::new(move |_event| {
        inbox.post(CommandRequest::of::<Suspended>(()), Origin::Watcher);
    }))
}

/// The system goes to sleep or the screen is locked.
pub struct Suspended;

impl Command for Suspended {
    const ID: &'static str = "render.suspended";
    type Params = ();
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Watcher])
    }

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        // At once: there may be no later
        ctx.emit(MemoryRelease(MemoryLevel::Suspend));
        Ok(())
    }
}

/// The window was hidden or minimised (`false`), or can be seen again (`true`).
pub struct Window;

impl Command for Window {
    const ID: &'static str = "render.window";
    type Params = bool;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, is_visible: bool) -> Result<(), CommandError> {
        let memory = ctx.slice_mut::<Memory>()?;
        // Told again without a change: the timer goes on
        if memory.is_hidden != is_visible {
            return Ok(());
        }
        // From here on the other rule holds
        memory.is_hidden = !is_visible;
        let (is_watching, hidden_delay) = (memory.is_watching, memory.hidden_delay);
        if is_visible {
            ctx.cancel_timer(HIDDEN_TIMER);
            if is_watching {
                ctx.schedule(IDLE_TIMER, IDLE_POLL, CommandRequest::of::<LookIdle>(()));
            }
        } else {
            // A hidden window has its own rule
            ctx.schedule(HIDDEN_TIMER, hidden_delay, CommandRequest::of::<Hidden>(()));
            ctx.cancel_timer(IDLE_TIMER);
        }
        Ok(())
    }
}

/// The window has been hidden long enough.
struct Hidden;

impl Command for Hidden {
    const ID: &'static str = "render.hidden";
    type Params = ();
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Timer])
    }

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        ctx.emit(MemoryRelease(MemoryLevel::Background));
        Ok(())
    }
}

/// Looks at the idle time from now on.
pub(crate) struct WatchIdle;

impl Command for WatchIdle {
    const ID: &'static str = "render.watchIdle";
    type Params = ();
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        let memory = ctx.slice_mut::<Memory>()?;
        let is_new = !std::mem::replace(&mut memory.is_watching, true);
        // A document that was opened is new memory to give back
        memory.is_released = false;
        // The timer that is there already goes on
        if is_new && !memory.is_hidden {
            ctx.schedule(IDLE_TIMER, IDLE_POLL, CommandRequest::of::<LookIdle>(()));
        }
        Ok(())
    }
}

/// A minute has passed.
struct LookIdle;

impl Command for LookIdle {
    const ID: &'static str = "render.lookIdle";
    type Params = ();
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Timer])
    }

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        // A system that does not say counts as busy
        let run = |env: &JobEnv<'_>| {
            let seconds = env.platform.power.idle_seconds().unwrap_or(0);
            CommandRequest::of::<IdleFor>(seconds)
        };
        // The answer comes from the system, so not here
        let key = Some(JobKey("render.idle".into()));
        ctx.start_job(JobSpec { pool: Pool::Io, key, name: "read the idle time", run: Box::new(run) });
        Ok(())
    }
}

/// How many seconds nobody has touched the computer.
struct IdleFor;

impl Command for IdleFor {
    const ID: &'static str = "render.idleFor";
    type Params = u64;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, seconds: u64) -> Result<(), CommandError> {
        let is_empty = ctx.slice::<OpenDocuments>()?.list.is_empty();
        let memory = ctx.slice_mut::<Memory>()?;
        // Hidden while the time was read
        if memory.is_hidden {
            return Ok(());
        }
        // Once in each idle spell; somebody who came back begins a new one
        let idle = Duration::from_secs(seconds);
        let is_due = !memory.is_released && idle >= IDLE_RELEASE;
        memory.is_released = (memory.is_released || is_due) && idle >= IDLE_POLL;
        // Without documents, and with everything given back, there is nothing left to watch for
        memory.is_watching = !(is_empty && memory.is_released);
        let is_watching = memory.is_watching;
        if is_due {
            ctx.emit(MemoryRelease(MemoryLevel::Background));
        }
        if is_watching {
            ctx.schedule(IDLE_TIMER, IDLE_POLL, CommandRequest::of::<LookIdle>(()));
        }
        Ok(())
    }
}

pub(crate) fn install(installer: &mut Installer, hidden_delay: Duration) -> Result<(), InstallError> {
    installer.slice(Memory { hidden_delay, ..Memory::default() })?;
    // From outside
    installer.command::<Window>()?;
    installer.command::<Suspended>()?;
    // Timers and what they find
    installer.command::<Hidden>()?;
    installer.command::<WatchIdle>()?;
    installer.command::<LookIdle>()?;
    installer.command::<IdleFor>()
}
