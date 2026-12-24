//! Later launches of the app (`$SRC` `main/main.ts` `second-instance`): the first one opens what they were asked for.

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui::{Context, ViewportCommand};
use vd_contracts::Origin;
use vd_kernel::CommandRequest;
use vd_platform::{ArgsListener, InstanceRole, LogLevel, Platform};

use crate::app::open_files;

/// Whether this run looks for one that is already there: off in test runs, which start many apps, as `$SRC`.
fn is_single() -> bool {
    !cfg!(feature = "e2e") || std::env::var_os("VIEWDOCS_E2E_SINGLE_INSTANCE").is_some_and(|value| value == "1")
}

/// What arrives from the platform, for a window that may not be open yet.
#[derive(Clone, Default)]
pub struct Launches(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    /// The files of launches before the window was there.
    waiting: Vec<Vec<String>>,
    window: Option<(Context, Sender<(CommandRequest, Origin)>)>,
}

impl Launches {
    /// `None` when a running app was given `files`, and this one has to leave.
    pub fn of(platform: &Platform, files: &[String]) -> Option<Self> {
        let launches = Self::default();
        if !is_single() {
            return Some(launches);
        }
        // What later launches send is kept until the window can show it
        let later = launches.clone();
        let listener: ArgsListener = Box::new(move |files| later.arrive(files));
        match platform.single_instance.acquire(files, listener) {
            Ok(InstanceRole::Primary) => Some(launches),
            Ok(InstanceRole::Secondary) => None,
            Err(error) => {
                // A second window is better than none
                platform.log.write(LogLevel::Warn, &format!("no single instance: {}", error.kind()));
                Some(launches)
            }
        }
    }

    /// From now on files go to `open`, and the window of `ctx` comes to the front.
    pub(crate) fn report_to(&self, ctx: &Context, open: Sender<(CommandRequest, Origin)>) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // First what came before the window was there, in its order
        for files in std::mem::take(&mut state.waiting) {
            show(ctx, &open, files);
        }
        state.window = Some((ctx.clone(), open));
    }

    fn arrive(&self, files: Vec<String>) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // Without a window yet, `report_to` shows it later
        match &state.window {
            Some((ctx, open)) => show(ctx, open, files),
            None => state.waiting.push(files),
        }
    }
}

fn show(ctx: &Context, open: &Sender<(CommandRequest, Origin)>, files: Vec<String>) {
    // A closed channel means that the window is closing
    open_files(files).into_iter().for_each(|request| {
        open.send((request, Origin::SecondInstance)).ok();
    });
    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    // Also wakes the app, which then takes the files
    ctx.send_viewport_cmd(ViewportCommand::Focus);
}
