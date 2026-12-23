//! The real OS services. Those of later steps answer `UnsupportedOnPlatform`.

mod clock;
mod engine_host;
mod file_log_sink;
mod fonts;
mod json_key_value_store;
mod log_sink;
mod memory;
mod paths;
mod std_file_source;
mod unsupported;

use std::path::PathBuf;
use std::sync::Arc;

pub use clock::StdClock;
pub use engine_host::{ENGINE_HOST_ARG, ProcessEngineHost};
pub use file_log_sink::FileLogSink;
pub use fonts::{PackFontProvider, system_font_dirs};
pub use json_key_value_store::JsonKeyValueStore;
pub use log_sink::TracingLogSink;
pub use memory::resident_bytes;
pub use paths::{Build, NativePaths, resolve_data_dir};
pub use std_file_source::StdFileSource;
pub use unsupported::{
    UnsupportedClipboard, UnsupportedDialogs, UnsupportedLinkLauncher, UnsupportedNativeMenu, UnsupportedPower,
    UnsupportedSingleInstance, UnsupportedSystemTheme,
};

use crate::{Paths, Platform, Result};

/// What the composition root knows and the platform cannot.
pub struct NativeConfig {
    /// An e2e build, which never uses the real data folder.
    pub is_e2e: bool,
    /// `VIEWDOCS_DATA_DIR`, read by the composition root; a release build ignores it.
    pub data_override: Option<PathBuf>,
    /// The folder of the bundled fonts, with its `manifest.json`.
    pub font_pack_dir: PathBuf,
}

impl Platform {
    /// The bundle of native services; fails when the OS has no data folder or executable path.
    pub fn native(config: NativeConfig) -> Result<Self> {
        // The data folder decides where settings live, so it is resolved first
        let paths = NativePaths::new(config.is_e2e, config.data_override);
        let data_dir = paths.data_dir()?;
        let store = JsonKeyValueStore::new(data_dir.join("settings.json"));
        // The engine host is this executable in another mode
        let engine_host = ProcessEngineHost::new(paths.executable()?, vec![ENGINE_HOST_ARG.into()]);
        // Services of later steps are the unsupported ones
        Ok(Self {
            files: Arc::new(StdFileSource),
            dialogs: Arc::new(UnsupportedDialogs),
            engine_host: Arc::new(engine_host),
            fonts: Arc::new(PackFontProvider::for_this_os(config.font_pack_dir)),
            links: Arc::new(UnsupportedLinkLauncher),
            clipboard: Arc::new(UnsupportedClipboard),
            store: Arc::new(store),
            single_instance: Arc::new(UnsupportedSingleInstance),
            power: Arc::new(UnsupportedPower),
            theme: Arc::new(UnsupportedSystemTheme),
            menu: Arc::new(UnsupportedNativeMenu),
            log: Arc::new(FileLogSink::new(data_dir)),
            clock: Arc::new(StdClock::new()),
            paths: Arc::new(paths),
        })
    }
}
