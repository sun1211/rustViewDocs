//! `viewdocs --engine-host`: the engine behind `libs/ipc` on stdin and stdout. It gets bytes, never a path, and opens no
//! file, socket or window (ARCHITECTURE §10, §12).
// Ported: $SRC apps/desktop/src/engine/host.ts

use std::process::ExitCode;

use vd_engine::RustEngine;
use vd_ipc::EngineStats;

/// Serves the app until it closes our input, which also happens when it dies.
pub fn run() -> ExitCode {
    // A panic message can hold document text: say only where it was
    std::panic::set_hook(Box::new(|info| match info.location() {
        Some(at) => eprintln!("viewdocs engine: panic at {}:{}", at.file(), at.line()),
        None => eprintln!("viewdocs engine: panic"),
    }));
    let engine = RustEngine::new();
    let stats = || EngineStats {
        // The host counts the documents itself
        documents: 0,
        picture_bytes: engine.picture_bytes(),
        media_bytes: engine.media_bytes(),
    };
    // Called while a request may be stuck, so waiting for it would leave this process behind
    let end = || std::process::exit(0);
    vd_ipc::serve(&engine, &stats, std::io::stdin(), std::io::stdout(), end);
    ExitCode::SUCCESS
}
