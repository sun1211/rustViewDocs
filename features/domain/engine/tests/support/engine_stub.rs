//! An engine host for the child-process tests. The name of the file to open says how it behaves; `--die` ends it before
//! it says anything.

use std::process::ExitCode;
use std::time::Duration;

use vd_contracts::{
    CancelToken, DocumentEngine, ENGINE_API_VERSION, EngineCapabilities, EngineDetection, EngineDocument, EngineError,
    EngineOpenRequest, FontFile,
};
use vd_ipc::EngineStats;

#[derive(Default)]
struct Stub(EngineCapabilities);

impl DocumentEngine for Stub {
    fn api_version(&self) -> u32 {
        ENGINE_API_VERSION
    }

    fn capabilities(&self) -> &EngineCapabilities {
        &self.0
    }

    fn detect(&self, _head: &[u8], _name: &str) -> Option<EngineDetection> {
        None
    }

    fn open(&self, request: EngineOpenRequest, cancel: &CancelToken) -> Result<EngineDocument, EngineError> {
        // "hang" never looks at its token, "slow" stops when it is told to
        while request.name == "hang" || (request.name == "slow" && !cancel.is_cancelled()) {
            std::thread::sleep(Duration::from_millis(5));
        }
        // Any other file is refused at once, which proves that the engine is alive
        Err(EngineError::NeedsPassword)
    }

    fn register_fonts(&self, _fonts: &[FontFile]) -> Result<(), EngineError> {
        Ok(())
    }
}

fn main() -> ExitCode {
    // Dead before it has read a byte
    if std::env::args().any(|arg| arg == "--die") {
        return ExitCode::from(3);
    }
    let end = || std::process::exit(0);
    vd_ipc::serve(&Stub::default(), &EngineStats::default, std::io::stdin(), std::io::stdout(), end);
    ExitCode::SUCCESS
}
