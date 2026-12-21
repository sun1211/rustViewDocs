//! Spike A: `--engine-host` is the child, `--measure` the harness.

mod frame;
mod host;
mod measure;
mod parent;

fn main() -> std::io::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("--engine-host") => host::run(),
        Some("--measure") => match measure::run() {
            Ok(true) => Ok(()),
            // A missed bar is a failed run
            Ok(false) => std::process::exit(1),
            Err(error) => Err(std::io::Error::other(error.to_string())),
        },
        _ => {
            eprintln!("usage: spike-a --engine-host | --measure");
            std::process::exit(2);
        }
    }
}
