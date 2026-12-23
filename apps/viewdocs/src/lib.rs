//! L5: the composition root (ARCHITECTURE §9.1): the platform, the kernel with every feature, and the window.

mod app;
#[cfg(feature = "e2e")]
pub mod e2e;
pub mod engine_host;
mod screen;

use std::path::{Path, PathBuf};

pub use app::{App, Error, build};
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
    let platform = native_platform(std::env::var_os("VIEWDOCS_DATA_DIR").map(PathBuf::from))?;
    // What is no option is a file to open
    let (options, files): (Vec<_>, Vec<_>) = args.into_iter().partition(|arg| arg.starts_with("--"));
    let smoke_exit = options.iter().any(|option| option == SMOKE_EXIT_ARG);
    // Built when the window is there: the kernel wakes that window
    let create = move |cc: &eframe::CreationContext<'_>| -> Result<Box<dyn eframe::App>, Error> {
        #[cfg(feature = "e2e")]
        return Ok(Box::new(e2e::build(&cc.egui_ctx, platform, app::Setup::new(files, smoke_exit))?));
        #[cfg(not(feature = "e2e"))]
        Ok(Box::new(build(&cc.egui_ctx, platform, files, smoke_exit)?))
    };
    Ok(eframe::run_native("ViewDocs", vd_shell::window_options(), Box::new(create))?)
}
