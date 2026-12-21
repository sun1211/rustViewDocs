//! Spike A: `--engine-host` is the child, `--measure` the harness.

mod frame;
mod host;
mod parent;

fn main() -> std::io::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("--engine-host") => host::run(),
        _ => {
            eprintln!("usage: spike-a --engine-host | --measure");
            std::process::exit(2);
        }
    }
}
