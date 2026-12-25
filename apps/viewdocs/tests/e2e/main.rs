//! The end-to-end tests: the real app in a real window with its real engine process. `cargo xtask e2e` runs them.

mod accessibility;
mod closed;
mod data_continuity;
mod design;
mod dialogs;
mod harness;
mod keyboard;
mod launches;
mod layout;
mod memory;
mod pages;
mod pdf;
mod perf;
mod performance;
mod search;
mod sharpness;
mod sheet;
mod shell;
mod slides;
mod soak;
mod states;
mod tabs;
mod vector;
mod visual;
mod walking_skeleton;
mod word;

use std::path::Path;
use std::process::ExitCode;

use vd_e2e_client::Runner;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // In the order of the specs
    let first = [harness::suites(), walking_skeleton::suites(), shell::suites(), launches::suites()];
    let documents =
        [word::suites(), sheet::suites(), slides::suites(), pdf::suites(), vector::suites(), design::suites()];
    let mut suites = first
        .into_iter()
        // Then what lies around the documents
        .chain(documents)
        .chain([
            dialogs::suites(),
            layout::suites(),
            keyboard::suites(),
            sharpness::suites(),
            performance::suites(),
            tabs::suites(),
            search::suites(),
            memory::suites(),
            accessibility::suites(),
        ])
        .flatten()
        .collect::<Vec<_>>();
    // The measurements of `cargo xtask resource` and `visual`, and the pictures of a Mac, run only by their names
    for measuring in [
        closed::suites(),
        states::suites(),
        visual::suites(),
        perf::suites(),
        soak::suites(),
        data_continuity::suites(),
    ]
    .into_iter()
    .flatten()
    {
        suites.extend(args.iter().any(|arg| arg == measuring.spec).then_some(measuring));
    }
    // Built by cargo for this test
    let program = Path::new(env!("CARGO_BIN_EXE_viewdocs"));
    // The exit code is what `cargo xtask e2e` reads
    match Runner::new(program, &args).and_then(|runner| runner.run(&suites)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("e2e: {error}");
            ExitCode::FAILURE
        }
    }
}
