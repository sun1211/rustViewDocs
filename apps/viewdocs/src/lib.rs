//! L5: the composition root (ARCHITECTURE §9.1): the platform, the kernel with every feature, and the window.

mod app;
#[cfg(feature = "e2e")]
pub mod e2e;
pub mod engine_host;
mod launches;
mod restart;
mod screen;

use std::path::{Path, PathBuf};

pub use app::{App, Error, build};
use launches::Launches;
pub use restart::Restart;
use vd_platform::native::NativeConfig;
use vd_platform::{Paths, Platform};

/// Closes the window after the first frame, for tests of the installed app.
const SMOKE_EXIT_ARG: &str = "--smoke-exit";

/// The fonts beside the program, or those of the source folder while there are none (`cargo run`).
fn font_pack_dir(executable: &Path) -> PathBuf {
    let installed = executable.parent().map(|dir| dir.join("fonts")).filter(|dir| dir.is_dir());
    installed.unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"))
}

/// The services of this OS. `data_override` stands for `VIEWDOCS_DATA_DIR`, which a release build ignores.
pub fn native_platform(data_override: Option<PathBuf>) -> vd_platform::Result<Platform> {
    // The fonts lie beside the program
    let executable = vd_platform::native::NativePaths::new(false, None).executable()?;
    Platform::native(NativeConfig {
        is_e2e: cfg!(feature = "e2e"),
        data_override,
        font_pack_dir: font_pack_dir(&executable),
    })
}

/// Opens the window and returns when it is closed.
pub fn run(args: Vec<String>) -> Result<(), Error> {
    // Before anything of the old run is looked for
    if args.iter().any(|arg| arg == restart::RESTARTED_ARG) {
        restart::wait_for_end(std::io::stdin());
    }
    let platform = native_platform(std::env::var_os("VIEWDOCS_DATA_DIR").map(PathBuf::from))?;
    // What is no option is a file to open
    let (options, files): (Vec<_>, Vec<_>) = args.into_iter().partition(|arg| arg.starts_with("--"));
    let smoke_exit = options.iter().any(|option| option == SMOKE_EXIT_ARG);
    // A running app opens the files instead. The smoke test is about this program and no other
    let launches = if smoke_exit { Some(Launches::default()) } else { Launches::of(&platform, &files) };
    let Some(launches) = launches else { return Ok(()) };
    // Audio and video that a run left behind after a crash; the smoke test may run beside another one
    let media = (!smoke_exit).then(|| platform.media.clone());
    media.iter().for_each(|media| drop(media.clear()));
    let setup = app::Setup { launches, ..app::Setup::new(files, smoke_exit) };
    let restart = setup.restart.clone();
    // Built when the window is there: the kernel wakes that window
    let create = move |cc: &eframe::CreationContext<'_>| -> Result<Box<dyn eframe::App>, Error> {
        #[cfg(feature = "e2e")]
        return Ok(Box::new(e2e::build(&cc.egui_ctx, platform, setup)?));
        #[cfg(not(feature = "e2e"))]
        Ok(Box::new(app::assemble(&cc.egui_ctx, platform, setup)?.0))
    };
    let result = eframe::run_native("ViewDocs", vd_shell::window_options(), Box::new(create));
    // What a player still holds goes at the next start
    media.iter().for_each(|media| drop(media.clear()));
    result?;
    // Last: the new run goes on when this process has ended
    if restart.is_asked() { restart::start_again() } else { Ok(()) }
}
