//! The end-to-end tests: the real app in a real window with its real engine process. `cargo xtask e2e` runs them.

mod harness;
mod walking_skeleton;

use std::path::Path;
use std::process::ExitCode;

use vd_e2e_client::Runner;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // In the order of the specs
    let suites = [harness::suites(), walking_skeleton::suites()].into_iter().flatten().collect::<Vec<_>>();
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
