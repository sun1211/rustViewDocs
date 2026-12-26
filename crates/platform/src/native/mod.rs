//! The real OS services. Those an OS does not have yet answer `UnsupportedOnPlatform`.

mod clock;
mod engine_host;
mod file_log_sink;
mod fonts;
mod json_key_value_store;
#[cfg(target_os = "linux")]
mod linux;
mod log_sink;
mod media_player;
mod memory;
mod paths;
mod std_file_source;
mod unsupported;
#[cfg(windows)]
mod windows;

use std::path::PathBuf;
use std::sync::Arc;

pub use clock::StdClock;
pub use engine_host::{ENGINE_HOST_ARG, ProcessEngineHost};
pub use file_log_sink::FileLogSink;
pub use fonts::{PackFontProvider, system_font_dirs};
pub use json_key_value_store::JsonKeyValueStore;
#[cfg(target_os = "linux")]
pub use linux::{
    LinuxClipboard, LogindPower, PortalDialogs, PortalTheme, SocketSingleInstance, XdgLinkLauncher, smallest_window,
};
pub use log_sink::TracingLogSink;
pub use media_player::{Launch, TempMediaPlayer};
pub use memory::resident_bytes;
pub use paths::{Build, NativePaths, resolve_data_dir};
pub use std_file_source::StdFileSource;
pub use unsupported::{
    UnsupportedClipboard, UnsupportedDialogs, UnsupportedLinkLauncher, UnsupportedNativeMenu, UnsupportedPower,
    UnsupportedSingleInstance, UnsupportedSystemTheme,
};
#[cfg(windows)]
pub use windows::{
    PipeSingleInstance, WindowsClipboard, WindowsDialogs, WindowsLinkLauncher, WindowsMenu, WindowsPower, WindowsTheme,
    smallest_window,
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
        // The same on every OS; the rest is of the OS
        let platform = Self {
            files: Arc::new(StdFileSource),
            dialogs: Arc::new(UnsupportedDialogs),
            engine_host: Arc::new(engine_host),
            fonts: Arc::new(PackFontProvider::for_this_os(config.font_pack_dir)),
            links: Arc::new(UnsupportedLinkLauncher),
            media: Arc::new(TempMediaPlayer::new(data_dir.join("media"), open_file)),
            clipboard: Arc::new(UnsupportedClipboard),
            store: Arc::new(store),
            single_instance: Arc::new(UnsupportedSingleInstance),
            power: Arc::new(UnsupportedPower),
            theme: Arc::new(UnsupportedSystemTheme),
            menu: Arc::new(UnsupportedNativeMenu),
            log: Arc::new(FileLogSink::new(data_dir.clone())),
            clock: Arc::new(StdClock::new()),
            paths: Arc::new(paths),
        };
        Ok(with_os_services(platform, &data_dir))
    }
}

#[cfg(target_os = "linux")]
use linux::open_file;
#[cfg(windows)]
use windows::open_file;

/// macOS comes with P4-07.
#[cfg(not(any(windows, target_os = "linux")))]
fn open_file(_path: &std::path::Path) -> Result<()> {
    Err(vd_contracts::EngineError::UnsupportedOnPlatform { feature: "media".into() })
}

#[cfg(windows)]
fn with_os_services(platform: Platform, data_dir: &std::path::Path) -> Platform {
    // One app for each data folder, as `$SRC`
    let single_instance = Arc::new(PipeSingleInstance::new(data_dir));
    // The files, the settings and the log stay those of every OS
    Platform {
        dialogs: Arc::new(WindowsDialogs),
        links: Arc::new(WindowsLinkLauncher),
        clipboard: Arc::new(WindowsClipboard),
        single_instance,
        power: Arc::new(WindowsPower),
        theme: Arc::new(WindowsTheme),
        menu: Arc::new(WindowsMenu),
        ..platform
    }
}

#[cfg(target_os = "linux")]
fn with_os_services(platform: Platform, data_dir: &std::path::Path) -> Platform {
    // The menu stays unsupported: no Linux desktop has one for every app, so the shell draws it
    Platform {
        dialogs: Arc::new(PortalDialogs),
        links: Arc::new(XdgLinkLauncher),
        clipboard: Arc::new(LinuxClipboard),
        single_instance: Arc::new(SocketSingleInstance::new(data_dir)),
        // The files, the settings and the log stay those of every OS
        power: Arc::new(LogindPower),
        theme: Arc::new(PortalTheme::default()),
        ..platform
    }
}

/// macOS comes with P4-07.
#[cfg(not(any(windows, target_os = "linux")))]
fn with_os_services(platform: Platform, _data_dir: &std::path::Path) -> Platform {
    platform
}
