//! In-memory services that record every call (`$SRC` `testing/fakes.ts`), for tests and the e2e build.

mod clipboard;
mod clock;
mod dialogs;
mod engine_host;
mod file_source;
mod font_provider;
mod key_value_store;
mod link_launcher;
mod log_sink;
mod media_player;
mod native_menu;
mod paths;
mod power;
mod single_instance;
mod system_theme;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub use clipboard::FakeClipboard;
pub use clock::{FAKE_LOCAL, FakeClock};
pub use dialogs::FakeDialogs;
pub use engine_host::FakeEngineHost;
pub use file_source::{FakeFileSource, FileCall};
pub use font_provider::{FakeFontProvider, FontCall};
pub use key_value_store::{MemoryKeyValueStore, StoreCall};
pub use link_launcher::FakeLinkLauncher;
pub use log_sink::FakeLogSink;
pub use media_player::FakeMediaPlayer;
pub use native_menu::FakeNativeMenu;
pub use paths::FakePaths;
pub use power::FakePower;
pub use single_instance::FakeSingleInstance;
pub use system_theme::FakeSystemTheme;

use crate::Platform;

/// A panicking test thread must not hide the calls recorded before it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Every fake by its own type, so a test can script it and read what was called.
#[derive(Clone, Default)]
pub struct FakePlatform {
    pub files: Arc<FakeFileSource>,
    pub dialogs: Arc<FakeDialogs>,
    pub engine_host: Arc<FakeEngineHost>,
    pub fonts: Arc<FakeFontProvider>,
    pub links: Arc<FakeLinkLauncher>,
    pub media: Arc<FakeMediaPlayer>,
    pub clipboard: Arc<FakeClipboard>,
    pub store: Arc<MemoryKeyValueStore>,
    pub single_instance: Arc<FakeSingleInstance>,
    pub power: Arc<FakePower>,
    pub theme: Arc<FakeSystemTheme>,
    pub menu: Arc<FakeNativeMenu>,
    pub log: Arc<FakeLogSink>,
    pub clock: Arc<FakeClock>,
    pub paths: Arc<FakePaths>,
}

impl FakePlatform {
    /// The bundle over these same fakes.
    #[must_use]
    pub fn platform(&self) -> Platform {
        // Clones share the fakes, so what the app does is visible here
        Platform {
            // One line per trait of §7.4
            files: self.files.clone(),
            dialogs: self.dialogs.clone(),
            engine_host: self.engine_host.clone(),
            fonts: self.fonts.clone(),
            links: self.links.clone(),
            media: self.media.clone(),
            clipboard: self.clipboard.clone(),
            store: self.store.clone(),
            single_instance: self.single_instance.clone(),
            power: self.power.clone(),
            theme: self.theme.clone(),
            menu: self.menu.clone(),
            log: self.log.clone(),
            clock: self.clock.clone(),
            // Time and folders last
            paths: self.paths.clone(),
        }
    }
}
