//! L5: the composition root (ARCHITECTURE §9.1): the platform, the kernel with every feature, and the window.

mod app;
#[cfg(feature = "e2e")]
pub mod e2e;
pub mod engine_host;
mod launches;
mod restart;
mod screen;

use std::cell::Cell;
use std::path::{Path, PathBuf};

pub use app::{App, Error, build};
use launches::Launches;
pub use restart::Restart;
use vd_platform::native::NativeConfig;
use vd_platform::{Paths, Platform};
use vd_shell::Graphics;

/// Closes the window after the first frame, for tests of the installed app.
const SMOKE_EXIT_ARG: &str = "--smoke-exit";

/// The fonts of the source folder. A build to ship (`cargo xtask dist` says so) does not know the computer it was made on.
const SOURCE_FONTS: Option<&str> = match option_env!("VIEWDOCS_DIST") {
    Some(_) => None,
    None => Some(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/fonts")),
};

/// The fonts beside the program, or those of the source folder while there are none (`cargo run`).
fn font_pack_dir(executable: &Path) -> PathBuf {
    let installed = executable.parent().unwrap_or(executable).join("fonts");
    // Without a source folder the place is still named, and the engine says that the fonts are missing
    SOURCE_FONTS.filter(|_| !installed.is_dir()).map_or(installed, PathBuf::from)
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

/// In this order until one works. Only Windows has the slow start that OpenGL avoids; a virtual machine may have none.
pub const GRAPHICS: &[Graphics] = if cfg!(windows) { &[Graphics::OpenGl, Graphics::Any] } else { &[Graphics::Any] };

/// Runs the app with the first choice that works. `run` gets the parts to take when its window is there: once they are
/// taken the app has run, and how it ended is the answer.
pub fn with_first_that_works<P, C: Copy>(
    choices: &[C],
    parts: P,
    mut run: impl FnMut(C, &Cell<Option<P>>) -> Result<(), Error>,
) -> Result<(), Error> {
    let parts = Cell::new(Some(parts));
    let mut result = Ok(());
    for choice in choices {
        // It opens a window, or says why not
        result = run(*choice, &parts);
        // Looked at by taking them out, and put back for the next choice
        let left = parts.take();
        if result.is_ok() || left.is_none() {
            break;
        }
        parts.set(left);
    }
    result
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
    let result = with_first_that_works(GRAPHICS, (platform, setup), |graphics, parts| {
        let create = |cc: &eframe::CreationContext<'_>| -> Result<Box<dyn eframe::App>, Error> {
            // The window exists, so its graphics work
            let (platform, setup) = parts.take().ok_or("the app was built already")?;
            #[cfg(feature = "e2e")]
            return Ok(Box::new(e2e::build(&cc.egui_ctx, platform, setup)?));
            #[cfg(not(feature = "e2e"))]
            Ok(Box::new(app::assemble(&cc.egui_ctx, platform, setup)?.0))
        };
        Ok(eframe::run_native("ViewDocs", vd_shell::window_options(graphics), Box::new(create))?)
    });
    // What a player still holds goes at the next start
    media.iter().for_each(|media| drop(media.clear()));
    result?;
    // Last: the new run goes on when this process has ended
    if restart.is_asked() { restart::start_again() } else { Ok(()) }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_fonts_beside_the_program_come_before_those_of_the_source_folder() {
        let folder = std::env::temp_dir().join(format!("viewdocs-fonts-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // As after `cargo run`: only the source folder has some
        assert!(font_pack_dir(&folder.join("viewdocs")).join("manifest.json").is_file());
        // As the installer leaves it
        std::fs::create_dir_all(folder.join("fonts")).unwrap();
        assert_eq!(font_pack_dir(&folder.join("viewdocs")), folder.join("fonts"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Which choices were tried, and how it ended, when only `works` opens a window and the app then ends with `end`.
    fn tried(works: &str, end: Result<(), Error>) -> (Vec<&'static str>, Result<(), String>) {
        let (mut tried, mut end) = (Vec::new(), Some(end));
        let result = with_first_that_works(&["quick", "any"], (), |choice, parts| {
            tried.push(choice);
            // As on a computer whose driver has no OpenGL
            if choice != works {
                return Err("no graphics".into());
            }
            // The window is there: the app is built, and runs until its end
            parts.take().unwrap();
            end.take().unwrap()
        });
        (tried, result.map_err(|error| error.to_string()))
    }

    #[test]
    fn a_computer_without_the_quick_graphics_gets_the_others() {
        assert_eq!(tried("quick", Ok(())), (vec!["quick"], Ok(())));
        assert_eq!(tried("any", Ok(())), (vec!["quick", "any"], Ok(())));
        // Nothing works: the last error is the answer
        assert_eq!(tried("none", Ok(())), (vec!["quick", "any"], Err("no graphics".to_owned())));
    }

    #[test]
    fn an_app_that_has_run_is_not_started_a_second_time() {
        // Else a crash would look like a new window without the open documents
        assert_eq!(tried("quick", Err("lost".into())), (vec!["quick"], Err("lost".to_owned())));
    }
}
