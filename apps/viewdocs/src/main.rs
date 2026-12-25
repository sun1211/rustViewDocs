//! ViewDocs desktop app. `--smoke-exit` closes the window after the first frame.
// Without this Windows opens a console beside the window. A debug build keeps it: its messages are read there
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The same program is the engine process (§9.1 step 1); it never opens a window
    if args.first().map(String::as_str) == Some(vd_platform::native::ENGINE_HOST_ARG) {
        #[cfg(feature = "e2e")]
        if viewdocs::e2e::is_engine_broken() {
            return ExitCode::FAILURE;
        }
        return viewdocs::engine_host::run();
    }
    // A window or GPU failure must be a non-zero exit, or the smoke test proves nothing
    match viewdocs::run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("viewdocs: cannot start: {error}");
            ExitCode::FAILURE
        }
    }
}
