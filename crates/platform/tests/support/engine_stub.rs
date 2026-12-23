//! A stand-in for the two processes of the engine tests. `--engine-host` behaves as §9.1 asks of the real host:
//! it answers on stdout (here: the same bytes) and exits when stdin ends. `--parent` plays the app.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use vd_platform::native::{ENGINE_HOST_ARG, JsonKeyValueStore, ProcessEngineHost};
use vd_platform::{EngineHost, KeyValueStore};

/// How long an engine that ignores the end of its input lives; not for ever, or a failed test would leave it behind.
const STAY: Duration = Duration::from_secs(60);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The first argument picks the role
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [ENGINE_HOST_ARG] => host(0),
        [ENGINE_HOST_ARG, "--exit-code", code] => host(code.parse().unwrap_or(1)),
        [ENGINE_HOST_ARG, "--stay"] => host(0).inspect(|_| std::thread::sleep(STAY)),
        ["--parent"] => parent(&[ENGINE_HOST_ARG]),
        ["--parent-of-staying"] => parent(&[ENGINE_HOST_ARG, "--stay"]),
        ["--write-settings", file, bytes] => write_settings(file, bytes.parse().unwrap_or(0)),
        _ => Err(std::io::Error::other("unknown arguments")),
    };
    // Any failure of a role is exit code 2
    result.unwrap_or(ExitCode::from(2))
}

/// Echoes until the parent closes the pipe.
fn host(code: u8) -> std::io::Result<ExitCode> {
    let (mut input, mut output) = (std::io::stdin().lock(), std::io::stdout().lock());
    let mut buffer = [0u8; 4096];
    // Flush each piece, so the parent is never left waiting
    loop {
        let read = input.read(&mut buffer)?;
        // End of input: the parent closed the pipe or died
        if read == 0 {
            return Ok(ExitCode::from(code));
        }
        output.write_all(&buffer[..read])?;
        output.flush()?;
    }
}

/// Starts an engine through the platform, prints its pid once it has answered, then waits to be killed.
fn parent(args: &[&str]) -> std::io::Result<ExitCode> {
    let args = args.iter().map(ToString::to_string).collect();
    let host = ProcessEngineHost::new(std::env::current_exe()?, args);
    let mut child = host.spawn(Box::new(|_| {})).map_err(std::io::Error::other)?;
    // One round trip proves the child is up before its pid is told
    child.to_engine.write_all(b"ping")?;
    child.to_engine.flush()?;
    let mut answer = [0u8; 4];
    child.from_engine.read_exact(&mut answer)?;
    println!("{}", child.process.id());
    // `child` stays alive, so only the death of this process can close the engine's input
    loop {
        std::thread::park();
    }
}

/// Writes one big value; used under a file size limit so that the write fails part way.
fn write_settings(file: &str, bytes: usize) -> std::io::Result<ExitCode> {
    let store = JsonKeyValueStore::new(PathBuf::from(file));
    // The caller reads the outcome from stdout
    match store.set("settings.json", &"x".repeat(bytes)) {
        Ok(()) => println!("written"),
        Err(error) => println!("{error:?}"),
    }
    Ok(ExitCode::SUCCESS)
}
